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
        CloseShiftRequest, CreateCashMovementRequest, CreateCashMovementResponse,
        CurrentShiftResponse, ListShiftsQuery, NewAuditLog, OpenShiftRequest, ShiftDetail,
        ShiftListResponse, UserRole,
    },
    routes::AppState,
};

pub async fn get_current_shift(
    auth: AuthUser,
    State(state): State<AppState>,
) -> AppResult<Json<CurrentShiftResponse>> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager, UserRole::Cashier])?;
    let res = state.db.get_current_shift().await?;
    Ok(Json(res))
}

pub async fn open_shift(
    auth: AuthUser,
    State(state): State<AppState>,
    Json(payload): Json<OpenShiftRequest>,
) -> AppResult<(StatusCode, Json<ShiftDetail>)> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager, UserRole::Cashier])?;
    let shift = state
        .db
        .open_shift(payload, auth.id(), &state.config.store_timezone)
        .await?;

    state
        .db
        .record_audit_log(NewAuditLog {
            user_id: Some(auth.id().to_string()),
            action: "shift.open".to_string(),
            entity_type: "shift".to_string(),
            entity_id: Some(shift.shift.id.clone()),
            details: json!({
                "shift_code": shift.shift.shift_code,
                "opening_float": shift.shift.opening_float,
                "previous_shift_id": shift.shift.previous_shift_id,
            }),
        })
        .await?;

    state.realtime.publish(
        "shift.opened",
        json!({
            "shift_id": shift.shift.id,
            "shift_code": shift.shift.shift_code,
            "opening_float": shift.shift.opening_float,
            "opened_by": auth.id(),
            "opened_by_name": auth.user.full_name,
        }),
    );

    Ok((StatusCode::CREATED, Json(shift)))
}

pub async fn create_movement(
    auth: AuthUser,
    State(state): State<AppState>,
    Json(payload): Json<CreateCashMovementRequest>,
) -> AppResult<(StatusCode, Json<CreateCashMovementResponse>)> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager, UserRole::Cashier])?;
    let res = state.db.create_cash_movement(payload, auth.id()).await?;

    state
        .db
        .record_audit_log(NewAuditLog {
            user_id: Some(auth.id().to_string()),
            action: "shift.cash_movement".to_string(),
            entity_type: "cash_movement".to_string(),
            entity_id: Some(res.movement.id.clone()),
            details: json!({
                "shift_id": res.movement.shift_id,
                "shift_code": res.shift.shift.shift_code,
                "movement_type": res.movement.movement_type,
                "amount": res.movement.amount,
                "reason": res.movement.reason,
                "approved_by": res.movement.approved_by,
            }),
        })
        .await?;

    state.realtime.publish(
        "shift.movement_created",
        json!({
            "shift_id": res.shift.shift.id,
            "shift_code": res.shift.shift.shift_code,
            "movement_id": res.movement.id,
            "movement_type": res.movement.movement_type,
            "amount": res.movement.amount,
            "expected_cash": res.shift.shift.expected_cash,
        }),
    );

    Ok((StatusCode::CREATED, Json(res)))
}

pub async fn close_shift(
    auth: AuthUser,
    State(state): State<AppState>,
    Json(payload): Json<CloseShiftRequest>,
) -> AppResult<Json<ShiftDetail>> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager, UserRole::Cashier])?;
    // Never log or persist plaintext handover_to_pin.
    let shift = state.db.close_current_shift(payload, auth.id()).await?;

    state
        .db
        .record_audit_log(NewAuditLog {
            user_id: Some(auth.id().to_string()),
            action: "shift.close".to_string(),
            entity_type: "shift".to_string(),
            entity_id: Some(shift.shift.id.clone()),
            details: json!({
                "shift_code": shift.shift.shift_code,
                "expected_cash": shift.shift.expected_cash,
                "actual_cash": shift.shift.actual_cash,
                "cash_variance": shift.shift.cash_variance,
                "variance_reason": shift.shift.variance_reason,
                "cash_dropped_to_safe": shift.shift.cash_dropped_to_safe,
                "next_shift_float": shift.shift.next_shift_float,
                "handover_to_user_id": shift.shift.handover_to_user_id,
                "handover_verified": shift.shift.handover_verified_at.is_some(),
            }),
        })
        .await?;

    state.realtime.publish(
        "shift.closed",
        json!({
            "shift_id": shift.shift.id,
            "shift_code": shift.shift.shift_code,
            "expected_cash": shift.shift.expected_cash,
            "actual_cash": shift.shift.actual_cash,
            "cash_variance": shift.shift.cash_variance,
            "next_shift_float": shift.shift.next_shift_float,
            "closed_by": auth.id(),
            "handover_to_user_id": shift.shift.handover_to_user_id,
        }),
    );

    Ok(Json(shift))
}

pub async fn list_shifts(
    auth: AuthUser,
    State(state): State<AppState>,
    Query(query): Query<ListShiftsQuery>,
) -> AppResult<Json<ShiftListResponse>> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager, UserRole::Cashier])?;
    let res = state
        .db
        .list_shifts(&query, &state.config.store_timezone)
        .await?;
    Ok(Json(res))
}

pub async fn get_shift(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<Json<ShiftDetail>> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager, UserRole::Cashier])?;
    let detail = state.db.get_shift_detail(&id).await?;
    Ok(Json(detail))
}
