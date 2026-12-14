use crate::config::Settings;
use crate::error::{AppError, AppResult};
use crate::models::user::{AuthResponse, CreateUserRequest, LoginRequest, User, UserResponse};
use argon2::{self, Config, ThreadMode, Variant, Version};
use chrono::{Duration, Utc};
use jsonwebtoken::{decode, encode, DecodingKey, EncodingKey, Header, Validation};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use uuid::Uuid;

#[derive(Debug, Serialize, Deserialize)]
pub struct Claims {
    pub sub: String,       // Subject (user id)
    pub username: String,
    pub exp: i64,          // Expiration time
    pub iat: i64,          // Issued at
}

pub struct AuthService;

impl AuthService {
    pub fn hash_password(password: &str) -> AppResult<String> {
        let salt = b"randomsaltshouldbegeneratedproperly"; // In production, use a proper random salt
        let config = Config {
            variant: Variant::Argon2i,
            version: Version::Version13,
            mem_cost: 65536,
            time_cost: 10,
            lanes: 4,
            thread_mode: ThreadMode::Parallel,
            secret: &[],
            ad: &[],
            hash_length: 32,
        };

        argon2::hash_encoded(password.as_bytes(), salt, &config)
            .map_err(|e| AppError::InternalError(format!("Password hashing failed: {}", e)))
    }

    pub fn verify_password(password: &str, hash: &str) -> AppResult<bool> {
        argon2::verify_encoded(hash, password.as_bytes())
            .map_err(|e| AppError::InternalError(format!("Password verification failed: {}", e)))
    }

    pub fn generate_token(user: &User, settings: &Settings) -> AppResult<String> {
        let now = Utc::now();
        let expiration = now + Duration::hours(settings.jwt.expiration_hours);

        let claims = Claims {
            sub: user.id.to_string(),
            username: user.username.clone(),
            exp: expiration.timestamp(),
            iat: now.timestamp(),
        };

        encode(
            &Header::default(),
            &claims,
            &EncodingKey::from_secret(settings.jwt.secret.as_bytes()),
        )
        .map_err(|e| AppError::InternalError(format!("Token generation failed: {}", e)))
    }

    pub fn verify_token(token: &str, settings: &Settings) -> AppResult<Claims> {
        decode::<Claims>(
            token,
            &DecodingKey::from_secret(settings.jwt.secret.as_bytes()),
            &Validation::default(),
        )
        .map(|data| data.claims)
        .map_err(|e| AppError::Unauthorized(format!("Invalid token: {}", e)))
    }

    pub async fn register(
        pool: &PgPool,
        settings: &Settings,
        req: CreateUserRequest,
    ) -> AppResult<AuthResponse> {
        // Check if username already exists
        let existing = sqlx::query_as::<_, User>("SELECT * FROM users WHERE username = $1")
            .bind(&req.username)
            .fetch_optional(pool)
            .await?;

        if existing.is_some() {
            return Err(AppError::BadRequest("Username already exists".to_string()));
        }

        // Hash password
        let password_hash = Self::hash_password(&req.password)?;

        // Create user
        let user = sqlx::query_as::<_, User>(
            "INSERT INTO users (username, password_hash) VALUES ($1, $2) RETURNING *",
        )
        .bind(&req.username)
        .bind(&password_hash)
        .fetch_one(pool)
        .await?;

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

    pub async fn get_user_by_id(pool: &PgPool, user_id: Uuid) -> AppResult<User> {
        sqlx::query_as::<_, User>("SELECT * FROM users WHERE id = $1")
            .bind(user_id)
            .fetch_optional(pool)
            .await?
            .ok_or_else(|| AppError::NotFound("User not found".to_string()))
    }
}
