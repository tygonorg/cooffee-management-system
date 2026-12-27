use serde::Serialize;

use crate::models::{StoreSettings, UserPublic};

#[derive(Debug, Serialize)]
pub struct HealthResponse {
    pub status: &'static str,
    pub app_name: &'static str,
    pub version: &'static str,
    pub db_driver: &'static str,
    pub timezone: String,
}

#[derive(Debug, Serialize)]
pub struct OverviewResponse {
    pub current_user: UserPublic,
    pub store: StoreSettings,
    pub db_driver: &'static str,
    pub version: &'static str,
    pub total_users: Option<i64>,
    pub active_users: Option<i64>,
    pub pin_enabled_users: Option<i64>,
    pub recent_audit_count: Option<i64>,
    pub vietqr_configured: bool,
}
