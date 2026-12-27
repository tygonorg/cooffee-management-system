use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;

#[derive(Debug, Clone, Serialize)]
pub struct SystemInfoResponse {
    pub app_name: &'static str,
    pub version: &'static str,
    pub db_driver: &'static str,
    pub timezone: String,
    pub auth_rate_limit_per_min: u32,
    pub backup_dir: String,
    pub total_backups: i64,
    pub security_headers_enabled: bool,
}

#[derive(Debug, Clone, FromRow)]
pub struct BackupRecordRow {
    pub id: String,
    pub filename: String,
    pub driver: String,
    pub size_bytes: i64,
    pub created_by: Option<String>,
    pub created_by_name: Option<String>,
    pub note: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct BackupRecordView {
    pub id: String,
    pub filename: String,
    pub driver: String,
    pub size_bytes: i64,
    pub created_by: Option<String>,
    pub created_by_name: Option<String>,
    pub note: String,
    pub file_exists: bool,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, Default)]
pub struct CreateBackupRequest {
    #[serde(default)]
    pub note: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct BackupVerifyResponse {
    pub id: String,
    pub filename: String,
    pub driver: String,
    pub ok: bool,
    pub file_exists: bool,
    pub size_bytes: i64,
    pub table_count: i64,
    pub integrity_message: String,
    pub checked_at: DateTime<Utc>,
}
