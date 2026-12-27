pub mod items;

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
                .busy_timeout(Duration::from_secs(5));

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
                "Unsupported DATABASE_URL scheme: '{}'. Expected 'sqlite:' or 'postgres://'.",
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
                    "Failed to create SQLite directory '{}': {}",
                    parent.display(),
                    e
                ))
            })?;
        }
    }

    Ok(())
}
