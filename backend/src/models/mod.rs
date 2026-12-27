use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;

pub const VALID_STATUSES: &[&str] = &["active", "pending", "completed", "archived"];

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct Item {
    pub id: String,
    pub title: String,
    pub category: String,
    pub status: String,
    pub value: f64,
    pub notes: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
pub struct CreateItemRequest {
    pub title: String,
    pub category: String,
    #[serde(default = "default_status")]
    pub status: String,
    #[serde(default)]
    pub value: f64,
    #[serde(default)]
    pub notes: String,
}

#[derive(Debug, Deserialize)]
pub struct UpdateItemRequest {
    pub title: Option<String>,
    pub category: Option<String>,
    pub status: Option<String>,
    pub value: Option<f64>,
    pub notes: Option<String>,
}

#[derive(Debug, Deserialize, Default)]
pub struct ListItemsQuery {
    pub status: Option<String>,
    pub category: Option<String>,
    pub search: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct CategoryBreakdown {
    pub category: String,
    pub count: i64,
    pub total_value: f64,
}

#[derive(Debug, Serialize)]
pub struct DashboardSummary {
    pub total_items: i64,
    pub active_items: i64,
    pub pending_items: i64,
    pub completed_items: i64,
    pub total_value: f64,
    pub by_category: Vec<CategoryBreakdown>,
}

#[derive(Debug, Serialize)]
pub struct HealthResponse {
    pub status: &'static str,
    pub db_driver: &'static str,
    pub version: &'static str,
}

fn default_status() -> String {
    "active".to_string()
}

pub fn validate_status(status: &str) -> Result<(), String> {
    if VALID_STATUSES.contains(&status) {
        Ok(())
    } else {
        Err(format!(
            "Invalid status '{}'. Allowed: {}",
            status,
            VALID_STATUSES.join(", ")
        ))
    }
}
