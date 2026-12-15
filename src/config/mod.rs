use serde::Deserialize;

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
        config::Config::builder()
            // Add config file (optional)
            .add_source(config::File::with_name("config").required(false))
            // Add environment variables with prefix
            .add_source(config::Environment::with_prefix("MUSIC_SERVER").separator("__"))
            // Set defaults
            .set_default("server.host", "127.0.0.1")?
            .set_default("server.port", 8080)?
            .set_default("database.max_connections", 5)?
            .set_default("jwt.expiration_hours", 24)?
            .set_default("library.cover_art_folder", "./data/covers")?
            .build()?
            .try_deserialize()
    }

    /// True for the sample secrets shipped in the examples or anything too short.
    pub fn jwt_secret_is_weak(&self) -> bool {
        let secret = &self.jwt.secret;
        secret.len() < 32 || secret.contains("change-this") || secret.contains("your-secret")
    }
}
