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
    // Phase 1 backward-compatible additions
    pub today_revenue: Option<i64>,
    pub paid_orders_today: Option<i64>,
    pub average_order_value: Option<i64>,
    pub open_tables_count: Option<i64>,
    pub active_products_count: Option<i64>,
    pub current_cash_balance: Option<i64>,
    // Phase 3 backward-compatible additions (populated for admin/manager)
    pub low_stock_count: Option<i64>,
    pub expiring_batches_count: Option<i64>,
    pub unpaid_payables_total: Option<i64>,
}
