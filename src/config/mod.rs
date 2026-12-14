use serde::Deserialize;
use std::env;

#[derive(Debug, Clone, Deserialize)]
pub struct Settings {
    pub server: ServerSettings,
    pub database: DatabaseSettings,
    pub jwt: JwtSettings,
    pub library: LibrarySettings,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ServerSettings {
    pub host: String,
    pub port: u16,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DatabaseSettings {
    pub url: String,
    pub max_connections: u32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct JwtSettings {
    pub secret: String,
    pub expiration_hours: i64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct LibrarySettings {
    pub music_folder: String,
    pub cover_art_folder: String,
}

impl Settings {
    pub fn load() -> Result<Self, config::ConfigError> {
        let mut cfg = config::Config::default();
        
        // Add config file (optional)
        cfg.merge(config::File::with_name("config").required(false))
            .unwrap_or_else(|_| cfg.clone());
        
        // Add environment variables with prefix
        cfg.merge(config::Environment::with_prefix("MUSIC_SERVER").separator("__"))
            .unwrap_or_else(|_| cfg.clone());

        // Set defaults
        cfg.set_default("server.host", "127.0.0.1")?;
        cfg.set_default("server.port", 8080)?;
        cfg.set_default("database.max_connections", 5)?;
        cfg.set_default("jwt.expiration_hours", 24)?;
        cfg.set_default("library.cover_art_folder", "./data/covers")?;

        cfg.try_into()
    }

    pub fn database_url(&self) -> &str {
        &self.database.url
    }
}
