use axum::{Json, extract::State};

use crate::{error::AppResult, models::HealthResponse, routes::AppState};

pub async fn health_check(State(state): State<AppState>) -> AppResult<Json<HealthResponse>> {
    state.db.ping().await?;

    Ok(Json(HealthResponse {
        status: "ok",
        db_driver: state.db.driver_name(),
        version: env!("CARGO_PKG_VERSION"),
    }))
}
