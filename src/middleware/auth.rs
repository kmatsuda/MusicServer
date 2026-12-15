use crate::config::Settings;
use crate::error::AppError;
use crate::services::auth::{AuthService, SCOPE_ACCESS, SCOPE_MEDIA};
use actix_web::{dev::ServiceRequest, web, Error, HttpMessage};
use actix_web_httpauth::extractors::bearer::BearerAuth;
use serde::Deserialize;
use uuid::Uuid;

type ValidatorResult = Result<ServiceRequest, (Error, ServiceRequest)>;

/// Bearer トークン（JWT, scope=access）を検証し、成功時は Claims とユーザー ID を
/// リクエスト拡張に格納する。`HttpAuthentication::with_fn(validator)` として適用する。
/// ヘッダーが無い・形式不正の場合も `None` で受け取り、JSON 形式の 401 を返す。
pub async fn validator(req: ServiceRequest, credentials: Option<BearerAuth>) -> ValidatorResult {
    match credentials {
        Some(c) => authenticate(req, c.token(), SCOPE_ACCESS),
        None => Err((missing_token(), req)),
    }
}

#[derive(Deserialize)]
struct TokenQuery {
    token: Option<String>,
}

/// ストリーム / カバー画像用。`Authorization: Bearer <access token>` に加えて、
/// `<audio src>` / `<img src>` から使えるように `?token=<media token>` も受け付ける。
/// クエリで渡せるのは読み取り専用の media スコープのトークンだけ。
pub async fn media_validator(
    req: ServiceRequest,
    credentials: Option<BearerAuth>,
) -> ValidatorResult {
    if let Some(c) = credentials {
        return authenticate(req, c.token(), SCOPE_ACCESS);
    }
    let token = web::Query::<TokenQuery>::from_query(req.query_string())
        .ok()
        .and_then(|q| q.into_inner().token);
    match token {
        Some(t) => authenticate(req, &t, SCOPE_MEDIA),
        None => Err((missing_token(), req)),
    }
}

fn missing_token() -> Error {
    AppError::Unauthorized("Missing or malformed bearer token".to_string()).into()
}

fn authenticate(req: ServiceRequest, token: &str, scope: &str) -> ValidatorResult {
    let Some(settings) = req.app_data::<web::Data<Settings>>().cloned() else {
        tracing::error!("Settings not registered as app data");
        return Err((
            AppError::InternalError("Server misconfiguration".to_string()).into(),
            req,
        ));
    };

    let claims = match AuthService::verify_token(token, &settings, scope) {
        Ok(c) => c,
        Err(e) => return Err((e.into(), req)),
    };

    let Ok(user_id) = Uuid::parse_str(&claims.sub) else {
        return Err((
            AppError::Unauthorized("Invalid user ID in token".to_string()).into(),
            req,
        ));
    };

    req.extensions_mut().insert(claims);
    req.extensions_mut().insert(user_id);
    Ok(req)
}
