use crate::config::Settings;
use crate::error::AppError;
use crate::services::auth::AuthService;
use actix_web::{dev::ServiceRequest, web, Error, HttpMessage};
use actix_web_httpauth::extractors::bearer::BearerAuth;
use uuid::Uuid;

/// Bearer トークン（JWT）を検証し、成功時は Claims とユーザー ID をリクエスト拡張に格納する。
/// `HttpAuthentication::with_fn(validator)` として保護対象のスコープに適用する。
/// ヘッダーが無い・形式不正の場合も `None` で受け取り、他のエラーと同じ JSON 形式で 401 を返す。
pub async fn validator(
    req: ServiceRequest,
    credentials: Option<BearerAuth>,
) -> Result<ServiceRequest, (Error, ServiceRequest)> {
    let Some(credentials) = credentials else {
        return Err((
            AppError::Unauthorized("Missing or malformed bearer token".to_string()).into(),
            req,
        ));
    };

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
