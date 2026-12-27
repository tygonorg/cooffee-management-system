use std::convert::Infallible;

use axum::{
    Json,
    body::Body,
    extract::{Path, State},
    http::{HeaderValue, StatusCode, header},
    response::Response,
};
use serde_json::json;
use tokio::io::AsyncReadExt;
use tokio_stream::wrappers::ReceiverStream;

use crate::{
    auth::AuthUser,
    config::APP_NAME,
    db::backups::resolve_existing_backup_path,
    error::{AppError, AppResult},
    models::{
        BackupRecordView, BackupVerifyResponse, CreateBackupRequest, NewAuditLog,
        SystemInfoResponse, UserRole,
    },
    routes::AppState,
};

pub async fn get_system_info(
    auth: AuthUser,
    State(state): State<AppState>,
) -> AppResult<Json<SystemInfoResponse>> {
    auth.require_roles(&[UserRole::Admin])?;
    let total_backups = state.db.count_backups().await?;
    Ok(Json(SystemInfoResponse {
        app_name: APP_NAME,
        version: env!("CARGO_PKG_VERSION"),
        db_driver: state.db.driver_name(),
        timezone: state.config.store_timezone.clone(),
        auth_rate_limit_per_min: state.config.auth_rate_limit_per_min,
        backup_dir: state.config.backup_dir.clone(),
        total_backups,
        security_headers_enabled: true,
    }))
}

pub async fn list_backups(
    auth: AuthUser,
    State(state): State<AppState>,
) -> AppResult<Json<Vec<BackupRecordView>>> {
    auth.require_roles(&[UserRole::Admin])?;
    let items = state.db.list_backups(&state.config.backup_dir).await?;
    Ok(Json(items))
}

pub async fn create_backup(
    auth: AuthUser,
    State(state): State<AppState>,
    payload: Option<Json<CreateBackupRequest>>,
) -> AppResult<(StatusCode, Json<BackupRecordView>)> {
    auth.require_roles(&[UserRole::Admin])?;
    let note = payload.map(|Json(p)| p.note).unwrap_or_default();
    let settings = state
        .db
        .get_store_settings(&state.config.store_timezone)
        .await?;
    let record = state
        .db
        .create_backup(
            &state.config.database_url,
            &state.config.backup_dir,
            &note,
            auth.id(),
            &settings.timezone,
        )
        .await?;

    state
        .db
        .record_audit_log(NewAuditLog {
            user_id: Some(auth.id().to_string()),
            action: "system.backup.create".to_string(),
            entity_type: "backup_record".to_string(),
            entity_id: Some(record.id.clone()),
            details: json!({
                "filename": record.filename,
                "driver": record.driver,
                "size_bytes": record.size_bytes,
                "note": record.note,
            }),
        })
        .await?;

    Ok((StatusCode::CREATED, Json(record)))
}

pub async fn verify_backup(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<Json<BackupVerifyResponse>> {
    auth.require_roles(&[UserRole::Admin])?;
    let res = state
        .db
        .verify_backup(&state.config.backup_dir, &id)
        .await?;
    Ok(Json(res))
}

pub async fn download_backup(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<Response> {
    auth.require_roles(&[UserRole::Admin])?;
    let record = state.db.get_backup_record(&id).await?;
    let safe_path = resolve_existing_backup_path(&state.config.backup_dir, &record.filename)?;
    let file = tokio::fs::File::open(&safe_path)
        .await
        .map_err(|_| AppError::NotFound)?;
    let metadata = file
        .metadata()
        .await
        .map_err(|e| AppError::Internal(format!("Không thể đọc thông tin file sao lưu: {}", e)))?;

    let (tx, rx) = tokio::sync::mpsc::channel::<Result<Vec<u8>, Infallible>>(8);
    tokio::spawn(async move {
        let mut reader = file;
        let mut buf = vec![0u8; 65536];
        loop {
            match reader.read(&mut buf).await {
                Ok(0) => break,
                Ok(n) => {
                    if tx.send(Ok(buf[..n].to_vec())).await.is_err() {
                        break;
                    }
                }
                Err(_) => break,
            }
        }
    });

    let stream = ReceiverStream::new(rx);
    let body = Body::from_stream(stream);
    let content_type = if record.filename.ends_with(".json") {
        "application/json; charset=utf-8"
    } else if record.filename.ends_with(".sql") {
        "application/sql; charset=utf-8"
    } else {
        "application/octet-stream"
    };

    let sanitized_name: String = record
        .filename
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        .collect();
    let disposition = format!("attachment; filename=\"{}\"", sanitized_name);

    let mut resp = Response::new(body);
    *resp.status_mut() = StatusCode::OK;
    resp.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static(content_type),
    );
    if let Ok(val) = HeaderValue::from_str(&disposition) {
        resp.headers_mut()
            .insert(header::CONTENT_DISPOSITION, val);
    }
    if let Ok(len_val) = HeaderValue::from_str(&metadata.len().to_string()) {
        resp.headers_mut().insert(header::CONTENT_LENGTH, len_val);
    }
    resp.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("no-store"),
    );
    Ok(resp)
}

pub async fn delete_backup(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<StatusCode> {
    auth.require_roles(&[UserRole::Admin])?;
    let deleted = state
        .db
        .delete_backup(&state.config.backup_dir, &id)
        .await?;

    state
        .db
        .record_audit_log(NewAuditLog {
            user_id: Some(auth.id().to_string()),
            action: "system.backup.delete".to_string(),
            entity_type: "backup_record".to_string(),
            entity_id: Some(deleted.id),
            details: json!({
                "filename": deleted.filename,
                "driver": deleted.driver,
                "size_bytes": deleted.size_bytes,
            }),
        })
        .await?;

    Ok(StatusCode::NO_CONTENT)
}
