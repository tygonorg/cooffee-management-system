use axum::{
    Json,
    extract::{Path, State},
};
use serde_json::json;

use crate::{
    auth::AuthUser,
    error::AppResult,
    models::{
        NewAuditLog, ProductRecipesResponse, RecipesCostAnalysisResponse,
        UpdateProductRecipesRequest, UserRole,
    },
    routes::AppState,
};

pub async fn get_product_recipes(
    _auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<Json<ProductRecipesResponse>> {
    let res = state.db.get_product_recipes(&id).await?;
    Ok(Json(res))
}

pub async fn update_product_recipes(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(payload): Json<UpdateProductRecipesRequest>,
) -> AppResult<Json<ProductRecipesResponse>> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager])?;
    let variant_id = payload.variant_id.clone();
    let line_count = payload.lines.len();
    let res = state.db.update_product_recipes(&id, payload).await?;
    state
        .db
        .record_audit_log(NewAuditLog {
            user_id: Some(auth.id().to_string()),
            action: "recipe.update".to_string(),
            entity_type: "product".to_string(),
            entity_id: Some(id),
            details: json!({
                "product_sku": res.product_sku,
                "variant_id": variant_id,
                "line_count": line_count,
                "estimated_cogs": res.default_recipe.estimated_cogs,
            }),
        })
        .await?;
    Ok(Json(res))
}

pub async fn cost_analysis(
    auth: AuthUser,
    State(state): State<AppState>,
) -> AppResult<Json<RecipesCostAnalysisResponse>> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager])?;
    let res = state.db.get_recipes_cost_analysis().await?;
    Ok(Json(res))
}
