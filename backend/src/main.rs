mod auth;
mod config;
mod db;
mod error;
mod models;
mod realtime;
mod routes;

#[cfg(test)]
mod tests;

use std::net::SocketAddr;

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

    let assigned_qr = db.ensure_all_tables_have_qr_tokens().await?;
    if assigned_qr > 0 {
        tracing::info!(count = assigned_qr, "Đã tự động sinh mã qr_token cho các bàn còn thiếu");
    }

    tracing::info!(
        rate_limit_per_min = cfg.auth_rate_limit_per_min,
        backup_dir = %cfg.backup_dir,
        "Đã nạp cấu hình Production Hardening"
    );

    let app = routes::create_router(db, cfg.clone());
    let listener = TcpListener::bind(cfg.addr()).await?;

    tracing::info!("Cafe Management API đang lắng nghe tại http://{}", cfg.addr());
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown_signal())
    .await?;

    tracing::info!("Cafe Management API đã tắt an toàn.");
    Ok(())
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };

    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut signal) =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            signal.recv().await;
        }
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {
            tracing::info!("Nhận tín hiệu Ctrl+C, bắt đầu graceful shutdown...");
        }
        _ = terminate => {
            tracing::info!("Nhận tín hiệu SIGTERM, bắt đầu graceful shutdown...");
        }
    }
}
