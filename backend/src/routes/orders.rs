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
        AddOrderItemsRequest, CancelOrderRequest, CreateOrderRequest, ListOrdersQuery, NewAuditLog,
        OrderDetail, OrderListResponse, PayOrderRequest, RefundOrderRequest, SplitOrderRequest,
        SplitOrderResponse, UpdateOrderItemRequest, UpdateOrderRequest, UserRole,
    },
    routes::AppState,
};

pub async fn list_orders(
    _auth: AuthUser,
    State(state): State<AppState>,
    Query(query): Query<ListOrdersQuery>,
) -> AppResult<Json<OrderListResponse>> {
    let settings = state
        .db
        .get_store_settings(&state.config.store_timezone)
        .await?;
    let res = state.db.list_orders(&query, &settings.timezone).await?;
    Ok(Json(res))
}

pub async fn get_order(
    _auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<Json<OrderDetail>> {
    let detail = state.db.get_order_detail(&id).await?;
    Ok(Json(detail))
}

pub async fn create_order(
    auth: AuthUser,
    State(state): State<AppState>,
    Json(payload): Json<CreateOrderRequest>,
) -> AppResult<(StatusCode, Json<OrderDetail>)> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager, UserRole::Cashier])?;
    let detail = state
        .db
        .create_order(payload, auth.id(), &state.config.store_timezone)
        .await?;
    let action = if detail.order.status == "paid" {
        "order.create_and_pay"
    } else {
        "order.create"
    };
    state
        .db
        .record_audit_log(NewAuditLog {
            user_id: Some(auth.id().to_string()),
            action: action.to_string(),
            entity_type: "order".to_string(),
            entity_id: Some(detail.order.id.clone()),
            details: json!({
                "invoice_number": detail.order.invoice_number,
                "channel": detail.order.channel,
                "status": detail.order.status,
                "total_amount": detail.order.total_amount,
                "customer_id": detail.order.customer_id,
                "promotion_code": detail.order.promotion_code_snapshot,
                "promotion_discount_amount": detail.order.promotion_discount_amount,
                "points_redeemed": detail.order.points_redeemed,
                "points_earned": detail.order.points_earned,
            }),
        })
        .await?;
    state.realtime.publish(
        "order.created",
        json!({
            "order_id": detail.order.id,
            "invoice_number": detail.order.invoice_number,
            "channel": detail.order.channel,
            "table_name": detail.order.table_name,
            "status": detail.order.status,
            "item_count": detail.items.len(),
            "total_amount": detail.order.total_amount,
        }),
    );
    if detail.order.status == "paid" {
        state.realtime.publish(
            "order.paid",
            json!({
                "order_id": detail.order.id,
                "invoice_number": detail.order.invoice_number,
                "total_amount": detail.order.total_amount,
            }),
        );
    }
    Ok((StatusCode::CREATED, Json(detail)))
}

pub async fn update_order(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(payload): Json<UpdateOrderRequest>,
) -> AppResult<Json<OrderDetail>> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager, UserRole::Cashier])?;
    let detail = state
        .db
        .update_order(&id, payload, &state.config.store_timezone)
        .await?;
    state.realtime.publish(
        "order.items_updated",
        json!({
            "order_id": detail.order.id,
            "invoice_number": detail.order.invoice_number,
            "table_name": detail.order.table_name,
            "item_count": detail.items.len(),
        }),
    );
    Ok(Json(detail))
}

pub async fn add_order_items(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(payload): Json<AddOrderItemsRequest>,
) -> AppResult<Json<OrderDetail>> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager, UserRole::Cashier])?;
    let detail = state.db.add_order_items(&id, payload).await?;
    state.realtime.publish(
        "order.items_updated",
        json!({
            "order_id": detail.order.id,
            "invoice_number": detail.order.invoice_number,
            "item_count": detail.items.len(),
        }),
    );
    Ok(Json(detail))
}

pub async fn update_order_item(
    auth: AuthUser,
    State(state): State<AppState>,
    Path((id, item_id)): Path<(String, String)>,
    Json(payload): Json<UpdateOrderItemRequest>,
) -> AppResult<Json<OrderDetail>> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager, UserRole::Cashier])?;
    let detail = state.db.update_order_item(&id, &item_id, payload).await?;
    state.realtime.publish(
        "order.items_updated",
        json!({
            "order_id": detail.order.id,
            "invoice_number": detail.order.invoice_number,
            "item_id": item_id,
        }),
    );
    Ok(Json(detail))
}

pub async fn delete_order_item(
    auth: AuthUser,
    State(state): State<AppState>,
    Path((id, item_id)): Path<(String, String)>,
) -> AppResult<Json<OrderDetail>> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager, UserRole::Cashier])?;
    let detail = state.db.delete_order_item(&id, &item_id).await?;
    state.realtime.publish(
        "order.items_updated",
        json!({
            "order_id": detail.order.id,
            "invoice_number": detail.order.invoice_number,
            "item_id": item_id,
        }),
    );
    Ok(Json(detail))
}

pub async fn split_order(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(payload): Json<SplitOrderRequest>,
) -> AppResult<(StatusCode, Json<SplitOrderResponse>)> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager, UserRole::Cashier])?;
    let res = state
        .db
        .split_order(&id, payload, auth.id(), &state.config.store_timezone)
        .await?;
    state
        .db
        .record_audit_log(NewAuditLog {
            user_id: Some(auth.id().to_string()),
            action: "order.split".to_string(),
            entity_type: "order".to_string(),
            entity_id: Some(res.new_order.order.id.clone()),
            details: json!({
                "source_order_id": res.source_order.order.id,
                "source_invoice": res.source_order.order.invoice_number,
                "new_invoice": res.new_order.order.invoice_number,
                "new_total_amount": res.new_order.order.total_amount,
            }),
        })
        .await?;
    state.realtime.publish(
        "order.items_updated",
        json!({
            "order_id": res.source_order.order.id,
            "invoice_number": res.source_order.order.invoice_number,
            "new_order_id": res.new_order.order.id,
            "new_invoice_number": res.new_order.order.invoice_number,
        }),
    );
    state.realtime.publish(
        "order.created",
        json!({
            "order_id": res.new_order.order.id,
            "invoice_number": res.new_order.order.invoice_number,
            "channel": res.new_order.order.channel,
            "table_name": res.new_order.order.table_name,
            "status": res.new_order.order.status,
            "item_count": res.new_order.items.len(),
            "total_amount": res.new_order.order.total_amount,
        }),
    );
    Ok((StatusCode::CREATED, Json(res)))
}

pub async fn pay_order(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(payload): Json<PayOrderRequest>,
) -> AppResult<Json<OrderDetail>> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager, UserRole::Cashier])?;
    let detail = state
        .db
        .pay_order(&id, payload, auth.id(), &state.config.store_timezone)
        .await?;
    state
        .db
        .record_audit_log(NewAuditLog {
            user_id: Some(auth.id().to_string()),
            action: "order.pay".to_string(),
            entity_type: "order".to_string(),
            entity_id: Some(detail.order.id.clone()),
            details: json!({
                "invoice_number": detail.order.invoice_number,
                "total_amount": detail.order.total_amount,
                "payment_count": detail.payments.len(),
                "cash_ledger_count": detail.cash_ledger_entries.len(),
                "customer_id": detail.order.customer_id,
                "promotion_code": detail.order.promotion_code_snapshot,
                "promotion_discount_amount": detail.order.promotion_discount_amount,
                "points_redeemed": detail.order.points_redeemed,
                "points_earned": detail.order.points_earned,
            }),
        })
        .await?;
    state.realtime.publish(
        "order.paid",
        json!({
            "order_id": detail.order.id,
            "invoice_number": detail.order.invoice_number,
            "total_amount": detail.order.total_amount,
        }),
    );
    Ok(Json(detail))
}

pub async fn cancel_order(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(payload): Json<CancelOrderRequest>,
) -> AppResult<Json<OrderDetail>> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager, UserRole::Cashier])?;
    let reason = payload.reason.trim().to_string();
    let detail = state.db.cancel_order(&id, payload, auth.id()).await?;
    state
        .db
        .record_audit_log(NewAuditLog {
            user_id: Some(auth.id().to_string()),
            action: "order.cancel".to_string(),
            entity_type: "order".to_string(),
            entity_id: Some(detail.order.id.clone()),
            details: json!({
                "invoice_number": detail.order.invoice_number,
                "reason": reason,
            }),
        })
        .await?;
    state.realtime.publish(
        "order.cancelled",
        json!({
            "order_id": detail.order.id,
            "invoice_number": detail.order.invoice_number,
            "reason": reason,
        }),
    );
    Ok(Json(detail))
}

pub async fn refund_order(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(payload): Json<RefundOrderRequest>,
) -> AppResult<Json<OrderDetail>> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager])?;
    let reason = payload.reason.trim().to_string();
    let restore_inventory = payload.restore_inventory.unwrap_or(false);
    let (detail, refunded_cash) = state
        .db
        .refund_order(&id, payload, auth.id(), &state.config.store_timezone)
        .await?;
    state
        .db
        .record_audit_log(NewAuditLog {
            user_id: Some(auth.id().to_string()),
            action: "order.refund".to_string(),
            entity_type: "order".to_string(),
            entity_id: Some(detail.order.id.clone()),
            details: json!({
                "invoice_number": detail.order.invoice_number,
                "reason": reason,
                "total_amount": detail.order.total_amount,
                "refunded_cash_amount": refunded_cash,
                "restore_inventory": restore_inventory,
            }),
        })
        .await?;
    state.realtime.publish(
        "order.refunded",
        json!({
            "order_id": detail.order.id,
            "invoice_number": detail.order.invoice_number,
            "reason": reason,
            "refunded_cash_amount": refunded_cash,
        }),
    );
    Ok(Json(detail))
}
