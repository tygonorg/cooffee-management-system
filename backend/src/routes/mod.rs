pub mod audit;
pub mod auth;
pub mod cash_ledger;
pub mod health;
pub mod kds;
pub mod menu;
pub mod orders;
pub mod settings;
pub mod shifts;
pub mod tables;
pub mod users;

use axum::{
    Router,
    http::{HeaderValue, Method, header},
    routing::{get, patch, post, put},
};
use tower_http::{
    cors::{Any, CorsLayer},
    trace::TraceLayer,
};

use crate::{config::Config, db::DbPool, realtime::RealtimeHub};

#[derive(Clone)]
pub struct AppState {
    pub db: DbPool,
    pub config: Config,
    pub realtime: RealtimeHub,
}

pub fn create_router(db: DbPool, config: Config) -> Router {
    let cors = build_cors_layer(&config.cors_origin);
    let realtime = RealtimeHub::default();
    let state = AppState {
        db,
        config,
        realtime,
    };

    let api_routes = Router::new()
        .route("/health", get(health::health_check))
        .route("/auth/login", post(auth::login))
        .route("/auth/pin-login", post(auth::pin_login))
        .route("/auth/me", get(auth::me))
        .route("/dashboard/overview", get(settings::overview))
        .route("/dashboard/sales-summary", get(settings::sales_summary))
        .route(
            "/settings",
            get(settings::get_settings).put(settings::update_settings),
        )
        .route("/users", get(users::list_users).post(users::create_user))
        .route(
            "/users/{id}",
            get(users::get_user)
                .put(users::update_user)
                .patch(users::update_user),
        )
        .route("/users/{id}/status", patch(users::update_user_status))
        .route("/users/{id}/password", post(users::reset_password))
        .route("/users/{id}/pin", post(users::reset_pin))
        .route("/audit-logs", get(audit::list_audit_logs))
        // Phase 1: Menu & Modifiers
        .route("/menu/pos", get(menu::get_pos_menu))
        .route(
            "/categories",
            get(menu::list_categories).post(menu::create_category),
        )
        .route(
            "/categories/{id}",
            put(menu::update_category)
                .patch(menu::update_category)
                .delete(menu::delete_category),
        )
        .route(
            "/products",
            get(menu::list_products).post(menu::create_product),
        )
        .route(
            "/products/{id}",
            get(menu::get_product)
                .put(menu::update_product)
                .patch(menu::update_product),
        )
        .route("/products/{id}/status", patch(menu::update_product_status))
        .route(
            "/modifier-groups",
            get(menu::list_modifier_groups).post(menu::create_modifier_group),
        )
        .route(
            "/modifier-groups/{id}",
            put(menu::update_modifier_group)
                .patch(menu::update_modifier_group)
                .delete(menu::delete_modifier_group),
        )
        // Phase 1: Zones & Tables
        .route(
            "/zones",
            get(tables::list_zones).post(tables::create_zone),
        )
        .route(
            "/zones/{id}",
            put(tables::update_zone)
                .patch(tables::update_zone)
                .delete(tables::delete_zone),
        )
        .route(
            "/tables",
            get(tables::list_tables).post(tables::create_table),
        )
        .route(
            "/tables/{id}",
            get(tables::get_table)
                .put(tables::update_table)
                .patch(tables::update_table),
        )
        .route("/tables/{id}/status", patch(tables::update_table_status))
        .route("/tables/{id}/transfer", post(tables::transfer_table))
        .route("/tables/{id}/merge", post(tables::merge_tables))
        // Phase 1: Orders, POS & Cash Ledger
        .route(
            "/orders",
            get(orders::list_orders).post(orders::create_order),
        )
        .route(
            "/orders/{id}",
            get(orders::get_order)
                .put(orders::update_order)
                .patch(orders::update_order),
        )
        .route("/orders/{id}/items", post(orders::add_order_items))
        .route(
            "/orders/{id}/items/{item_id}",
            put(orders::update_order_item)
                .patch(orders::update_order_item)
                .delete(orders::delete_order_item),
        )
        .route("/orders/{id}/split", post(orders::split_order))
        .route("/orders/{id}/pay", post(orders::pay_order))
        .route("/orders/{id}/cancel", post(orders::cancel_order))
        .route("/orders/{id}/refund", post(orders::refund_order))
        .route("/cash-ledger", get(cash_ledger::list_cash_ledger))
        // Phase 2: Realtime Barista KDS
        .route("/kds/stream", get(kds::stream_events))
        .route("/kds/queue", get(kds::get_kds_queue))
        .route("/kds/items/{item_id}/status", patch(kds::update_item_status))
        .route(
            "/kds/orders/{order_id}/status",
            patch(kds::update_order_status),
        )
        // Phase 2: Shifts, Cash Movements & 2-party PIN Handover
        .route("/shifts", get(shifts::list_shifts))
        .route("/shifts/current", get(shifts::get_current_shift))
        .route("/shifts/open", post(shifts::open_shift))
        .route("/shifts/current/movements", post(shifts::create_movement))
        .route("/shifts/current/close", post(shifts::close_shift))
        .route("/shifts/{id}", get(shifts::get_shift));

    Router::new()
        .nest("/api", api_routes)
        .layer(cors)
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

fn build_cors_layer(cors_origin: &str) -> CorsLayer {
    let methods = [
        Method::GET,
        Method::POST,
        Method::PATCH,
        Method::PUT,
        Method::DELETE,
        Method::OPTIONS,
    ];

    if cors_origin.trim() == "*" {
        return CorsLayer::new()
            .allow_origin(Any)
            .allow_methods(methods)
            .allow_headers(Any);
    }

    let origins: Vec<HeaderValue> = cors_origin
        .split(',')
        .filter_map(|s| HeaderValue::from_str(s.trim()).ok())
        .collect();

    if origins.is_empty() {
        CorsLayer::new()
            .allow_origin(Any)
            .allow_methods(methods)
            .allow_headers(Any)
    } else {
        CorsLayer::new()
            .allow_origin(origins)
            .allow_methods(methods)
            .allow_headers([header::CONTENT_TYPE, header::AUTHORIZATION])
    }
}
