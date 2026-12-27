use axum::{
    Json,
    extract::{Query, State},
};

use crate::{
    auth::AuthUser,
    error::AppResult,
    models::{AuditLogListResponse, AuditLogQuery, UserRole},
    routes::AppState,
};

pub async fn list_audit_logs(
    auth: AuthUser,
    State(state): State<AppState>,
    Query(query): Query<AuditLogQuery>,
) -> AppResult<Json<AuditLogListResponse>> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager])?;
    let logs = state.db.list_audit_logs(&query).await?;
    Ok(Json(logs))
}
