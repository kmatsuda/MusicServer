pub mod auth;
pub mod metadata;
pub mod scanner;
pub mod watcher;

pub use auth::AuthService;
pub use metadata::MetadataExtractor;
pub use scanner::LibraryScanner;
pub use watcher::FileWatcherService;
