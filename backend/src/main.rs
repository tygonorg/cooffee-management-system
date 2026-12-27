mod auth;
mod config;
mod db;
mod error;
mod models;
mod realtime;
mod routes;

#[cfg(test)]
mod tests;

use tokio::net::TcpListener;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

use crate::{config::Config, db::DbPool};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    dotenvy::dotenv().ok();

    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "cafe_management_backend=debug,tower_http=info".into()),
        )
        .with(tracing_subscriber::fmt::layer())
        .init();

    let cfg = Config::from_env();
    if cfg.jwt_secret_is_default {
        tracing::warn!(
            "JWT_SECRET chưa được cấu hình — đang dùng secret mặc định cho môi trường dev. Hãy đặt JWT_SECRET mạnh trước khi lên production!"
        );
    }

    let db = DbPool::connect(&cfg.database_url).await?;
    tracing::info!(driver = db.driver_name(), "Đã kết nối cơ sở dữ liệu");

    db.run_migrations().await?;
    tracing::info!("Đã chạy migrations thành công");

    if cfg.seed_demo_data {
        db.seed_demo_data_if_empty(&cfg.store_timezone).await?;
    }

    let app = routes::create_router(db, cfg.clone());
    let listener = TcpListener::bind(cfg.addr()).await?;

    tracing::info!("Cafe Management API đang lắng nghe tại http://{}", cfg.addr());
    axum::serve(listener, app).await?;

    Ok(())
}
