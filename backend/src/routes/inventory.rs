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
        CreateIngredientRequest, CreateStocktakeRequest, CreateWasteRequest, CreateWasteResponse,
        IngredientView, InventoryAlertsResponse, InventoryTransactionListResponse,
        ListIngredientsQuery, ListInventoryTransactionsQuery, NewAuditLog, StocktakeDetail,
        StocktakeRow, UpdateIngredientRequest, UserRole,
    },
    routes::AppState,
};

pub async fn list_ingredients(
    _auth: AuthUser,
    State(state): State<AppState>,
    Query(query): Query<ListIngredientsQuery>,
) -> AppResult<Json<Vec<IngredientView>>> {
    let items = state.db.list_ingredients(&query).await?;
    Ok(Json(items))
}

pub async fn get_ingredient(
    _auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<Json<IngredientView>> {
    let item = state.db.get_ingredient_view(&id).await?;
    Ok(Json(item))
}

pub async fn create_ingredient(
    auth: AuthUser,
    State(state): State<AppState>,
    Json(payload): Json<CreateIngredientRequest>,
) -> AppResult<(StatusCode, Json<IngredientView>)> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager])?;
    let item = state.db.create_ingredient(payload).await?;
    state
        .db
        .record_audit_log(NewAuditLog {
            user_id: Some(auth.id().to_string()),
            action: "ingredient.create".to_string(),
            entity_type: "ingredient".to_string(),
            entity_id: Some(item.ingredient.id.clone()),
            details: json!({
                "sku": item.ingredient.sku,
                "name": item.ingredient.name,
                "current_stock": item.ingredient.current_stock,
                "weighted_avg_cost": item.ingredient.weighted_avg_cost,
            }),
        })
        .await?;
    Ok((StatusCode::CREATED, Json(item)))
}

pub async fn update_ingredient(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(payload): Json<UpdateIngredientRequest>,
) -> AppResult<Json<IngredientView>> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager])?;
    let item = state.db.update_ingredient(&id, payload).await?;
    state
        .db
        .record_audit_log(NewAuditLog {
            user_id: Some(auth.id().to_string()),
            action: "ingredient.update".to_string(),
            entity_type: "ingredient".to_string(),
            entity_id: Some(item.ingredient.id.clone()),
            details: json!({
                "sku": item.ingredient.sku,
                "name": item.ingredient.name,
                "min_stock": item.ingredient.min_stock,
                "is_active": item.ingredient.is_active,
            }),
        })
        .await?;
    Ok(Json(item))
}

pub async fn create_waste(
    auth: AuthUser,
    State(state): State<AppState>,
    Json(payload): Json<CreateWasteRequest>,
) -> AppResult<(StatusCode, Json<CreateWasteResponse>)> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager])?;
    let res = state.db.create_waste(payload, auth.id()).await?;
    state
        .db
        .record_audit_log(NewAuditLog {
            user_id: Some(auth.id().to_string()),
            action: "inventory.waste".to_string(),
            entity_type: "ingredient".to_string(),
            entity_id: Some(res.ingredient.ingredient.id.clone()),
            details: json!({
                "sku": res.ingredient.ingredient.sku,
                "name": res.ingredient.ingredient.name,
                "quantity_delta": res.transaction.quantity_delta,
                "total_cost": res.transaction.total_cost,
                "note": res.transaction.note,
            }),
        })
        .await?;
    state.realtime.publish(
        "inventory.updated",
        json!({
            "source": "inventory.waste",
            "ingredient_id": res.ingredient.ingredient.id,
        }),
    );
    Ok((StatusCode::CREATED, Json(res)))
}

pub async fn list_transactions(
    auth: AuthUser,
    State(state): State<AppState>,
    Query(query): Query<ListInventoryTransactionsQuery>,
) -> AppResult<Json<InventoryTransactionListResponse>> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager])?;
    let res = state
        .db
        .list_inventory_transactions(&query, &state.config.store_timezone)
        .await?;
    Ok(Json(res))
}

pub async fn get_alerts(
    _auth: AuthUser,
    State(state): State<AppState>,
) -> AppResult<Json<InventoryAlertsResponse>> {
    let alerts = state
        .db
        .get_inventory_alerts(&state.config.store_timezone)
        .await?;
    Ok(Json(alerts))
}

pub async fn list_stocktakes(
    auth: AuthUser,
    State(state): State<AppState>,
) -> AppResult<Json<Vec<StocktakeRow>>> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager])?;
    let rows = state.db.list_stocktakes().await?;
    Ok(Json(rows))
}

pub async fn get_stocktake(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<Json<StocktakeDetail>> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager])?;
    let detail = state.db.get_stocktake_detail(&id).await?;
    Ok(Json(detail))
}

pub async fn create_stocktake(
    auth: AuthUser,
    State(state): State<AppState>,
    Json(payload): Json<CreateStocktakeRequest>,
) -> AppResult<(StatusCode, Json<StocktakeDetail>)> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager])?;
    let detail = state
        .db
        .create_stocktake(payload, auth.id(), &state.config.store_timezone)
        .await?;
    state
        .db
        .record_audit_log(NewAuditLog {
            user_id: Some(auth.id().to_string()),
            action: "stocktake.create".to_string(),
            entity_type: "stocktake".to_string(),
            entity_id: Some(detail.stocktake.id.clone()),
            details: json!({
                "stocktake_code": detail.stocktake.stocktake_code,
                "item_count": detail.items.len(),
                "total_variance_value": detail.stocktake.total_variance_value,
            }),
        })
        .await?;
    state.realtime.publish(
        "inventory.updated",
        json!({
            "source": "stocktake.create",
            "stocktake_id": detail.stocktake.id,
        }),
    );
    Ok((StatusCode::CREATED, Json(detail)))
}
