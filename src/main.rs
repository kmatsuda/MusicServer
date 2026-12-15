use actix_web::{App, HttpServer};
use music_server::{app, config, db, services};
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

#[actix_web::main]
async fn main() -> std::io::Result<()> {
    // Load environment variables from .env file
    dotenvy::dotenv().ok();

    // Initialize logging (also receives `log` records, e.g. the access log)
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info,music_server=debug".into()),
        )
        .with(tracing_subscriber::fmt::layer())
        .init();

    tracing::info!("Starting Music Server...");

    let settings = config::Settings::load().expect("Failed to load configuration");
    tracing::info!("Configuration loaded successfully");
    if settings.jwt_secret_is_weak() {
        tracing::warn!(
            "JWT secret is a sample value or shorter than 32 characters; \
             set MUSIC_SERVER__JWT__SECRET to a long random string"
        );
    }

    let db_pool = db::create_pool(&settings.database.url, settings.database.max_connections)
        .await
        .expect("Failed to create database pool");
    tracing::info!("Database connection pool created");

    // Fail fast: serving on a half-migrated schema is worse than not starting
    db::run_migrations(&db_pool)
        .await
        .expect("Failed to run database migrations");
    tracing::info!("Database migrations completed successfully");

    let bind_address = format!("{}:{}", settings.server.host, settings.server.port);

    // File watcher runs in the background for the lifetime of the server
    let watcher = services::FileWatcherService::new(
        db_pool.clone(),
        settings.library.music_folder.clone(),
        settings.library.cover_art_folder.clone(),
    );
    tokio::spawn(async move {
        if let Err(e) = watcher.start().await {
            tracing::error!("File watcher service error: {}", e);
        }
    });

    let state = app::AppState::new(db_pool, settings);

    tracing::info!("Starting HTTP server at http://{}", bind_address);

    HttpServer::new(move || {
        let state = state.clone();
        App::new()
            .wrap(app::security_headers())
            .wrap(app::request_logger())
            .configure(move |cfg| app::configure_app(cfg, state))
    })
    .bind(&bind_address)?
    .run()
    .await
}
