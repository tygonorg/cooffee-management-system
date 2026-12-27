use axum::{Json, extract::State};
use serde_json::json;

use crate::{
    auth::{AuthUser, encode_token, verify_secret},
    error::{AppError, AppResult},
    models::{AuthResponse, LoginRequest, NewAuditLog, PinLoginRequest, UserPublic},
    routes::AppState,
};

pub async fn login(
    State(state): State<AppState>,
    Json(payload): Json<LoginRequest>,
) -> AppResult<Json<AuthResponse>> {
    let username = payload.username.trim();
    if username.is_empty() || payload.password.is_empty() {
        return Err(AppError::BadRequest(
            "Vui lòng nhập đầy đủ tên đăng nhập và mật khẩu.".to_string(),
        ));
    }

    let record = state
        .db
        .find_user_record_by_username(username)
        .await?
        .ok_or_else(|| AppError::Unauthorized("Sai tên đăng nhập hoặc mật khẩu.".to_string()))?;

    let pw = payload.password;
    let hash = record.password_hash.clone();
    let valid = tokio::task::spawn_blocking(move || verify_secret(&pw, &hash))
        .await
        .map_err(|e| AppError::Internal(format!("Lỗi xác thực mật khẩu: {}", e)))?;

    if !valid {
        return Err(AppError::Unauthorized(
            "Sai tên đăng nhập hoặc mật khẩu.".to_string(),
        ));
    }

    if !record.is_active {
        return Err(AppError::Unauthorized(
            "Tài khoản của bạn đã bị khóa. Vui lòng liên hệ quản lý.".to_string(),
        ));
    }

    let user = UserPublic::try_from(record)?;
    let token = encode_token(
        &user,
        &state.config.jwt_secret,
        state.config.jwt_expires_hours,
    )?;

    state
        .db
        .record_audit_log(NewAuditLog {
            user_id: Some(user.id.clone()),
            action: "auth.login".to_string(),
            entity_type: "user".to_string(),
            entity_id: Some(user.id.clone()),
            details: json!({
                "method": "password",
                "username": user.username,
                "role": user.role,
            }),
        })
        .await?;

    Ok(Json(AuthResponse {
        token,
        expires_in_hours: state.config.jwt_expires_hours,
        user,
    }))
}

pub async fn pin_login(
    State(state): State<AppState>,
    Json(payload): Json<PinLoginRequest>,
) -> AppResult<Json<AuthResponse>> {
    let pin = payload.pin.trim();
    let record = state
        .db
        .find_active_user_by_pin(pin)
        .await?
        .ok_or_else(|| {
            AppError::Unauthorized("Mã PIN không đúng hoặc tài khoản đã bị khóa.".to_string())
        })?;

    let user = UserPublic::try_from(record)?;
    let token = encode_token(
        &user,
        &state.config.jwt_secret,
        state.config.jwt_expires_hours,
    )?;

    state
        .db
        .record_audit_log(NewAuditLog {
            user_id: Some(user.id.clone()),
            action: "auth.pin_login".to_string(),
            entity_type: "user".to_string(),
            entity_id: Some(user.id.clone()),
            details: json!({
                "method": "pin",
                "username": user.username,
                "role": user.role,
            }),
        })
        .await?;

    Ok(Json(AuthResponse {
        token,
        expires_in_hours: state.config.jwt_expires_hours,
        user,
    }))
}

pub async fn me(auth: AuthUser) -> AppResult<Json<UserPublic>> {
    Ok(Json(auth.user))
}
