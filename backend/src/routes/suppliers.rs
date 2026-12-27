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
        CancelPurchaseOrderRequest, CreatePurchaseOrderRequest, CreateSupplierPaymentRequest,
        CreateSupplierRequest, ListPurchaseOrdersQuery, ListSuppliersQuery, NewAuditLog,
        PayablesSummaryResponse, PurchaseOrderDetail, PurchaseOrderListResponse,
        ReceivePurchaseOrderRequest, Supplier, SupplierDetail, UpdateSupplierIngredientsRequest,
        UpdateSupplierRequest, UserRole,
    },
    routes::AppState,
};

pub async fn list_suppliers(
    auth: AuthUser,
    State(state): State<AppState>,
    Query(query): Query<ListSuppliersQuery>,
) -> AppResult<Json<Vec<Supplier>>> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager])?;
    let rows = state.db.list_suppliers(&query).await?;
    Ok(Json(rows))
}

pub async fn create_supplier(
    auth: AuthUser,
    State(state): State<AppState>,
    Json(payload): Json<CreateSupplierRequest>,
) -> AppResult<(StatusCode, Json<Supplier>)> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager])?;
    let supplier = state.db.create_supplier(payload).await?;
    state
        .db
        .record_audit_log(NewAuditLog {
            user_id: Some(auth.id().to_string()),
            action: "supplier.create".to_string(),
            entity_type: "supplier".to_string(),
            entity_id: Some(supplier.id.clone()),
            details: json!({
                "code": supplier.code,
                "name": supplier.name,
                "payment_term_days": supplier.payment_term_days,
            }),
        })
        .await?;
    Ok((StatusCode::CREATED, Json(supplier)))
}

pub async fn get_supplier(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<Json<SupplierDetail>> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager])?;
    let detail = state
        .db
        .get_supplier_detail(&id, &state.config.store_timezone)
        .await?;
    Ok(Json(detail))
}

pub async fn update_supplier(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(payload): Json<UpdateSupplierRequest>,
) -> AppResult<Json<Supplier>> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager])?;
    let updated = state.db.update_supplier(&id, payload).await?;
    state
        .db
        .record_audit_log(NewAuditLog {
            user_id: Some(auth.id().to_string()),
            action: "supplier.update".to_string(),
            entity_type: "supplier".to_string(),
            entity_id: Some(updated.id.clone()),
            details: json!({
                "code": updated.code,
                "name": updated.name,
                "is_active": updated.is_active,
            }),
        })
        .await?;
    Ok(Json(updated))
}

pub async fn update_supplier_ingredients(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(payload): Json<UpdateSupplierIngredientsRequest>,
) -> AppResult<Json<SupplierDetail>> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager])?;
    let detail = state
        .db
        .update_supplier_ingredients(&id, payload, &state.config.store_timezone)
        .await?;
    state
        .db
        .record_audit_log(NewAuditLog {
            user_id: Some(auth.id().to_string()),
            action: "supplier.ingredients_update".to_string(),
            entity_type: "supplier".to_string(),
            entity_id: Some(id),
            details: json!({
                "ingredient_count": detail.ingredients.len(),
            }),
        })
        .await?;
    Ok(Json(detail))
}

pub async fn payables_summary(
    auth: AuthUser,
    State(state): State<AppState>,
) -> AppResult<Json<PayablesSummaryResponse>> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager])?;
    let summary = state
        .db
        .get_payables_summary(&state.config.store_timezone)
        .await?;
    Ok(Json(summary))
}

pub async fn list_purchase_orders(
    auth: AuthUser,
    State(state): State<AppState>,
    Query(query): Query<ListPurchaseOrdersQuery>,
) -> AppResult<Json<PurchaseOrderListResponse>> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager])?;
    let res = state
        .db
        .list_purchase_orders(&query, &state.config.store_timezone)
        .await?;
    Ok(Json(res))
}

pub async fn create_purchase_order(
    auth: AuthUser,
    State(state): State<AppState>,
    Json(payload): Json<CreatePurchaseOrderRequest>,
) -> AppResult<(StatusCode, Json<PurchaseOrderDetail>)> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager])?;
    let detail = state
        .db
        .create_purchase_order(payload, auth.id(), &state.config.store_timezone)
        .await?;
    state
        .db
        .record_audit_log(NewAuditLog {
            user_id: Some(auth.id().to_string()),
            action: "purchase_order.create".to_string(),
            entity_type: "purchase_order".to_string(),
            entity_id: Some(detail.po.id.clone()),
            details: json!({
                "po_number": detail.po.po_number,
                "supplier_code": detail.po.supplier_code,
                "total_amount": detail.po.total_amount,
                "item_count": detail.items.len(),
            }),
        })
        .await?;
    Ok((StatusCode::CREATED, Json(detail)))
}

pub async fn get_purchase_order(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<Json<PurchaseOrderDetail>> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager])?;
    let detail = state
        .db
        .get_purchase_order_detail(&id, &state.config.store_timezone)
        .await?;
    Ok(Json(detail))
}

pub async fn receive_purchase_order(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
    payload: Option<Json<ReceivePurchaseOrderRequest>>,
) -> AppResult<Json<PurchaseOrderDetail>> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager])?;
    let req = payload.map(|Json(p)| p).unwrap_or_default();
    let detail = state
        .db
        .receive_purchase_order(&id, req, auth.id(), &state.config.store_timezone)
        .await?;
    state
        .db
        .record_audit_log(NewAuditLog {
            user_id: Some(auth.id().to_string()),
            action: "purchase_order.receive".to_string(),
            entity_type: "purchase_order".to_string(),
            entity_id: Some(detail.po.id.clone()),
            details: json!({
                "po_number": detail.po.po_number,
                "total_amount": detail.po.total_amount,
                "paid_amount": detail.po.paid_amount,
                "payment_status": detail.po.payment_status,
                "due_date": detail.po.due_date,
            }),
        })
        .await?;
    state.realtime.publish(
        "inventory.updated",
        json!({
            "source": "purchase_order.receive",
            "po_id": detail.po.id,
            "po_number": detail.po.po_number,
        }),
    );
    Ok(Json(detail))
}

pub async fn cancel_purchase_order(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
    payload: Option<Json<CancelPurchaseOrderRequest>>,
) -> AppResult<Json<PurchaseOrderDetail>> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager])?;
    let req = payload.map(|Json(p)| p).unwrap_or_default();
    let detail = state
        .db
        .cancel_purchase_order(&id, req, &state.config.store_timezone)
        .await?;
    state
        .db
        .record_audit_log(NewAuditLog {
            user_id: Some(auth.id().to_string()),
            action: "purchase_order.cancel".to_string(),
            entity_type: "purchase_order".to_string(),
            entity_id: Some(detail.po.id.clone()),
            details: json!({
                "po_number": detail.po.po_number,
            }),
        })
        .await?;
    Ok(Json(detail))
}

pub async fn create_supplier_payment(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(payload): Json<CreateSupplierPaymentRequest>,
) -> AppResult<Json<PurchaseOrderDetail>> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager])?;
    let paid_amt = payload.amount;
    let method = payload.payment_method.clone();
    let fund = payload.fund_source.clone();
    let detail = state
        .db
        .create_supplier_payment(&id, payload, auth.id(), &state.config.store_timezone)
        .await?;
    state
        .db
        .record_audit_log(NewAuditLog {
            user_id: Some(auth.id().to_string()),
            action: "supplier_payment.create".to_string(),
            entity_type: "purchase_order".to_string(),
            entity_id: Some(detail.po.id.clone()),
            details: json!({
                "po_number": detail.po.po_number,
                "supplier_code": detail.po.supplier_code,
                "amount": paid_amt,
                "payment_method": method,
                "fund_source": fund,
                "paid_amount": detail.po.paid_amount,
                "payment_status": detail.po.payment_status,
                "remaining_amount": detail.remaining_amount,
            }),
        })
        .await?;
    Ok(Json(detail))
}
