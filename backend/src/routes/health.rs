use axum::{Json, extract::State};

use crate::{config::APP_NAME, error::AppResult, models::HealthResponse, routes::AppState};

pub async fn health_check(State(state): State<AppState>) -> AppResult<Json<HealthResponse>> {
    state.db.ping().await?;

    Ok(Json(HealthResponse {
        status: "ok",
        app_name: APP_NAME,
        version: env!("CARGO_PKG_VERSION"),
        db_driver: state.db.driver_name(),
        timezone: state.config.store_timezone.clone(),
    }))
}
