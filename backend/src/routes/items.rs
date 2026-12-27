use axum::{
    Json,
    extract::{Path, Query, State},
    http::StatusCode,
};

use crate::{
    error::AppResult,
    models::{CreateItemRequest, DashboardSummary, Item, ListItemsQuery, UpdateItemRequest},
    routes::AppState,
};

pub async fn summary(State(state): State<AppState>) -> AppResult<Json<DashboardSummary>> {
    let data = state.db.dashboard_summary().await?;
    Ok(Json(data))
}

pub async fn list_items(
    State(state): State<AppState>,
    Query(query): Query<ListItemsQuery>,
) -> AppResult<Json<Vec<Item>>> {
    let items = state.db.list_items(&query).await?;
    Ok(Json(items))
}

pub async fn get_item(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<Json<Item>> {
    let item = state.db.get_item(&id).await?;
    Ok(Json(item))
}

pub async fn create_item(
    State(state): State<AppState>,
    Json(payload): Json<CreateItemRequest>,
) -> AppResult<(StatusCode, Json<Item>)> {
    let item = state.db.create_item(payload).await?;
    Ok((StatusCode::CREATED, Json(item)))
}

pub async fn update_item(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(payload): Json<UpdateItemRequest>,
) -> AppResult<Json<Item>> {
    let item = state.db.update_item(&id, payload).await?;
    Ok(Json(item))
}

pub async fn delete_item(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<StatusCode> {
    state.db.delete_item(&id).await?;
    Ok(StatusCode::NO_CONTENT)
}
