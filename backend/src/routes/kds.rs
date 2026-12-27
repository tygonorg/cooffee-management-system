use std::{convert::Infallible, time::Duration};

use axum::{
    Json,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode, header},
    response::{
        IntoResponse, Response,
        sse::{Event, KeepAlive, Sse},
    },
};
use serde_json::json;
use tokio_stream::{StreamExt, wrappers::BroadcastStream};

use crate::{
    auth::{AuthUser, authenticate_token},
    error::{AppError, AppResult},
    models::{KdsOrderCard, KdsQueueQuery, KdsStreamQuery, UpdateKitchenStatusRequest, UserRole},
    routes::AppState,
};

/// SSE realtime stream supporting both `Authorization: Bearer <token>` and `?token=<jwt>`
/// (because browser `EventSource` cannot send custom headers).
pub async fn stream_events(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<KdsStreamQuery>,
) -> AppResult<Response> {
    let header_token = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer ").or_else(|| s.strip_prefix("bearer ")))
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let query_token = query
        .token
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let token = header_token.or(query_token).ok_or_else(|| {
        AppError::Unauthorized("Vui lòng cung cấp token xác thực cho kênh realtime SSE.".to_string())
    })?;

    let user = authenticate_token(token, &state).await?;
    let rx = state.realtime.subscribe();

    let initial = Event::default().event("connected").data(
        json!({
            "user_id": user.id,
            "role": user.role,
            "message": "Đã kết nối kênh realtime KDS & Ca làm việc"
        })
        .to_string(),
    );

    let initial_stream = tokio_stream::once(Ok::<Event, Infallible>(initial));
    let live_stream = BroadcastStream::new(rx).filter_map(|msg| match msg {
        Ok(evt) => {
            let payload = serde_json::to_string(&evt).unwrap_or_else(|_| "{}".to_string());
            Some(Ok::<Event, Infallible>(
                Event::default().event(evt.event).data(payload),
            ))
        }
        Err(_) => None,
    });

    let stream = initial_stream.chain(live_stream);
    let sse = Sse::new(stream).keep_alive(
        KeepAlive::new()
            .interval(Duration::from_secs(15))
            .text("ping"),
    );

    let mut response = sse.into_response();
    *response.status_mut() = StatusCode::OK;
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("no-cache"),
    );
    response.headers_mut().insert(
        header::HeaderName::from_static("x-accel-buffering"),
        header::HeaderValue::from_static("no"),
    );
    Ok(response)
}

pub async fn get_kds_queue(
    _auth: AuthUser,
    State(state): State<AppState>,
    Query(query): Query<KdsQueueQuery>,
) -> AppResult<Json<Vec<KdsOrderCard>>> {
    let cards = state
        .db
        .list_kds_queue(query.status.as_deref(), &state.config.store_timezone)
        .await?;
    Ok(Json(cards))
}

pub async fn update_item_status(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(item_id): Path<String>,
    Json(payload): Json<UpdateKitchenStatusRequest>,
) -> AppResult<Json<KdsOrderCard>> {
    auth.require_roles(&[
        UserRole::Admin,
        UserRole::Manager,
        UserRole::Barista,
        UserRole::Cashier,
    ])?;

    let (card, prev_status, next_status) = state
        .db
        .update_kds_item_status(&item_id, &payload.kitchen_status, auth.role())
        .await?;

    state.realtime.publish(
        "kds.item_status_changed",
        json!({
            "order_id": card.id,
            "invoice_number": card.invoice_number,
            "item_id": item_id,
            "previous_status": prev_status,
            "kitchen_status": next_status,
            "overall_status": card.overall_status,
            "updated_by": auth.id(),
        }),
    );

    Ok(Json(card))
}

pub async fn update_order_status(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(order_id): Path<String>,
    Json(payload): Json<UpdateKitchenStatusRequest>,
) -> AppResult<Json<KdsOrderCard>> {
    auth.require_roles(&[
        UserRole::Admin,
        UserRole::Manager,
        UserRole::Barista,
        UserRole::Cashier,
    ])?;

    let (card, next_status, updated_count) = state
        .db
        .update_kds_order_status(&order_id, &payload.kitchen_status, auth.role())
        .await?;

    state.realtime.publish(
        "kds.order_status_changed",
        json!({
            "order_id": card.id,
            "invoice_number": card.invoice_number,
            "kitchen_status": next_status,
            "overall_status": card.overall_status,
            "updated_count": updated_count,
            "updated_by": auth.id(),
        }),
    );

    Ok(Json(card))
}
