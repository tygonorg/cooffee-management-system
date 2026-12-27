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
        ApproveQrOrderResponse, CafeTableWithOrder, ListQrOrdersQuery, NewAuditLog,
        PublicQrMenuResponse, PublicQrOrderStatusResponse, QrOrderRequestView,
        RejectQrOrderRequest, SubmitPublicQrOrderRequest, UserRole,
    },
    routes::AppState,
};

// ------------------------------------------------------------------
// Table QR Token Rotation (admin / manager)
// ------------------------------------------------------------------
pub async fn rotate_table_qr_token(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<Json<CafeTableWithOrder>> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager])?;
    let table = state.db.rotate_table_qr_token(&id).await?;
    state
        .db
        .record_audit_log(NewAuditLog {
            user_id: Some(auth.id().to_string()),
            action: "table.qr_token.rotate".to_string(),
            entity_type: "cafe_table".to_string(),
            entity_id: Some(table.id.clone()),
            details: json!({
                "table_name": table.name,
                "zone_name": table.zone_name,
                "rotated": true,
            }),
        })
        .await?;
    Ok(Json(table))
}

// ------------------------------------------------------------------
// Public Guest QR Order API (no JWT; validated strictly by qr_token)
// ------------------------------------------------------------------
pub async fn public_get_menu(
    State(state): State<AppState>,
    Path(qr_token): Path<String>,
) -> AppResult<Json<PublicQrMenuResponse>> {
    let menu = state
        .db
        .get_public_qr_menu(&qr_token, &state.config.store_timezone)
        .await?;
    Ok(Json(menu))
}

pub async fn public_submit_order(
    State(state): State<AppState>,
    Path(qr_token): Path<String>,
    Json(payload): Json<SubmitPublicQrOrderRequest>,
) -> AppResult<(StatusCode, Json<QrOrderRequestView>)> {
    let req_view = state
        .db
        .submit_public_qr_order(&qr_token, payload, &state.config.store_timezone)
        .await?;

    state.realtime.publish(
        "qr_order.created",
        json!({
            "request_id": req_view.id,
            "request_code": req_view.request_code,
            "table_id": req_view.table_id,
            "table_name": req_view.table_name,
            "zone_name": req_view.zone_name,
            "customer_name": req_view.customer_name,
            "item_count": req_view.items.iter().map(|i| i.quantity).sum::<i32>(),
            "estimated_total": req_view.estimated_total,
            "created_at": req_view.created_at,
        }),
    );

    Ok((StatusCode::CREATED, Json(req_view)))
}

pub async fn public_get_request_status(
    State(state): State<AppState>,
    Path((qr_token, request_id)): Path<(String, String)>,
) -> AppResult<Json<PublicQrOrderStatusResponse>> {
    let status = state
        .db
        .get_public_qr_request_status(&qr_token, &request_id)
        .await?;
    Ok(Json(status))
}

// ------------------------------------------------------------------
// Staff QR Order Approval Queue (admin / manager / cashier)
// ------------------------------------------------------------------
pub async fn list_qr_orders(
    auth: AuthUser,
    State(state): State<AppState>,
    Query(query): Query<ListQrOrdersQuery>,
) -> AppResult<Json<Vec<QrOrderRequestView>>> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager, UserRole::Cashier])?;
    let items = state.db.list_qr_orders(query.status.as_deref()).await?;
    Ok(Json(items))
}

pub async fn approve_qr_order(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<Json<ApproveQrOrderResponse>> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager, UserRole::Cashier])?;
    let res = state
        .db
        .approve_qr_order(&id, auth.id(), &state.config.store_timezone)
        .await?;

    state
        .db
        .record_audit_log(NewAuditLog {
            user_id: Some(auth.id().to_string()),
            action: "qr_order.approve".to_string(),
            entity_type: "qr_order_request".to_string(),
            entity_id: Some(res.request.id.clone()),
            details: json!({
                "request_code": res.request.request_code,
                "table_id": res.request.table_id,
                "table_name": res.request.table_name,
                "approved_order_id": res.order.order.id,
                "invoice_number": res.order.order.invoice_number,
                "created_new_order": res.created_new_order,
                "estimated_total": res.request.estimated_total,
            }),
        })
        .await?;

    state.realtime.publish(
        "qr_order.reviewed",
        json!({
            "request_id": res.request.id,
            "request_code": res.request.request_code,
            "status": "approved",
            "table_id": res.request.table_id,
            "table_name": res.request.table_name,
            "approved_order_id": res.order.order.id,
            "invoice_number": res.order.order.invoice_number,
            "created_new_order": res.created_new_order,
            "reviewed_by": auth.id(),
        }),
    );

    if res.created_new_order {
        state.realtime.publish(
            "order.created",
            json!({
                "order_id": res.order.order.id,
                "invoice_number": res.order.order.invoice_number,
                "channel": res.order.order.channel,
                "table_name": res.order.order.table_name,
                "status": res.order.order.status,
                "item_count": res.order.items.len(),
                "total_amount": res.order.order.total_amount,
            }),
        );
    } else {
        state.realtime.publish(
            "order.items_updated",
            json!({
                "order_id": res.order.order.id,
                "invoice_number": res.order.order.invoice_number,
                "table_name": res.order.order.table_name,
                "item_count": res.order.items.len(),
            }),
        );
    }

    Ok(Json(res))
}

pub async fn reject_qr_order(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(payload): Json<RejectQrOrderRequest>,
) -> AppResult<Json<QrOrderRequestView>> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager, UserRole::Cashier])?;
    let view = state
        .db
        .reject_qr_order(&id, &payload.reason, auth.id())
        .await?;

    state
        .db
        .record_audit_log(NewAuditLog {
            user_id: Some(auth.id().to_string()),
            action: "qr_order.reject".to_string(),
            entity_type: "qr_order_request".to_string(),
            entity_id: Some(view.id.clone()),
            details: json!({
                "request_code": view.request_code,
                "table_id": view.table_id,
                "table_name": view.table_name,
                "reject_reason": view.reject_reason,
            }),
        })
        .await?;

    state.realtime.publish(
        "qr_order.reviewed",
        json!({
            "request_id": view.id,
            "request_code": view.request_code,
            "status": "rejected",
            "table_id": view.table_id,
            "table_name": view.table_name,
            "reject_reason": view.reject_reason,
            "reviewed_by": auth.id(),
        }),
    );

    Ok(Json(view))
}
