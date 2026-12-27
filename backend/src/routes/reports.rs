use axum::{
    Json,
    extract::{Query, State},
    http::{HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};

use crate::{
    auth::AuthUser,
    error::AppResult,
    models::{
        ExportCsvQuery, HourlySalesResponse, MenuEngineeringResponse, ReportRangeQuery,
        StaffPerformanceResponse, UserRole,
    },
    routes::AppState,
};

pub async fn menu_engineering(
    auth: AuthUser,
    State(state): State<AppState>,
    Query(query): Query<ReportRangeQuery>,
) -> AppResult<Json<MenuEngineeringResponse>> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager])?;
    let res = state
        .db
        .get_menu_engineering(
            query.from.as_deref(),
            query.to.as_deref(),
            &state.config.store_timezone,
        )
        .await?;
    Ok(Json(res))
}

pub async fn hourly_sales(
    auth: AuthUser,
    State(state): State<AppState>,
    Query(query): Query<ReportRangeQuery>,
) -> AppResult<Json<HourlySalesResponse>> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager])?;
    let res = state
        .db
        .get_hourly_sales(
            query.from.as_deref(),
            query.to.as_deref(),
            &state.config.store_timezone,
        )
        .await?;
    Ok(Json(res))
}

pub async fn staff_performance(
    auth: AuthUser,
    State(state): State<AppState>,
    Query(query): Query<ReportRangeQuery>,
) -> AppResult<Json<StaffPerformanceResponse>> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager])?;
    let res = state
        .db
        .get_staff_performance(
            query.from.as_deref(),
            query.to.as_deref(),
            &state.config.store_timezone,
        )
        .await?;
    Ok(Json(res))
}

pub async fn export_csv(
    auth: AuthUser,
    State(state): State<AppState>,
    Query(query): Query<ExportCsvQuery>,
) -> AppResult<Response> {
    auth.require_roles(&[UserRole::Admin, UserRole::Manager])?;
    let (filename, csv_content) = state
        .db
        .export_report_csv(
            &query.report,
            query.from.as_deref(),
            query.to.as_deref(),
            &state.config.store_timezone,
        )
        .await?;

    let content_disp = format!("attachment; filename=\"{}\"", filename);
    let mut headers = axum::http::HeaderMap::new();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/csv; charset=utf-8"),
    );
    if let Ok(val) = HeaderValue::from_str(&content_disp) {
        headers.insert(header::CONTENT_DISPOSITION, val);
    }
    Ok((StatusCode::OK, headers, csv_content).into_response())
}
