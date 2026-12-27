use axum::{
    Json,
    extract::{Path, Query, State},
    http::StatusCode,
};
use serde_json::json;

use crate::{
    auth::AuthUser,
    error::AppResult,
    models::{
        AdjustPointsRequest, AdjustPointsResponse, CreateCustomerRequest, Customer, CustomerDetail,
        CustomerListResponse, CustomerLookupResponse, ListCustomersQuery, LookupCustomerQuery,
        NewAuditLog, UpdateCustomerRequest, UserRole,
    },
    routes::AppState,
};

pub async fn list_customers(
    auth: AuthUser,
    State(state): State<AppState>,
    Query(query): Query<ListCustomersQuery>,
) -> AppResult<Json<CustomerListResponse>> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager, UserRole::Cashier])?;
    let res = state.db.list_customers(&query).await?;
    Ok(Json(res))
}

pub async fn lookup_customer(
    auth: AuthUser,
    State(state): State<AppState>,
    Query(query): Query<LookupCustomerQuery>,
) -> AppResult<Json<CustomerLookupResponse>> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager, UserRole::Cashier])?;
    let res = state.db.lookup_customer_by_phone(&query.phone).await?;
    Ok(Json(res))
}

pub async fn create_customer(
    auth: AuthUser,
    State(state): State<AppState>,
    Json(payload): Json<CreateCustomerRequest>,
) -> AppResult<(StatusCode, Json<Customer>)> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager, UserRole::Cashier])?;
    let customer = state.db.create_customer(payload).await?;
    state
        .db
        .record_audit_log(NewAuditLog {
            user_id: Some(auth.id().to_string()),
            action: "customer.create".to_string(),
            entity_type: "customer".to_string(),
            entity_id: Some(customer.id.clone()),
            details: json!({
                "phone": customer.phone,
                "full_name": customer.full_name,
            }),
        })
        .await?;
    Ok((StatusCode::CREATED, Json(customer)))
}

pub async fn get_customer(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<Json<CustomerDetail>> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager, UserRole::Cashier])?;
    let detail = state.db.get_customer_detail(&id).await?;
    Ok(Json(detail))
}

pub async fn update_customer(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(payload): Json<UpdateCustomerRequest>,
) -> AppResult<Json<Customer>> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager, UserRole::Cashier])?;
    let can_change_active = auth.role().is_management();
    let updated = state
        .db
        .update_customer(&id, payload, can_change_active)
        .await?;
    state
        .db
        .record_audit_log(NewAuditLog {
            user_id: Some(auth.id().to_string()),
            action: "customer.update".to_string(),
            entity_type: "customer".to_string(),
            entity_id: Some(updated.id.clone()),
            details: json!({
                "phone": updated.phone,
                "full_name": updated.full_name,
                "is_active": updated.is_active,
            }),
        })
        .await?;
    Ok(Json(updated))
}

pub async fn adjust_points(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(payload): Json<AdjustPointsRequest>,
) -> AppResult<Json<AdjustPointsResponse>> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager])?;
    let res = state
        .db
        .adjust_customer_points(&id, payload, auth.id())
        .await?;
    state
        .db
        .record_audit_log(NewAuditLog {
            user_id: Some(auth.id().to_string()),
            action: "customer.adjust_points".to_string(),
            entity_type: "customer".to_string(),
            entity_id: Some(res.customer.id.clone()),
            details: json!({
                "phone": res.customer.phone,
                "full_name": res.customer.full_name,
                "points_delta": res.transaction.points_delta,
                "balance_after": res.transaction.balance_after,
                "note": res.transaction.note,
            }),
        })
        .await?;
    Ok(Json(res))
}
