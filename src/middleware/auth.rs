use crate::config::Settings;
use crate::error::AppError;
use crate::services::auth::AuthService;
use actix_web::{dev::ServiceRequest, web, Error, HttpMessage};
use actix_web_httpauth::extractors::bearer::BearerAuth;
use uuid::Uuid;

/// Bearer トークン（JWT）を検証し、成功時は Claims とユーザー ID をリクエスト拡張に格納する。
/// `HttpAuthentication::bearer(validator)` として保護対象のスコープに適用する。
pub async fn validator(
    req: ServiceRequest,
    credentials: BearerAuth,
) -> Result<ServiceRequest, (Error, ServiceRequest)> {
    let settings = match req.app_data::<web::Data<Settings>>() {
        Some(s) => s.clone(),
        None => {
            tracing::error!("Settings not registered as app data");
            return Err((
                AppError::InternalError("Server misconfiguration".to_string()).into(),
                req,
            ));
        }
    };

    let claims = match AuthService::verify_token(credentials.token(), &settings) {
        Ok(c) => c,
        Err(e) => return Err((e.into(), req)),
    };

    let user_id = match Uuid::parse_str(&claims.sub) {
        Ok(id) => id,
        Err(_) => {
            return Err((
                AppError::Unauthorized("Invalid user ID in token".to_string()).into(),
                req,
            ))
        }
    };

    req.extensions_mut().insert(claims);
    req.extensions_mut().insert(user_id);

    Ok(req)
}
