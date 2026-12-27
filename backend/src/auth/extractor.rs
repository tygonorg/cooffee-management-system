use axum::{
    extract::FromRequestParts,
    http::{header, request::Parts},
};

use crate::{
    auth::decode_token,
    error::{AppError, AppResult},
    models::{UserPublic, UserRole},
    routes::AppState,
};

#[derive(Debug, Clone)]
pub struct AuthUser {
    pub user: UserPublic,
}

impl AuthUser {
    pub fn require_roles(&self, allowed: &[UserRole]) -> AppResult<()> {
        if allowed.contains(&self.user.role) {
            Ok(())
        } else {
            Err(AppError::Forbidden(
                "Bạn không có quyền thực hiện thao tác này.".to_string(),
            ))
        }
    }

    pub fn id(&self) -> &str {
        &self.user.id
    }

    pub fn role(&self) -> UserRole {
        self.user.role
    }
}

pub async fn authenticate_token(token: &str, state: &AppState) -> AppResult<UserPublic> {
    let trimmed = token.trim();
    if trimmed.is_empty() {
        return Err(AppError::Unauthorized(
            "Thiếu hoặc sai định dạng Bearer token.".to_string(),
        ));
    }

    let claims = decode_token(trimmed, &state.config.jwt_secret)?;

    // Always re-fetch live user state so locking/role changes apply immediately
    let record = state
        .db
        .find_user_record_by_id(&claims.sub)
        .await?
        .ok_or_else(|| {
            AppError::Unauthorized("Tài khoản không còn tồn tại trong hệ thống.".to_string())
        })?;

    if !record.is_active {
        return Err(AppError::Unauthorized(
            "Tài khoản của bạn đã bị khóa. Vui lòng liên hệ quản lý.".to_string(),
        ));
    }

    UserPublic::try_from(record)
}

impl FromRequestParts<AppState> for AuthUser {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let auth_header = parts
            .headers
            .get(header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .ok_or_else(|| {
                AppError::Unauthorized("Vui lòng đăng nhập để tiếp tục.".to_string())
            })?;

        let token = auth_header
            .strip_prefix("Bearer ")
            .or_else(|| auth_header.strip_prefix("bearer "))
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                AppError::Unauthorized("Thiếu hoặc sai định dạng Bearer token.".to_string())
            })?;

        let user = authenticate_token(token, state).await?;
        Ok(Self { user })
    }
}
