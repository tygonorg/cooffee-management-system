use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;

pub const VALID_PAPER_WIDTHS: &[&str] = &["80mm", "58mm"];

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct StoreSettings {
    pub id: i32,
    pub store_name: String,
    pub address: String,
    pub phone: String,
    pub bank_bin: String,
    pub bank_account_no: String,
    pub bank_account_name: String,
    pub vat_percent: i32,
    pub receipt_paper_width: String,
    pub receipt_footer: String,
    pub timezone: String,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateStoreSettingsRequest {
    pub store_name: String,
    #[serde(default)]
    pub address: String,
    #[serde(default)]
    pub phone: String,
    #[serde(default)]
    pub bank_bin: String,
    #[serde(default)]
    pub bank_account_no: String,
    #[serde(default)]
    pub bank_account_name: String,
    #[serde(default)]
    pub vat_percent: i32,
    pub receipt_paper_width: String,
    #[serde(default)]
    pub receipt_footer: String,
    pub timezone: String,
}
