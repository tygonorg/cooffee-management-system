use axum::{Json, extract::State};
use serde_json::json;

use crate::{
    auth::AuthUser,
    error::AppResult,
    models::{
        NewAuditLog, OverviewResponse, SalesSummaryResponse, StoreSettings,
        UpdateStoreSettingsRequest, UserRole,
    },
    routes::AppState,
};

pub async fn get_settings(
    _auth: AuthUser,
    State(state): State<AppState>,
) -> AppResult<Json<StoreSettings>> {
    let settings = state
        .db
        .get_store_settings(&state.config.store_timezone)
        .await?;
    Ok(Json(settings))
}

pub async fn update_settings(
    auth: AuthUser,
    State(state): State<AppState>,
    Json(payload): Json<UpdateStoreSettingsRequest>,
) -> AppResult<Json<StoreSettings>> {
    auth.require_roles(&[UserRole::Admin])?;

    let updated = state.db.update_store_settings(payload).await?;

    state
        .db
        .record_audit_log(NewAuditLog {
            user_id: Some(auth.id().to_string()),
            action: "settings.update".to_string(),
            entity_type: "store_settings".to_string(),
            entity_id: Some("1".to_string()),
            details: json!({
                "store_name": updated.store_name,
                "bank_bin": updated.bank_bin,
                "bank_account_no": updated.bank_account_no,
                "vat_percent": updated.vat_percent,
                "receipt_paper_width": updated.receipt_paper_width,
                "timezone": updated.timezone,
                "loyalty_earn_vnd_per_point": updated.loyalty_earn_vnd_per_point,
                "loyalty_redeem_vnd_per_point": updated.loyalty_redeem_vnd_per_point,
                "loyalty_silver_threshold": updated.loyalty_silver_threshold,
                "loyalty_gold_threshold": updated.loyalty_gold_threshold,
            }),
        })
        .await?;

    Ok(Json(updated))
}

pub async fn overview(
    auth: AuthUser,
    State(state): State<AppState>,
) -> AppResult<Json<OverviewResponse>> {
    let store = state
        .db
        .get_store_settings(&state.config.store_timezone)
        .await?;
    let vietqr_configured = !store.bank_bin.is_empty() && !store.bank_account_no.is_empty();

    let (total_users, active_users, pin_enabled_users, recent_audit_count) =
        if auth.role().is_management() {
            let (total, active, pin_enabled) = state.db.user_stats().await?;
            let audit_count = state.db.count_audit_logs().await?;
            (Some(total), Some(active), Some(pin_enabled), Some(audit_count))
        } else {
            (None, None, None, None)
        };

    // Phase 1 operational metrics (backward-compatible additions)
    let (open_tables_count, _) = state.db.count_open_tables().await?;
    let active_products_count = state.db.count_active_products().await?;
    let (today_revenue, paid_orders_today, average_order_value, current_cash_balance) =
        if auth.role().is_management() {
            let summary = state.db.get_sales_summary(&store.timezone).await?;
            (
                Some(summary.today_revenue),
                Some(summary.paid_orders_count),
                Some(summary.average_order_value),
                Some(summary.current_cash_balance),
            )
        } else {
            (None, None, None, None)
        };

    // Phase 3 operational metrics (admin/manager only)
    let (low_stock_count, expiring_batches_count, unpaid_payables_total) =
        if auth.role().is_management() {
            let alerts = state.db.get_inventory_alerts(&store.timezone).await?;
            let payables = state.db.get_payables_summary(&store.timezone).await?;
            (
                Some(alerts.low_stock_count),
                Some(alerts.expiring_count),
                Some(payables.total_outstanding),
            )
        } else {
            (None, None, None)
        };

    Ok(Json(OverviewResponse {
        current_user: auth.user,
        store,
        db_driver: state.db.driver_name(),
        version: env!("CARGO_PKG_VERSION"),
        total_users,
        active_users,
        pin_enabled_users,
        recent_audit_count,
        vietqr_configured,
        today_revenue,
        paid_orders_today,
        average_order_value,
        open_tables_count: Some(open_tables_count),
        active_products_count: Some(active_products_count),
        current_cash_balance,
        low_stock_count,
        expiring_batches_count,
        unpaid_payables_total,
    }))
}

pub async fn sales_summary(
    auth: AuthUser,
    State(state): State<AppState>,
) -> AppResult<Json<SalesSummaryResponse>> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager, UserRole::Cashier])?;
    let summary = state
        .db
        .get_sales_summary(&state.config.store_timezone)
        .await?;
    Ok(Json(summary))
}
