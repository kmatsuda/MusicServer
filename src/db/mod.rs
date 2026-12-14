use sqlx::postgres::{PgPool, PgPoolOptions};
use std::time::Duration;

pub async fn create_pool(database_url: &str, max_connections: u32) -> Result<PgPool, sqlx::Error> {
    PgPoolOptions::new()
        .max_connections(max_connections)
        .acquire_timeout(Duration::from_secs(30))
        .connect(database_url)
        .await
}

pub async fn run_migrations(pool: &PgPool) -> Result<(), sqlx::Error> {
    // Read and execute migrations manually since sqlx::migrate! requires build-time setup
    // For production, consider using sqlx-cli or sqlx::migrate!
    
    let migration_sql = include_str!("../../migrations/001_initial_schema.sql");
    
    sqlx::raw_sql(migration_sql)
        .execute(pool)
        .await?;
    
    Ok(())
}
