use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;

use crate::error::{AppError, AppResult};

pub const VALID_TABLE_STATUSES: [&str; 4] = [
    "available",
    "occupied",
    "reserved",
    "waiting_payment",
];

pub fn validate_table_status(status: &str) -> AppResult<String> {
    let normalized = status.trim().to_lowercase();
    if VALID_TABLE_STATUSES.contains(&normalized.as_str()) {
        Ok(normalized)
    } else {
        Err(AppError::BadRequest(
            "Trạng thái bàn không hợp lệ. Chỉ chấp nhận: available, occupied, reserved, waiting_payment."
                .to_string(),
        ))
    }
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct Zone {
    pub id: String,
    pub name: String,
    pub sort_order: i32,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
pub struct CreateZoneRequest {
    pub name: String,
    #[serde(default)]
    pub sort_order: i32,
    #[serde(default = "default_true")]
    pub is_active: bool,
}

#[derive(Debug, Deserialize)]
pub struct UpdateZoneRequest {
    pub name: Option<String>,
    pub sort_order: Option<i32>,
    pub is_active: Option<bool>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct CafeTableRow {
    pub id: String,
    pub zone_id: String,
    pub zone_name: String,
    pub name: String,
    pub capacity: i32,
    pub status: String,
    pub sort_order: i32,
    pub is_active: bool,
    pub qr_token: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CafeTableWithOrder {
    pub id: String,
    pub zone_id: String,
    pub zone_name: String,
    pub name: String,
    pub capacity: i32,
    pub status: String,
    pub sort_order: i32,
    pub is_active: bool,
    pub qr_token: Option<String>,
    pub active_order_id: Option<String>,
    pub active_invoice_number: Option<String>,
    pub active_order_count: i64,
    pub opened_at: Option<DateTime<Utc>>,
    pub current_total: Option<i64>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, Default)]
pub struct ListTablesQuery {
    pub zone_id: Option<String>,
    pub status: Option<String>,
    pub include_inactive: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct CreateTableRequest {
    pub zone_id: String,
    pub name: String,
    #[serde(default = "default_capacity")]
    pub capacity: i32,
    #[serde(default = "default_available")]
    pub status: String,
    #[serde(default)]
    pub sort_order: i32,
    #[serde(default = "default_true")]
    pub is_active: bool,
}

#[derive(Debug, Deserialize)]
pub struct UpdateTableRequest {
    pub zone_id: Option<String>,
    pub name: Option<String>,
    pub capacity: Option<i32>,
    pub status: Option<String>,
    pub sort_order: Option<i32>,
    pub is_active: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct TransferTableRequest {
    pub target_table_id: String,
    pub order_id: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct MergeTablesRequest {
    pub target_table_id: String,
    pub source_order_id: Option<String>,
    pub target_order_id: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct SplitOrderItemSelection {
    pub order_item_id: String,
    pub quantity: i32,
}

#[derive(Debug, Deserialize)]
pub struct SplitOrderRequest {
    pub target_table_id: Option<String>,
    #[serde(default)]
    pub items: Vec<SplitOrderItemSelection>,
    #[serde(default)]
    pub notes: String,
}

fn default_true() -> bool {
    true
}

fn default_capacity() -> i32 {
    4
}

fn default_available() -> String {
    "available".to_string()
}
