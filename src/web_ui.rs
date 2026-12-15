//! Web UI: a single-page app (plain HTML/CSS/JS, no build step) embedded in
//! the binary, so the server is a single file to deploy. It talks to the JSON
//! API with the access token kept in `localStorage`.

use actix_web::http::header::{self, HeaderValue};
use actix_web::middleware::Compress;
use actix_web::{web, HttpRequest, HttpResponse};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

struct Asset {
    content_type: &'static str,
    body: &'static str,
}

const INDEX_HTML: Asset = Asset {
    content_type: "text/html; charset=utf-8",
    body: include_str!("../static/index.html"),
};
const APP_JS: Asset = Asset {
    content_type: "text/javascript; charset=utf-8",
    body: include_str!("../static/app.js"),
};
const STYLE_CSS: Asset = Asset {
    content_type: "text/css; charset=utf-8",
    body: include_str!("../static/style.css"),
};
const FAVICON_SVG: Asset = Asset {
    content_type: "image/svg+xml",
    body: include_str!("../static/favicon.svg"),
};

fn etag(body: &str) -> String {
    let mut hasher = DefaultHasher::new();
    body.hash(&mut hasher);
    format!("\"{:016x}\"", hasher.finish())
}

/// Serve an embedded asset; revalidated on every load (`no-cache`) and
/// answered with 304 when the browser's copy is current.
fn serve(req: &HttpRequest, asset: &Asset) -> HttpResponse {
    let tag = etag(asset.body);
    let matches = req
        .headers()
        .get(header::IF_NONE_MATCH)
        .and_then(|v| v.to_str().ok())
        .map(|v| v.split(',').any(|t| t.trim() == tag))
        .unwrap_or(false);

    let mut builder = if matches {
        HttpResponse::NotModified()
    } else {
        HttpResponse::Ok()
    };
    builder
        .insert_header((header::CACHE_CONTROL, HeaderValue::from_static("no-cache")))
        .insert_header((header::ETAG, tag));
    if matches {
        builder.finish()
    } else {
        builder
            .insert_header((header::CONTENT_TYPE, asset.content_type))
            .body(asset.body)
    }
}

async fn index(req: HttpRequest) -> HttpResponse {
    serve(&req, &INDEX_HTML)
}
async fn app_js(req: HttpRequest) -> HttpResponse {
    serve(&req, &APP_JS)
}
async fn style_css(req: HttpRequest) -> HttpResponse {
    serve(&req, &STYLE_CSS)
}
async fn favicon(req: HttpRequest) -> HttpResponse {
    serve(&req, &FAVICON_SVG)
}

pub fn configure(cfg: &mut web::ServiceConfig) {
    cfg.service(
        web::resource("/")
            .wrap(Compress::default())
            .route(web::get().to(index)),
    )
    .service(
        web::scope("/static")
            .wrap(Compress::default())
            .route("/app.js", web::get().to(app_js))
            .route("/style.css", web::get().to(style_css))
            .route("/favicon.svg", web::get().to(favicon)),
    );
}
