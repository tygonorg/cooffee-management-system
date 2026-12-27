use axum::{
    Json,
    extract::{Query, State},
};

use crate::{
    auth::AuthUser,
    error::AppResult,
    models::{CashLedgerQuery, CashLedgerResponse, UserRole},
    routes::AppState,
};

pub async fn list_cash_ledger(
    auth: AuthUser,
    State(state): State<AppState>,
    Query(query): Query<CashLedgerQuery>,
) -> AppResult<Json<CashLedgerResponse>> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager, UserRole::Cashier])?;
    let settings = state
        .db
        .get_store_settings(&state.config.store_timezone)
        .await?;
    let res = state
        .db
        .list_cash_ledger(&query, &settings.timezone)
        .await?;
    Ok(Json(res))
}
