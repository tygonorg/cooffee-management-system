use axum::{
    Json,
    extract::{Path, Query, State},
    http::StatusCode,
};
use serde::Deserialize;
use serde_json::json;

use crate::{
    auth::AuthUser,
    error::AppResult,
    models::{
        CafeTableWithOrder, CreateTableRequest, CreateZoneRequest, ListTablesQuery,
        MergeTablesRequest, NewAuditLog, TableMergeResponse, TableTransferResponse,
        TransferTableRequest, UpdateTableRequest, UpdateZoneRequest, UserRole, Zone,
    },
    routes::AppState,
};

#[derive(Debug, Deserialize, Default)]
pub struct IncludeInactiveQuery {
    pub include_inactive: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateTableStatusRequest {
    pub status: String,
}

// ------------------------------------------------------------------
// Zones
// ------------------------------------------------------------------
pub async fn list_zones(
    _auth: AuthUser,
    State(state): State<AppState>,
    Query(query): Query<IncludeInactiveQuery>,
) -> AppResult<Json<Vec<Zone>>> {
    let items = state
        .db
        .list_zones(query.include_inactive.unwrap_or(false))
        .await?;
    Ok(Json(items))
}

pub async fn create_zone(
    auth: AuthUser,
    State(state): State<AppState>,
    Json(payload): Json<CreateZoneRequest>,
) -> AppResult<(StatusCode, Json<Zone>)> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager])?;
    let zone = state.db.create_zone(payload).await?;
    state
        .db
        .record_audit_log(NewAuditLog {
            user_id: Some(auth.id().to_string()),
            action: "zone.create".to_string(),
            entity_type: "zone".to_string(),
            entity_id: Some(zone.id.clone()),
            details: json!({ "name": zone.name }),
        })
        .await?;
    Ok((StatusCode::CREATED, Json(zone)))
}

pub async fn update_zone(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(payload): Json<UpdateZoneRequest>,
) -> AppResult<Json<Zone>> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager])?;
    let zone = state.db.update_zone(&id, payload).await?;
    state
        .db
        .record_audit_log(NewAuditLog {
            user_id: Some(auth.id().to_string()),
            action: "zone.update".to_string(),
            entity_type: "zone".to_string(),
            entity_id: Some(zone.id.clone()),
            details: json!({ "name": zone.name, "is_active": zone.is_active }),
        })
        .await?;
    Ok(Json(zone))
}

pub async fn delete_zone(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<StatusCode> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager])?;
    state.db.delete_zone(&id).await?;
    state
        .db
        .record_audit_log(NewAuditLog {
            user_id: Some(auth.id().to_string()),
            action: "zone.delete".to_string(),
            entity_type: "zone".to_string(),
            entity_id: Some(id),
            details: json!({}),
        })
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

// ------------------------------------------------------------------
// Tables
// ------------------------------------------------------------------
pub async fn list_tables(
    _auth: AuthUser,
    State(state): State<AppState>,
    Query(query): Query<ListTablesQuery>,
) -> AppResult<Json<Vec<CafeTableWithOrder>>> {
    let items = state.db.list_tables(&query).await?;
    Ok(Json(items))
}

pub async fn get_table(
    _auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<Json<CafeTableWithOrder>> {
    let item = state.db.get_table_with_order(&id).await?;
    Ok(Json(item))
}

pub async fn create_table(
    auth: AuthUser,
    State(state): State<AppState>,
    Json(payload): Json<CreateTableRequest>,
) -> AppResult<(StatusCode, Json<CafeTableWithOrder>)> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager])?;
    let table = state.db.create_table(payload).await?;
    state
        .db
        .record_audit_log(NewAuditLog {
            user_id: Some(auth.id().to_string()),
            action: "table.create".to_string(),
            entity_type: "cafe_table".to_string(),
            entity_id: Some(table.id.clone()),
            details: json!({ "name": table.name, "zone_id": table.zone_id, "capacity": table.capacity }),
        })
        .await?;
    Ok((StatusCode::CREATED, Json(table)))
}

pub async fn update_table(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(payload): Json<UpdateTableRequest>,
) -> AppResult<Json<CafeTableWithOrder>> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager])?;
    let table = state.db.update_table(&id, payload).await?;
    state
        .db
        .record_audit_log(NewAuditLog {
            user_id: Some(auth.id().to_string()),
            action: "table.update".to_string(),
            entity_type: "cafe_table".to_string(),
            entity_id: Some(table.id.clone()),
            details: json!({ "name": table.name, "status": table.status, "is_active": table.is_active }),
        })
        .await?;
    Ok(Json(table))
}

pub async fn update_table_status(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(payload): Json<UpdateTableStatusRequest>,
) -> AppResult<Json<CafeTableWithOrder>> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager, UserRole::Cashier])?;
    let table = state
        .db
        .update_table(
            &id,
            UpdateTableRequest {
                zone_id: None,
                name: None,
                capacity: None,
                status: Some(payload.status),
                sort_order: None,
                is_active: None,
            },
        )
        .await?;
    Ok(Json(table))
}

pub async fn transfer_table(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(payload): Json<TransferTableRequest>,
) -> AppResult<Json<TableTransferResponse>> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager, UserRole::Cashier])?;
    let result = state.db.transfer_table(&id, payload).await?;
    state
        .db
        .record_audit_log(NewAuditLog {
            user_id: Some(auth.id().to_string()),
            action: "table.transfer".to_string(),
            entity_type: "cafe_table".to_string(),
            entity_id: Some(result.source_table_id.clone()),
            details: json!({
                "target_table_id": result.target_table_id,
                "moved_order_ids": result.moved_order_ids,
            }),
        })
        .await?;
    state.realtime.publish(
        "order.items_updated",
        json!({
            "source_table_id": result.source_table_id,
            "target_table_id": result.target_table_id,
            "moved_order_ids": result.moved_order_ids,
        }),
    );
    Ok(Json(result))
}

pub async fn merge_tables(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(payload): Json<MergeTablesRequest>,
) -> AppResult<Json<TableMergeResponse>> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager, UserRole::Cashier])?;
    let result = state.db.merge_tables(&id, payload, auth.id()).await?;
    state
        .db
        .record_audit_log(NewAuditLog {
            user_id: Some(auth.id().to_string()),
            action: "table.merge".to_string(),
            entity_type: "order".to_string(),
            entity_id: Some(result.target_order_id.clone()),
            details: json!({
                "source_table_id": id,
                "source_order_id": result.source_order_id,
                "merged_item_count": result.merged_item_count,
                "new_total_amount": result.order.order.total_amount,
            }),
        })
        .await?;
    state.realtime.publish(
        "order.cancelled",
        json!({
            "order_id": result.source_order_id,
            "reason": "Ghép bàn",
        }),
    );
    state.realtime.publish(
        "order.items_updated",
        json!({
            "order_id": result.target_order_id,
            "merged_item_count": result.merged_item_count,
        }),
    );
    Ok(Json(result))
}
