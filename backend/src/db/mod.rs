pub mod audit;
pub mod cash_ledger;
pub mod crm;
pub mod dashboard;
pub mod finance;
pub mod hr;
pub mod inventory;
pub mod kds;
pub mod menu;
pub mod orders;
pub mod promotions;
pub mod qr_orders;
pub mod recipes;
pub mod reports;
pub mod settings;
pub mod shifts;
pub mod backups;
pub mod suppliers;
pub mod tables;
pub mod time;
pub mod users;

use std::{path::Path, str::FromStr, time::Duration};

use sqlx::{
    PgPool, SqlitePool,
    postgres::PgPoolOptions,
    sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions},
};

use crate::error::{AppError, AppResult};

#[derive(Clone)]
pub enum DbPool {
    Sqlite(SqlitePool),
    Postgres(PgPool),
}

impl DbPool {
    /// Connects to SQLite or PostgreSQL automatically based on `DATABASE_URL`.
    /// - `sqlite:...` -> SQLite (default for local dev)
    /// - `postgres://...` or `postgresql://...` -> PostgreSQL
    pub async fn connect(database_url: &str) -> AppResult<Self> {
        if database_url.starts_with("sqlite:") {
            ensure_sqlite_parent_dir(database_url)?;

            let options = SqliteConnectOptions::from_str(database_url)?
                .create_if_missing(true)
                .journal_mode(SqliteJournalMode::Wal)
                .foreign_keys(true)
                .busy_timeout(Duration::from_secs(10));

            let pool = SqlitePoolOptions::new()
                .max_connections(5)
                .connect_with(options)
                .await?;

            Ok(Self::Sqlite(pool))
        } else if database_url.starts_with("postgres://")
            || database_url.starts_with("postgresql://")
        {
            let pool = PgPoolOptions::new()
                .max_connections(10)
                .acquire_timeout(Duration::from_secs(10))
                .connect(database_url)
                .await?;

            Ok(Self::Postgres(pool))
        } else {
            Err(AppError::Config(format!(
                "DATABASE_URL không được hỗ trợ: '{}'. Chỉ hỗ trợ 'sqlite:' hoặc 'postgres://'.",
                database_url
            )))
        }
    }

    pub fn driver_name(&self) -> &'static str {
        match self {
            Self::Sqlite(_) => "sqlite",
            Self::Postgres(_) => "postgres",
        }
    }

    pub async fn run_migrations(&self) -> AppResult<()> {
        match self {
            Self::Sqlite(pool) => {
                sqlx::migrate!("./migrations/sqlite").run(pool).await?;
            }
            Self::Postgres(pool) => {
                sqlx::migrate!("./migrations/postgres").run(pool).await?;
            }
        }
        self.ensure_all_tables_have_qr_tokens().await?;
        Ok(())
    }

    pub async fn ping(&self) -> AppResult<()> {
        match self {
            Self::Sqlite(pool) => {
                sqlx::query("SELECT 1").execute(pool).await?;
            }
            Self::Postgres(pool) => {
                sqlx::query("SELECT 1").execute(pool).await?;
            }
        }
        Ok(())
    }

    pub async fn seed_demo_data_if_empty(&self, default_timezone: &str) -> AppResult<()> {
        let seeded_users = self.seed_demo_users_if_empty().await?;
        let seeded_settings = self.seed_default_settings_if_empty(default_timezone).await?;
        let seeded_menu = self.seed_demo_menu_if_empty().await?;
        let seeded_tables = self.seed_demo_zones_tables_if_empty().await?;
        let seeded_phase3 = self.seed_demo_phase3_if_empty(default_timezone).await?;
        let seeded_phase4 = self.seed_demo_phase4_if_empty().await?;
        let seeded_phase5 = self.seed_demo_phase5_if_empty().await?;

        if seeded_users || seeded_settings || seeded_menu || seeded_tables || seeded_phase3 || seeded_phase4 || seeded_phase5 {
            self.record_audit_log(crate::models::NewAuditLog {
                user_id: None,
                action: "system.seed".to_string(),
                entity_type: "system".to_string(),
                entity_id: None,
                details: serde_json::json!({
                    "seeded_users": seeded_users,
                    "seeded_settings": seeded_settings,
                    "seeded_menu": seeded_menu,
                    "seeded_tables": seeded_tables,
                    "seeded_phase3": seeded_phase3,
                    "seeded_phase4": seeded_phase4,
                    "seeded_phase5": seeded_phase5,
                    "timezone": default_timezone,
                }),
            })
            .await?;
        }

        Ok(())
    }
}

fn ensure_sqlite_parent_dir(database_url: &str) -> AppResult<()> {
    let without_scheme = database_url
        .strip_prefix("sqlite://")
        .or_else(|| database_url.strip_prefix("sqlite:"))
        .unwrap_or(database_url);

    let file_part = without_scheme.split('?').next().unwrap_or("");
    if file_part.is_empty() || file_part == ":memory:" {
        return Ok(());
    }

    if let Some(parent) = Path::new(file_part).parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|e| {
                AppError::Config(format!(
                    "Không thể tạo thư mục SQLite '{}': {}",
                    parent.display(),
                    e
                ))
            })?;
        }
    }

    Ok(())
}
