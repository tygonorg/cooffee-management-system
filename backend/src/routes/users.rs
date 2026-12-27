use axum::{
    Json,
    extract::{Path, Query, State},
    http::StatusCode,
};
use serde_json::json;

use crate::{
    auth::AuthUser,
    error::{AppError, AppResult},
    models::{
        CreateUserRequest, ListUsersQuery, NewAuditLog, ResetPasswordRequest, ResetPinRequest,
        UpdateUserRequest, UpdateUserStatusRequest, UserPublic, UserRole,
    },
    routes::AppState,
};

const MANAGEMENT_ROLES: &[UserRole] = &[UserRole::Admin, UserRole::Manager];

pub async fn list_users(
    auth: AuthUser,
    State(state): State<AppState>,
    Query(query): Query<ListUsersQuery>,
) -> AppResult<Json<Vec<UserPublic>>> {
    auth.require_roles(MANAGEMENT_ROLES)?;
    let users = state.db.list_users(&query).await?;
    Ok(Json(users))
}

pub async fn get_user(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<Json<UserPublic>> {
    auth.require_roles(MANAGEMENT_ROLES)?;
    let user = state.db.get_user_by_id(&id).await?;
    Ok(Json(user))
}

pub async fn create_user(
    auth: AuthUser,
    State(state): State<AppState>,
    Json(payload): Json<CreateUserRequest>,
) -> AppResult<(StatusCode, Json<UserPublic>)> {
    auth.require_roles(MANAGEMENT_ROLES)?;

    // Manager cannot create Admin accounts
    if auth.role() == UserRole::Manager && payload.role == UserRole::Admin {
        return Err(AppError::Forbidden(
            "Quản lý ca không có quyền tạo tài khoản Chủ quán (Admin).".to_string(),
        ));
    }

    let has_pin = payload
        .pin
        .as_deref()
        .map(|s| !s.trim().is_empty())
        .unwrap_or(false);
    let created = state.db.create_user(payload).await?;

    state
        .db
        .record_audit_log(NewAuditLog {
            user_id: Some(auth.id().to_string()),
            action: "user.create".to_string(),
            entity_type: "user".to_string(),
            entity_id: Some(created.id.clone()),
            details: json!({
                "username": created.username,
                "full_name": created.full_name,
                "role": created.role,
                "is_active": created.is_active,
                "has_pin": has_pin,
            }),
        })
        .await?;

    Ok((StatusCode::CREATED, Json(created)))
}

pub async fn update_user(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(payload): Json<UpdateUserRequest>,
) -> AppResult<Json<UserPublic>> {
    auth.require_roles(MANAGEMENT_ROLES)?;
    let target = state.db.get_user_by_id(&id).await?;

    ensure_can_manage_target(&auth, &target, payload.role)?;

    if id == auth.id() && payload.is_active == Some(false) {
        return Err(AppError::BadRequest(
            "Bạn không thể tự khóa tài khoản đang đăng nhập của chính mình.".to_string(),
        ));
    }

    let password_changed = payload
        .password
        .as_deref()
        .map(|s| !s.trim().is_empty())
        .unwrap_or(false);
    let pin_changed = payload.clear_pin
        || payload
            .pin
            .as_deref()
            .map(|s| !s.trim().is_empty())
            .unwrap_or(false);

    let updated = state.db.update_user(&id, payload).await?;

    state
        .db
        .record_audit_log(NewAuditLog {
            user_id: Some(auth.id().to_string()),
            action: "user.update".to_string(),
            entity_type: "user".to_string(),
            entity_id: Some(updated.id.clone()),
            details: json!({
                "username": updated.username,
                "full_name": updated.full_name,
                "role_before": target.role,
                "role_after": updated.role,
                "is_active_before": target.is_active,
                "is_active_after": updated.is_active,
                "password_changed": password_changed,
                "pin_changed": pin_changed,
            }),
        })
        .await?;

    Ok(Json(updated))
}

pub async fn update_user_status(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(payload): Json<UpdateUserStatusRequest>,
) -> AppResult<Json<UserPublic>> {
    auth.require_roles(MANAGEMENT_ROLES)?;
    let target = state.db.get_user_by_id(&id).await?;

    ensure_can_manage_target(&auth, &target, None)?;

    if id == auth.id() && !payload.is_active {
        return Err(AppError::BadRequest(
            "Bạn không thể tự khóa tài khoản đang đăng nhập của chính mình.".to_string(),
        ));
    }

    let updated = state.db.set_user_active(&id, payload.is_active).await?;

    state
        .db
        .record_audit_log(NewAuditLog {
            user_id: Some(auth.id().to_string()),
            action: "user.status".to_string(),
            entity_type: "user".to_string(),
            entity_id: Some(updated.id.clone()),
            details: json!({
                "username": updated.username,
                "is_active_before": target.is_active,
                "is_active_after": updated.is_active,
            }),
        })
        .await?;

    Ok(Json(updated))
}

pub async fn reset_password(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(payload): Json<ResetPasswordRequest>,
) -> AppResult<Json<UserPublic>> {
    auth.require_roles(MANAGEMENT_ROLES)?;
    let target = state.db.get_user_by_id(&id).await?;
    ensure_can_manage_target(&auth, &target, None)?;

    let updated = state.db.set_user_password(&id, &payload.password).await?;

    state
        .db
        .record_audit_log(NewAuditLog {
            user_id: Some(auth.id().to_string()),
            action: "user.password".to_string(),
            entity_type: "user".to_string(),
            entity_id: Some(updated.id.clone()),
            details: json!({
                "username": updated.username,
                "reset_by": auth.user.username,
            }),
        })
        .await?;

    Ok(Json(updated))
}

pub async fn reset_pin(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(payload): Json<ResetPinRequest>,
) -> AppResult<Json<UserPublic>> {
    auth.require_roles(MANAGEMENT_ROLES)?;
    let target = state.db.get_user_by_id(&id).await?;
    ensure_can_manage_target(&auth, &target, None)?;

    let cleared = payload
        .pin
        .as_deref()
        .map(|s| s.trim().is_empty())
        .unwrap_or(true);
    let updated = state.db.set_user_pin(&id, payload.pin).await?;

    state
        .db
        .record_audit_log(NewAuditLog {
            user_id: Some(auth.id().to_string()),
            action: "user.pin".to_string(),
            entity_type: "user".to_string(),
            entity_id: Some(updated.id.clone()),
            details: json!({
                "username": updated.username,
                "cleared": cleared,
                "has_pin": updated.has_pin,
            }),
        })
        .await?;

    Ok(Json(updated))
}

fn ensure_can_manage_target(
    auth: &AuthUser,
    target: &UserPublic,
    requested_role: Option<UserRole>,
) -> AppResult<()> {
    if auth.role() == UserRole::Manager {
        if target.role == UserRole::Admin {
            return Err(AppError::Forbidden(
                "Quản lý ca không có quyền chỉnh sửa tài khoản Chủ quán (Admin).".to_string(),
            ));
        }
        if requested_role == Some(UserRole::Admin) {
            return Err(AppError::Forbidden(
                "Quản lý ca không có quyền nâng vai trò lên Chủ quán (Admin).".to_string(),
            ));
        }
    }
    Ok(())
}
