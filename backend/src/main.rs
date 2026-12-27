mod config;
mod db;
mod error;
mod models;
mod routes;

use tokio::net::TcpListener;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

use crate::{config::Config, db::DbPool};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Load backend/.env if present (safe to ignore if absent, e.g. in Docker)
    dotenvy::dotenv().ok();

    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "dashboard_backend=debug,tower_http=info".into()),
        )
        .with(tracing_subscriber::fmt::layer())
        .init();

    let cfg = Config::from_env();

    let db = DbPool::connect(&cfg.database_url).await?;
    tracing::info!(driver = db.driver_name(), "Connected to database");

    db.run_migrations().await?;
    tracing::info!("Database migrations applied");

    if cfg.seed_demo_data {
        db.seed_demo_items_if_empty().await?;
    }

    let app = routes::create_router(db, &cfg.cors_origin);
    let listener = TcpListener::bind(cfg.addr()).await?;

    tracing::info!("Server listening on http://{}", cfg.addr());
    axum::serve(listener, app).await?;

    Ok(())
}
