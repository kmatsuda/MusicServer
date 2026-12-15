//! Music Server: a self-hosted music streaming server.
//!
//! The binary (`src/main.rs`) loads configuration, runs migrations, starts the
//! file watcher and serves [`app::configure_app`]. Integration tests build the
//! same app with `actix_web::test`.

pub mod app;
pub mod config;
pub mod db;
pub mod error;
pub mod handlers;
pub mod middleware;
pub mod models;
pub mod services;
pub mod web_ui;
