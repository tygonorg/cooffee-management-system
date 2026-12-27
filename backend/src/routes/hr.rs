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
        AttendanceRow, ClockInRequest, ClockOutRequest, CreateWorkScheduleRequest,
        ListAttendanceQuery, ListSchedulesQuery, NewAuditLog, PayrollSummaryQuery,
        PayrollSummaryResponse, StaffProfileView, UpsertStaffProfileRequest, UserRole,
        WorkScheduleRow,
    },
    routes::AppState,
};

pub async fn list_staff_profiles(
    auth: AuthUser,
    State(state): State<AppState>,
) -> AppResult<Json<Vec<StaffProfileView>>> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager])?;
    let items = state.db.list_staff_profiles().await?;
    Ok(Json(items))
}

pub async fn upsert_staff_profile(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(user_id): Path<String>,
    Json(payload): Json<UpsertStaffProfileRequest>,
) -> AppResult<Json<StaffProfileView>> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager])?;
    let profile = state.db.upsert_staff_profile(&user_id, payload).await?;
    state
        .db
        .record_audit_log(NewAuditLog {
            user_id: Some(auth.id().to_string()),
            action: "hr.staff_profile_update".to_string(),
            entity_type: "staff_profile".to_string(),
            entity_id: Some(profile.user_id.clone()),
            details: json!({
                "employment_type": profile.employment_type,
                "hourly_rate": profile.hourly_rate,
                "monthly_salary": profile.monthly_salary,
                "monthly_allowance": profile.monthly_allowance,
            }),
        })
        .await?;
    Ok(Json(profile))
}

pub async fn list_schedules(
    auth: AuthUser,
    State(state): State<AppState>,
    Query(query): Query<ListSchedulesQuery>,
) -> AppResult<Json<Vec<WorkScheduleRow>>> {
    let rows = state
        .db
        .list_work_schedules(&query, auth.role(), auth.id())
        .await?;
    Ok(Json(rows))
}

pub async fn create_schedule(
    auth: AuthUser,
    State(state): State<AppState>,
    Json(payload): Json<CreateWorkScheduleRequest>,
) -> AppResult<(StatusCode, Json<WorkScheduleRow>)> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager])?;
    let row = state.db.create_work_schedule(payload, auth.id()).await?;
    state
        .db
        .record_audit_log(NewAuditLog {
            user_id: Some(auth.id().to_string()),
            action: "hr.schedule_create".to_string(),
            entity_type: "work_schedule".to_string(),
            entity_id: Some(row.id.clone()),
            details: json!({
                "user_id": row.user_id,
                "work_date": row.work_date,
                "shift_name": row.shift_name,
                "start_time": row.start_time,
                "end_time": row.end_time,
            }),
        })
        .await?;
    Ok((StatusCode::CREATED, Json(row)))
}

pub async fn delete_schedule(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<StatusCode> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager])?;
    state.db.delete_work_schedule(&id).await?;
    state
        .db
        .record_audit_log(NewAuditLog {
            user_id: Some(auth.id().to_string()),
            action: "hr.schedule_delete".to_string(),
            entity_type: "work_schedule".to_string(),
            entity_id: Some(id),
            details: json!({}),
        })
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn clock_in(
    auth: AuthUser,
    State(state): State<AppState>,
    payload: Option<Json<ClockInRequest>>,
) -> AppResult<(StatusCode, Json<AttendanceRow>)> {
    let req = payload.map(|Json(p)| p).unwrap_or_default();
    // Never log or persist plaintext PIN.
    let row = state
        .db
        .clock_in(req, auth.id(), &state.config.store_timezone)
        .await?;
    state
        .db
        .record_audit_log(NewAuditLog {
            user_id: Some(row.user_id.clone()),
            action: "hr.clock_in".to_string(),
            entity_type: "attendance".to_string(),
            entity_id: Some(row.id.clone()),
            details: json!({
                "work_date": row.work_date,
                "method": row.clock_in_method,
            }),
        })
        .await?;
    Ok((StatusCode::CREATED, Json(row)))
}

pub async fn clock_out(
    auth: AuthUser,
    State(state): State<AppState>,
    payload: Option<Json<ClockOutRequest>>,
) -> AppResult<Json<AttendanceRow>> {
    let req = payload.map(|Json(p)| p).unwrap_or_default();
    // Never log or persist plaintext PIN.
    let row = state.db.clock_out(req, auth.id()).await?;
    state
        .db
        .record_audit_log(NewAuditLog {
            user_id: Some(row.user_id.clone()),
            action: "hr.clock_out".to_string(),
            entity_type: "attendance".to_string(),
            entity_id: Some(row.id.clone()),
            details: json!({
                "work_date": row.work_date,
                "worked_minutes": row.worked_minutes,
            }),
        })
        .await?;
    Ok(Json(row))
}

pub async fn list_attendance(
    auth: AuthUser,
    State(state): State<AppState>,
    Query(query): Query<ListAttendanceQuery>,
) -> AppResult<Json<Vec<AttendanceRow>>> {
    let rows = state
        .db
        .list_attendances(&query, auth.role(), auth.id(), &state.config.store_timezone)
        .await?;
    Ok(Json(rows))
}

pub async fn payroll_summary(
    auth: AuthUser,
    State(state): State<AppState>,
    Query(query): Query<PayrollSummaryQuery>,
) -> AppResult<Json<PayrollSummaryResponse>> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager])?;
    let summary = state
        .db
        .get_payroll_summary(
            query.from.as_deref(),
            query.to.as_deref(),
            &state.config.store_timezone,
        )
        .await?;
    Ok(Json(summary))
}
