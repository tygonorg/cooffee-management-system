use argon2::{
    Argon2,
    password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString, rand_core::OsRng},
};

use crate::error::{AppError, AppResult};

pub fn hash_secret(plain: &str) -> AppResult<String> {
    let salt = SaltString::generate(&mut OsRng);
    let hash = Argon2::default()
        .hash_password(plain.as_bytes(), &salt)
        .map_err(|e| AppError::Internal(format!("Không thể mã hóa dữ liệu bảo mật: {}", e)))?;
    Ok(hash.to_string())
}

pub fn verify_secret(plain: &str, hashed: &str) -> bool {
    let Ok(parsed_hash) = PasswordHash::new(hashed) else {
        return false;
    };
    Argon2::default()
        .verify_password(plain.as_bytes(), &parsed_hash)
        .is_ok()
}

pub fn validate_password(password: &str) -> AppResult<()> {
    let trimmed = password.trim();
    if trimmed.len() < 6 {
        return Err(AppError::BadRequest(
            "Mật khẩu phải có ít nhất 6 ký tự.".to_string(),
        ));
    }
    if trimmed.len() > 128 {
        return Err(AppError::BadRequest(
            "Mật khẩu không được vượt quá 128 ký tự.".to_string(),
        ));
    }
    Ok(())
}

pub fn validate_pin(pin: &str) -> AppResult<()> {
    let len = pin.len();
    if !(4..=6).contains(&len) || !pin.chars().all(|c| c.is_ascii_digit()) {
        return Err(AppError::BadRequest(
            "Mã PIN phải gồm từ 4 đến 6 chữ số (0–9).".to_string(),
        ));
    }
    Ok(())
}
