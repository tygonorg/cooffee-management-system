use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;

use crate::{
    error::{AppError, AppResult},
    models::OrderItemModifier,
};

pub const VALID_KITCHEN_STATUSES: [&str; 4] = ["pending", "preparing", "ready", "served"];

pub fn validate_kitchen_status(status: &str) -> AppResult<String> {
    let normalized = status.trim().to_lowercase();
    if VALID_KITCHEN_STATUSES.contains(&normalized.as_str()) {
        Ok(normalized)
    } else {
        Err(AppError::BadRequest(
            "Trạng thái pha chế không hợp lệ. Chỉ chấp nhận: pending, preparing, ready, served."
                .to_string(),
        ))
    }
}

pub fn derive_overall_kitchen_status(statuses: &[&str]) -> String {
    if statuses.is_empty() {
        return "pending".to_string();
    }
    if statuses.iter().all(|s| *s == "served") {
        return "served".to_string();
    }
    if statuses.iter().all(|s| *s == "ready" || *s == "served") {
        return "ready".to_string();
    }
    if statuses
        .iter()
        .any(|s| *s == "preparing" || *s == "ready" || *s == "served")
    {
        return "preparing".to_string();
    }
    "pending".to_string()
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct KdsOrderHeaderRow {
    pub id: String,
    pub invoice_number: String,
    pub channel: String,
    pub delivery_source: Option<String>,
    pub table_id: Option<String>,
    pub table_name: Option<String>,
    pub zone_name: Option<String>,
    pub status: String,
    pub notes: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct KdsOrderItemRow {
    pub id: String,
    pub order_id: String,
    pub product_id: Option<String>,
    pub product_name_snapshot: String,
    pub variant_name_snapshot: String,
    pub quantity: i32,
    pub notes: String,
    pub kitchen_status: String,
    pub kitchen_updated_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct KdsOrderItem {
    pub id: String,
    pub order_id: String,
    pub product_id: Option<String>,
    pub product_name_snapshot: String,
    pub variant_name_snapshot: String,
    pub quantity: i32,
    pub notes: String,
    pub kitchen_status: String,
    pub kitchen_updated_at: Option<DateTime<Utc>>,
    pub modifiers: Vec<OrderItemModifier>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct KdsOrderCard {
    pub id: String,
    pub invoice_number: String,
    pub channel: String,
    pub delivery_source: Option<String>,
    pub table_id: Option<String>,
    pub table_name: Option<String>,
    pub zone_name: Option<String>,
    pub status: String,
    pub overall_status: String,
    pub notes: String,
    pub elapsed_seconds: i64,
    pub items: Vec<KdsOrderItem>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, Default)]
pub struct KdsQueueQuery {
    pub status: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateKitchenStatusRequest {
    #[serde(alias = "status")]
    pub kitchen_status: String,
}

#[derive(Debug, Deserialize, Default)]
pub struct KdsStreamQuery {
    pub token: Option<String>,
}
