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
        CreatePromotionRequest, DeletePromotionResponse, EvaluatePromotionsRequest,
        EvaluatePromotionsResponse, ListPromotionsQuery, NewAuditLog, PromotionView,
        UpdatePromotionRequest, UserRole,
    },
    routes::AppState,
};

pub async fn list_promotions(
    _auth: AuthUser,
    State(state): State<AppState>,
    Query(query): Query<ListPromotionsQuery>,
) -> AppResult<Json<Vec<PromotionView>>> {
    let items = state.db.list_promotions(&query).await?;
    Ok(Json(items))
}

pub async fn get_promotion(
    _auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<Json<PromotionView>> {
    let item = state.db.get_promotion_by_id(&id).await?;
    Ok(Json(item))
}

pub async fn create_promotion(
    auth: AuthUser,
    State(state): State<AppState>,
    Json(payload): Json<CreatePromotionRequest>,
) -> AppResult<(StatusCode, Json<PromotionView>)> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager])?;
    let created = state.db.create_promotion(payload).await?;
    state
        .db
        .record_audit_log(NewAuditLog {
            user_id: Some(auth.id().to_string()),
            action: "promotion.create".to_string(),
            entity_type: "promotion".to_string(),
            entity_id: Some(created.promotion.id.clone()),
            details: json!({
                "code": created.promotion.code,
                "name": created.promotion.name,
                "promo_type": created.promotion.promo_type,
                "discount_type": created.promotion.discount_type,
                "discount_value": created.promotion.discount_value,
            }),
        })
        .await?;
    Ok((StatusCode::CREATED, Json(created)))
}

pub async fn update_promotion(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(payload): Json<UpdatePromotionRequest>,
) -> AppResult<Json<PromotionView>> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager])?;
    let updated = state.db.update_promotion(&id, payload).await?;
    state
        .db
        .record_audit_log(NewAuditLog {
            user_id: Some(auth.id().to_string()),
            action: "promotion.update".to_string(),
            entity_type: "promotion".to_string(),
            entity_id: Some(updated.promotion.id.clone()),
            details: json!({
                "code": updated.promotion.code,
                "name": updated.promotion.name,
                "is_active": updated.promotion.is_active,
            }),
        })
        .await?;
    Ok(Json(updated))
}

pub async fn delete_promotion(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<Json<DeletePromotionResponse>> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager])?;
    let res = state.db.delete_promotion(&id).await?;
    state
        .db
        .record_audit_log(NewAuditLog {
            user_id: Some(auth.id().to_string()),
            action: if res.deactivated {
                "promotion.deactivate".to_string()
            } else {
                "promotion.delete".to_string()
            },
            entity_type: "promotion".to_string(),
            entity_id: Some(id),
            details: json!({
                "deleted": res.deleted,
                "deactivated": res.deactivated,
            }),
        })
        .await?;
    Ok(Json(res))
}

pub async fn evaluate_promotions(
    auth: AuthUser,
    State(state): State<AppState>,
    Json(payload): Json<EvaluatePromotionsRequest>,
) -> AppResult<Json<EvaluatePromotionsResponse>> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager, UserRole::Cashier])?;
    let res = state
        .db
        .evaluate_promotions(payload, &state.config.store_timezone)
        .await?;
    Ok(Json(res))
}
