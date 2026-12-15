use crate::config::Settings;
use crate::error::{AppError, AppResult};
use crate::models::user::{AuthResponse, CreateUserRequest, LoginRequest, User};
use argon2::{
    password_hash::{rand_core::OsRng, PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
    Argon2,
};
use chrono::{Duration, Utc};
use jsonwebtoken::{decode, encode, DecodingKey, EncodingKey, Header, Validation};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;

/// Token scope for the regular API (sent as `Authorization: Bearer`).
pub const SCOPE_ACCESS: &str = "access";
/// Read-only token for `<audio>` / `<img>` URLs (`?token=`): only accepted by
/// the stream and cover endpoints, never by the rest of the API.
pub const SCOPE_MEDIA: &str = "media";
/// Media tokens live at most this long (and never past the access token).
pub const MEDIA_TOKEN_TTL_HOURS: i64 = 12;

fn default_scope() -> String {
    SCOPE_ACCESS.to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Claims {
    pub sub: String, // Subject (user id)
    pub username: String,
    pub exp: i64, // Expiration time
    pub iat: i64, // Issued at
    /// Tokens issued before scopes existed carry none and count as access tokens.
    #[serde(default = "default_scope")]
    pub scope: String,
}

pub struct AuthService;

pub const USERNAME_MIN_LEN: usize = 3;
pub const USERNAME_MAX_LEN: usize = 32;
pub const PASSWORD_MIN_LEN: usize = 8;
/// Upper bound keeps Argon2 hashing cost bounded for hostile inputs.
pub const PASSWORD_MAX_LEN: usize = 128;

fn validate_username(username: &str) -> AppResult<()> {
    let len = username.chars().count();
    if !(USERNAME_MIN_LEN..=USERNAME_MAX_LEN).contains(&len) {
        return Err(AppError::BadRequest(format!(
            "username must be {}-{} characters",
            USERNAME_MIN_LEN, USERNAME_MAX_LEN
        )));
    }
    if !username
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
    {
        return Err(AppError::BadRequest(
            "username may contain only letters, digits, '_', '-' and '.'".to_string(),
        ));
    }
    Ok(())
}

fn validate_password(password: &str) -> AppResult<()> {
    let len = password.chars().count();
    if !(PASSWORD_MIN_LEN..=PASSWORD_MAX_LEN).contains(&len) {
        return Err(AppError::BadRequest(format!(
            "password must be {}-{} characters",
            PASSWORD_MIN_LEN, PASSWORD_MAX_LEN
        )));
    }
    Ok(())
}

impl AuthService {
    pub fn hash_password(password: &str) -> AppResult<String> {
        let salt = SaltString::generate(&mut OsRng);
        let argon2 = Argon2::default();

        argon2
            .hash_password(password.as_bytes(), &salt)
            .map(|hash| hash.to_string())
            .map_err(|e| AppError::InternalError(format!("Password hashing failed: {}", e)))
    }

    pub fn verify_password(password: &str, hash: &str) -> AppResult<bool> {
        let parsed_hash = PasswordHash::new(hash)
            .map_err(|e| AppError::InternalError(format!("Invalid password hash: {}", e)))?;

        Ok(Argon2::default()
            .verify_password(password.as_bytes(), &parsed_hash)
            .is_ok())
    }

    pub fn generate_token(user: &User, settings: &Settings) -> AppResult<String> {
        let now = Utc::now();
        let expiration = now + Duration::hours(settings.jwt.expiration_hours);

        let claims = Claims {
            sub: user.id.to_string(),
            username: user.username.clone(),
            exp: expiration.timestamp(),
            iat: now.timestamp(),
            scope: SCOPE_ACCESS.to_string(),
        };

        Self::encode_claims(&claims, settings)
    }

    /// Claims for a media-scoped token for the holder of `access` (an access token's claims).
    pub fn media_claims(access: &Claims) -> Claims {
        let now = Utc::now();
        let exp = (now + Duration::hours(MEDIA_TOKEN_TTL_HOURS))
            .timestamp()
            .min(access.exp);
        Claims {
            sub: access.sub.clone(),
            username: access.username.clone(),
            exp,
            iat: now.timestamp(),
            scope: SCOPE_MEDIA.to_string(),
        }
    }

    pub fn encode_claims(claims: &Claims, settings: &Settings) -> AppResult<String> {
        encode(
            &Header::default(),
            claims,
            &EncodingKey::from_secret(settings.jwt.secret.as_bytes()),
        )
        .map_err(|e| AppError::InternalError(format!("Token generation failed: {}", e)))
    }

    /// Verify signature and expiry, and that the token has `expected_scope`.
    pub fn verify_token(
        token: &str,
        settings: &Settings,
        expected_scope: &str,
    ) -> AppResult<Claims> {
        let claims = decode::<Claims>(
            token,
            &DecodingKey::from_secret(settings.jwt.secret.as_bytes()),
            &Validation::default(),
        )
        .map(|data| data.claims)
        .map_err(|e| {
            tracing::debug!("Token rejected: {}", e);
            AppError::Unauthorized("Invalid or expired token".to_string())
        })?;

        if claims.scope != expected_scope {
            tracing::debug!(
                "Token rejected: scope {} != {}",
                claims.scope,
                expected_scope
            );
            return Err(AppError::Unauthorized(
                "Invalid or expired token".to_string(),
            ));
        }
        Ok(claims)
    }

    pub async fn register(
        pool: &PgPool,
        settings: &Settings,
        req: CreateUserRequest,
    ) -> AppResult<AuthResponse> {
        validate_username(&req.username)?;
        validate_password(&req.password)?;

        let password_hash = Self::hash_password(&req.password)?;

        // Rely on the UNIQUE constraint rather than check-then-insert, so two
        // concurrent registrations for the same name cannot both pass.
        let user = sqlx::query_as::<_, User>(
            "INSERT INTO users (username, password_hash) VALUES ($1, $2) RETURNING *",
        )
        .bind(&req.username)
        .bind(&password_hash)
        .fetch_one(pool)
        .await
        .map_err(|e| match &e {
            sqlx::Error::Database(db) if db.is_unique_violation() => {
                AppError::BadRequest("Username already exists".to_string())
            }
            _ => AppError::from(e),
        })?;

        // Generate token
        let token = Self::generate_token(&user, settings)?;

        Ok(AuthResponse {
            token,
            user: user.into(),
        })
    }

    pub async fn login(
        pool: &PgPool,
        settings: &Settings,
        req: LoginRequest,
    ) -> AppResult<AuthResponse> {
        // Reject oversized input before touching the DB or running Argon2.
        if req.username.chars().count() > USERNAME_MAX_LEN
            || req.password.chars().count() > PASSWORD_MAX_LEN
        {
            return Err(AppError::Unauthorized("Invalid credentials".to_string()));
        }

        // Find user
        let user = sqlx::query_as::<_, User>("SELECT * FROM users WHERE username = $1")
            .bind(&req.username)
            .fetch_optional(pool)
            .await?
            .ok_or_else(|| AppError::Unauthorized("Invalid credentials".to_string()))?;

        // Verify password
        if !Self::verify_password(&req.password, &user.password_hash)? {
            return Err(AppError::Unauthorized("Invalid credentials".to_string()));
        }

        // Generate token
        let token = Self::generate_token(&user, settings)?;

        Ok(AuthResponse {
            token,
            user: user.into(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn username_rules() {
        assert!(validate_username("admin").is_ok());
        assert!(validate_username("user_1.a-b").is_ok());
        assert!(validate_username("ab").is_err());
        assert!(validate_username(&"a".repeat(33)).is_err());
        assert!(validate_username("has space").is_err());
        assert!(validate_username("日本語ユーザー").is_err());
        assert!(validate_username("").is_err());
    }

    #[test]
    fn password_rules() {
        assert!(validate_password("admin123").is_ok());
        assert!(validate_password("short").is_err());
        assert!(validate_password("").is_err());
        assert!(validate_password(&"x".repeat(128)).is_ok());
        assert!(validate_password(&"x".repeat(129)).is_err());
    }
}
