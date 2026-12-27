use chrono::{Duration, Utc};
use jsonwebtoken::{DecodingKey, EncodingKey, Header, Validation, decode, encode};
use serde::{Deserialize, Serialize};

use crate::{
    error::{AppError, AppResult},
    models::{UserPublic, UserRole},
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Claims {
    pub sub: String,
    pub username: String,
    pub full_name: String,
    pub role: UserRole,
    pub iat: usize,
    pub exp: usize,
}

pub fn encode_token(user: &UserPublic, secret: &str, expires_hours: i64) -> AppResult<String> {
    let now = Utc::now();
    let exp = now + Duration::hours(expires_hours);

    let claims = Claims {
        sub: user.id.clone(),
        username: user.username.clone(),
        full_name: user.full_name.clone(),
        role: user.role,
        iat: now.timestamp() as usize,
        exp: exp.timestamp() as usize,
    };

    encode(
        &Header::default(),
        &claims,
        &EncodingKey::from_secret(secret.as_bytes()),
    )
    .map_err(|e| AppError::Internal(format!("Không thể tạo JWT token: {}", e)))
}

pub fn decode_token(token: &str, secret: &str) -> AppResult<Claims> {
    let validation = Validation::default();
    let data = decode::<Claims>(
        token,
        &DecodingKey::from_secret(secret.as_bytes()),
        &validation,
    )
    .map_err(|_| {
        AppError::Unauthorized("Phiên đăng nhập không hợp lệ hoặc đã hết hạn.".to_string())
    })?;

    Ok(data.claims)
}
