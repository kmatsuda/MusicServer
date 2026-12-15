mod config;
mod db;
mod error;
mod handlers;
mod middleware;
mod models;
mod services;

use actix_web::{http::StatusCode, web, App, HttpResponse, HttpServer};
use error::{json_error, AppError};
use actix_web_httpauth::middleware::HttpAuthentication;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

#[actix_web::main]
async fn main() -> std::io::Result<()> {
    // Load environment variables from .env file
    dotenvy::dotenv().ok();

    // Initialize logging
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info,music_server=debug".into()),
        )
        .with(tracing_subscriber::fmt::layer())
        .init();

    tracing::info!("Starting Music Server...");

    // Load configuration
    let settings = config::Settings::load().expect("Failed to load configuration");
    tracing::info!("Configuration loaded successfully");

    // Create database connection pool
    let db_pool = db::create_pool(&settings.database.url, settings.database.max_connections)
        .await
        .expect("Failed to create database pool");
    tracing::info!("Database connection pool created");

    // Run migrations (fail fast: serving on a half-migrated schema is worse than not starting)
    db::run_migrations(&db_pool)
        .await
        .expect("Failed to run database migrations");
    tracing::info!("Database migrations completed successfully");

    let server_host = settings.server.host.clone();
    let server_port = settings.server.port;
    let bind_address = format!("{}:{}", server_host, server_port);

    // Start file watcher service in a background task
    let watcher_pool = db_pool.clone();
    let watcher_music_folder = settings.library.music_folder.clone();
    let watcher_cover_folder = settings.library.cover_art_folder.clone();
    
    tokio::spawn(async move {
        let watcher = services::FileWatcherService::new(
            watcher_pool,
            watcher_music_folder,
            watcher_cover_folder,
        );
        
        if let Err(e) = watcher.start().await {
            tracing::error!("File watcher service error: {}", e);
        }
    });

    tracing::info!("Starting HTTP server at {}", bind_address);

    // Start HTTP server
    HttpServer::new(move || {
        App::new()
            .app_data(web::Data::new(db_pool.clone()))
            .app_data(web::Data::new(settings.clone()))
            // Extractor failures use the same JSON error format as AppError.
            .app_data(web::QueryConfig::default().error_handler(|err, _| {
                AppError::BadRequest(format!("Invalid query parameters: {}", err)).into()
            }))
            .app_data(web::JsonConfig::default().error_handler(|err, _| {
                AppError::BadRequest(format!("Invalid request body: {}", err)).into()
            }))
            .app_data(web::PathConfig::default().error_handler(|_, _| {
                AppError::BadRequest("Invalid id in path".to_string()).into()
            }))
            .route("/health", web::get().to(health_check))
            .route("/", web::get().to(index))
            .service(
                web::scope("/api")
                    // Public: register / login
                    .configure(handlers::configure_auth)
                    // Everything else under /api requires a valid JWT
                    .service(
                        web::scope("")
                            .wrap(HttpAuthentication::with_fn(middleware::validator))
                            .configure(handlers::configure_library)
                            .configure(handlers::configure_artists)
                            .configure(handlers::configure_albums)
                            .configure(handlers::configure_tracks)
                            .configure(handlers::configure_search)
                            .configure(handlers::configure_stream),
                    ),
            )
            .default_service(web::to(not_found))
    })
    .bind(&bind_address)?
    .run()
    .await
}

async fn health_check() -> HttpResponse {
    HttpResponse::Ok().json(serde_json::json!({
        "status": "ok",
        "service": "music-server"
    }))
}

async fn not_found() -> HttpResponse {
    json_error(StatusCode::NOT_FOUND, "not_found", "Resource not found")
}

async fn index() -> HttpResponse {
    HttpResponse::Ok().body("Music Server API - v0.1.0")
}
