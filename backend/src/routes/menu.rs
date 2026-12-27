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
        Category, CreateCategoryRequest, CreateModifierGroupRequest, CreateProductRequest,
        ListProductsQuery, ModifierGroupDetail, NewAuditLog, PosMenuResponse, ProductDetail,
        UpdateCategoryRequest, UpdateModifierGroupRequest, UpdateProductRequest,
        UpdateProductStatusRequest, UserRole,
    },
    routes::AppState,
};

#[derive(Debug, Deserialize, Default)]
pub struct IncludeInactiveQuery {
    pub include_inactive: Option<bool>,
}

// ------------------------------------------------------------------
// Categories
// ------------------------------------------------------------------
pub async fn list_categories(
    _auth: AuthUser,
    State(state): State<AppState>,
    Query(query): Query<IncludeInactiveQuery>,
) -> AppResult<Json<Vec<Category>>> {
    let items = state
        .db
        .list_categories(query.include_inactive.unwrap_or(false))
        .await?;
    Ok(Json(items))
}

pub async fn create_category(
    auth: AuthUser,
    State(state): State<AppState>,
    Json(payload): Json<CreateCategoryRequest>,
) -> AppResult<(StatusCode, Json<Category>)> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager])?;
    let cat = state.db.create_category(payload).await?;
    state
        .db
        .record_audit_log(NewAuditLog {
            user_id: Some(auth.id().to_string()),
            action: "category.create".to_string(),
            entity_type: "category".to_string(),
            entity_id: Some(cat.id.clone()),
            details: json!({ "name": cat.name }),
        })
        .await?;
    Ok((StatusCode::CREATED, Json(cat)))
}

pub async fn update_category(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(payload): Json<UpdateCategoryRequest>,
) -> AppResult<Json<Category>> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager])?;
    let cat = state.db.update_category(&id, payload).await?;
    state
        .db
        .record_audit_log(NewAuditLog {
            user_id: Some(auth.id().to_string()),
            action: "category.update".to_string(),
            entity_type: "category".to_string(),
            entity_id: Some(cat.id.clone()),
            details: json!({ "name": cat.name, "is_active": cat.is_active }),
        })
        .await?;
    Ok(Json(cat))
}

pub async fn delete_category(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<StatusCode> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager])?;
    state.db.delete_category(&id).await?;
    state
        .db
        .record_audit_log(NewAuditLog {
            user_id: Some(auth.id().to_string()),
            action: "category.delete".to_string(),
            entity_type: "category".to_string(),
            entity_id: Some(id),
            details: json!({}),
        })
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

// ------------------------------------------------------------------
// Products
// ------------------------------------------------------------------
pub async fn list_products(
    _auth: AuthUser,
    State(state): State<AppState>,
    Query(query): Query<ListProductsQuery>,
) -> AppResult<Json<Vec<ProductDetail>>> {
    let items = state.db.list_products(&query).await?;
    Ok(Json(items))
}

pub async fn get_product(
    _auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<Json<ProductDetail>> {
    let item = state.db.get_product_by_id(&id).await?;
    Ok(Json(item))
}

pub async fn create_product(
    auth: AuthUser,
    State(state): State<AppState>,
    Json(payload): Json<CreateProductRequest>,
) -> AppResult<(StatusCode, Json<ProductDetail>)> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager])?;
    let item = state.db.create_product(payload).await?;
    state
        .db
        .record_audit_log(NewAuditLog {
            user_id: Some(auth.id().to_string()),
            action: "product.create".to_string(),
            entity_type: "product".to_string(),
            entity_id: Some(item.id.clone()),
            details: json!({
                "sku": item.sku,
                "name": item.name,
                "base_price": item.base_price,
                "status": item.status,
            }),
        })
        .await?;
    Ok((StatusCode::CREATED, Json(item)))
}

pub async fn update_product(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(payload): Json<UpdateProductRequest>,
) -> AppResult<Json<ProductDetail>> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager])?;
    let item = state.db.update_product(&id, payload).await?;
    state
        .db
        .record_audit_log(NewAuditLog {
            user_id: Some(auth.id().to_string()),
            action: "product.update".to_string(),
            entity_type: "product".to_string(),
            entity_id: Some(item.id.clone()),
            details: json!({
                "sku": item.sku,
                "name": item.name,
                "base_price": item.base_price,
                "status": item.status,
            }),
        })
        .await?;
    Ok(Json(item))
}

pub async fn update_product_status(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(payload): Json<UpdateProductStatusRequest>,
) -> AppResult<Json<ProductDetail>> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager, UserRole::Barista])?;
    let item = state.db.update_product_status(&id, &payload.status).await?;
    state
        .db
        .record_audit_log(NewAuditLog {
            user_id: Some(auth.id().to_string()),
            action: "product.status".to_string(),
            entity_type: "product".to_string(),
            entity_id: Some(item.id.clone()),
            details: json!({ "name": item.name, "status": item.status }),
        })
        .await?;
    state.realtime.publish(
        "product.status_changed",
        json!({
            "product_id": item.id,
            "sku": item.sku,
            "name": item.name,
            "status": item.status,
            "updated_by": auth.id(),
        }),
    );
    Ok(Json(item))
}

// ------------------------------------------------------------------
// Modifier Groups
// ------------------------------------------------------------------
pub async fn list_modifier_groups(
    _auth: AuthUser,
    State(state): State<AppState>,
) -> AppResult<Json<Vec<ModifierGroupDetail>>> {
    let items = state.db.list_modifier_groups().await?;
    Ok(Json(items))
}

pub async fn create_modifier_group(
    auth: AuthUser,
    State(state): State<AppState>,
    Json(payload): Json<CreateModifierGroupRequest>,
) -> AppResult<(StatusCode, Json<ModifierGroupDetail>)> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager])?;
    let group = state.db.create_modifier_group(payload).await?;
    state
        .db
        .record_audit_log(NewAuditLog {
            user_id: Some(auth.id().to_string()),
            action: "modifier_group.create".to_string(),
            entity_type: "modifier_group".to_string(),
            entity_id: Some(group.id.clone()),
            details: json!({ "name": group.name, "option_count": group.options.len() }),
        })
        .await?;
    Ok((StatusCode::CREATED, Json(group)))
}

pub async fn update_modifier_group(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(payload): Json<UpdateModifierGroupRequest>,
) -> AppResult<Json<ModifierGroupDetail>> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager])?;
    let group = state.db.update_modifier_group(&id, payload).await?;
    state
        .db
        .record_audit_log(NewAuditLog {
            user_id: Some(auth.id().to_string()),
            action: "modifier_group.update".to_string(),
            entity_type: "modifier_group".to_string(),
            entity_id: Some(group.id.clone()),
            details: json!({ "name": group.name, "option_count": group.options.len() }),
        })
        .await?;
    Ok(Json(group))
}

pub async fn delete_modifier_group(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<StatusCode> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager])?;
    state.db.delete_modifier_group(&id).await?;
    state
        .db
        .record_audit_log(NewAuditLog {
            user_id: Some(auth.id().to_string()),
            action: "modifier_group.delete".to_string(),
            entity_type: "modifier_group".to_string(),
            entity_id: Some(id),
            details: json!({}),
        })
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

// ------------------------------------------------------------------
// POS Menu Bundle
// ------------------------------------------------------------------
pub async fn get_pos_menu(
    _auth: AuthUser,
    State(state): State<AppState>,
) -> AppResult<Json<PosMenuResponse>> {
    let menu = state.db.get_pos_menu().await?;
    Ok(Json(menu))
}
