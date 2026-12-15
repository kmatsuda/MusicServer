pub mod albums;
pub mod artists;
pub mod auth;
pub mod library;
pub mod pagination;
pub mod search;
pub mod stream;
pub mod tracks;

pub use albums::configure as configure_albums;
pub use artists::configure as configure_artists;
pub use auth::configure as configure_auth;
pub use library::configure as configure_library;
pub use search::configure as configure_search;
pub use stream::configure as configure_stream;
pub use tracks::configure as configure_tracks;
