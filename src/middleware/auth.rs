use crate::config::Settings;
use crate::error::AppError;
use crate::services::auth::{AuthService, Claims};
use actix_web::{dev::ServiceRequest, Error, HttpMessage};
use actix_web_httpauth::extractors::bearer::BearerAuth;
use sqlx::PgPool;
use uuid::Uuid;

pub async fn validator(
    req: ServiceRequest,
    credentials: BearerAuth,
) -> Result<ServiceRequest, Error> {
    let settings = req
        .app_data::<actix_web::web::Data<Settings>>()
        .ok_or_else(|| AppError::InternalError("Settings not found".to_string()))?;

    let token = credentials.token();

    let claims = AuthService::verify_token(token, settings)
        .map_err(|e| actix_web::error::ErrorUnauthorized(e))?;

    // Parse user ID from claims
    let user_id = Uuid::parse_str(&claims.sub)
        .map_err(|_| actix_web::error::ErrorUnauthorized("Invalid user ID in token"))?;

    // Insert claims into request extensions
    req.extensions_mut().insert(claims);
    req.extensions_mut().insert(user_id);

    Ok(req)
}
