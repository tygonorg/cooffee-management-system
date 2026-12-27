pub mod audit;
pub mod auth;
pub mod cash_ledger;
pub mod crm;
pub mod finance;
pub mod health;
pub mod hr;
pub mod inventory;
pub mod kds;
pub mod menu;
pub mod orders;
pub mod promotions;
pub mod qr_orders;
pub mod recipes;
pub mod reports;
pub mod settings;
pub mod shifts;
pub mod suppliers;
pub mod system;
pub mod tables;
pub mod users;

use axum::{
    Router,
    http::{HeaderValue, Method, header},
    middleware,
    routing::{get, patch, post, put},
};
use tower_http::{
    cors::{Any, CorsLayer},
    trace::TraceLayer,
};

use crate::{
    auth::{RateLimiter, rate_limit_middleware, security_headers_middleware},
    config::Config,
    db::DbPool,
    realtime::RealtimeHub,
};

#[derive(Clone)]
pub struct AppState {
    pub db: DbPool,
    pub config: Config,
    pub realtime: RealtimeHub,
    pub rate_limiter: RateLimiter,
}

pub fn create_router(db: DbPool, config: Config) -> Router {
    let cors = build_cors_layer(&config.cors_origin);
    let realtime = RealtimeHub::default();
    let rate_limiter = RateLimiter::new(config.auth_rate_limit_per_min);
    let state = AppState {
        db,
        config,
        realtime,
        rate_limiter,
    };

    let rate_limited_routes = Router::new()
        .route("/auth/login", post(auth::login))
        .route("/auth/pin-login", post(auth::pin_login))
        // Phase 6: Public Guest QR Order API (no JWT; authenticated by qr_token)
        .route(
            "/public/qr/{qr_token}/menu",
            get(qr_orders::public_get_menu),
        )
        .route(
            "/public/qr/{qr_token}/orders",
            post(qr_orders::public_submit_order),
        )
        .route(
            "/public/qr/{qr_token}/requests/{request_id}",
            get(qr_orders::public_get_request_status),
        )
        .layer(middleware::from_fn_with_state(
            state.clone(),
            rate_limit_middleware,
        ));

    let api_routes = Router::new()
        .route("/health", get(health::health_check))
        .merge(rate_limited_routes)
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
        .route(
            "/tables/{id}/qr-token/rotate",
            post(qr_orders::rotate_table_qr_token),
        )
        // Phase 6: Staff QR Order Approval Queue
        .route("/qr-orders", get(qr_orders::list_qr_orders))
        .route("/qr-orders/{id}/approve", post(qr_orders::approve_qr_order))
        .route("/qr-orders/{id}/reject", post(qr_orders::reject_qr_order))
        // Phase 6: System Info & Database Backups (Admin ONLY)
        .route("/system/info", get(system::get_system_info))
        .route(
            "/system/backups",
            get(system::list_backups).post(system::create_backup),
        )
        .route(
            "/system/backups/{id}",
            axum::routing::delete(system::delete_backup),
        )
        .route("/system/backups/{id}/verify", post(system::verify_backup))
        .route(
            "/system/backups/{id}/download",
            get(system::download_backup),
        )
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
        .route("/shifts/{id}", get(shifts::get_shift))
        // Phase 3: Suppliers, Purchase Orders & Payables
        .route(
            "/suppliers",
            get(suppliers::list_suppliers).post(suppliers::create_supplier),
        )
        .route("/suppliers/payables-summary", get(suppliers::payables_summary))
        .route(
            "/suppliers/{id}",
            get(suppliers::get_supplier)
                .put(suppliers::update_supplier)
                .patch(suppliers::update_supplier),
        )
        .route(
            "/suppliers/{id}/ingredients",
            put(suppliers::update_supplier_ingredients),
        )
        .route(
            "/purchase-orders",
            get(suppliers::list_purchase_orders).post(suppliers::create_purchase_order),
        )
        .route("/purchase-orders/{id}", get(suppliers::get_purchase_order))
        .route(
            "/purchase-orders/{id}/receive",
            post(suppliers::receive_purchase_order),
        )
        .route(
            "/purchase-orders/{id}/cancel",
            post(suppliers::cancel_purchase_order),
        )
        .route(
            "/purchase-orders/{id}/payments",
            post(suppliers::create_supplier_payment),
        )
        // Phase 3: Ingredients, Waste, Stocktakes & Alerts
        .route(
            "/ingredients",
            get(inventory::list_ingredients).post(inventory::create_ingredient),
        )
        .route(
            "/ingredients/{id}",
            get(inventory::get_ingredient)
                .put(inventory::update_ingredient)
                .patch(inventory::update_ingredient),
        )
        .route("/inventory/waste", post(inventory::create_waste))
        .route("/inventory/transactions", get(inventory::list_transactions))
        .route("/inventory/alerts", get(inventory::get_alerts))
        .route(
            "/stocktakes",
            get(inventory::list_stocktakes).post(inventory::create_stocktake),
        )
        .route("/stocktakes/{id}", get(inventory::get_stocktake))
        // Phase 3: Recipes (BOM) & Cost Analysis
        .route(
            "/products/{id}/recipes",
            get(recipes::get_product_recipes).put(recipes::update_product_recipes),
        )
        .route("/recipes/cost-analysis", get(recipes::cost_analysis))
        // Phase 4: CRM, Loyalty & Promotions
        .route(
            "/customers",
            get(crm::list_customers).post(crm::create_customer),
        )
        .route("/customers/lookup", get(crm::lookup_customer))
        .route(
            "/customers/{id}",
            get(crm::get_customer)
                .put(crm::update_customer)
                .patch(crm::update_customer),
        )
        .route("/customers/{id}/adjust-points", post(crm::adjust_points))
        .route(
            "/promotions",
            get(promotions::list_promotions).post(promotions::create_promotion),
        )
        .route("/promotions/evaluate", post(promotions::evaluate_promotions))
        .route(
            "/promotions/{id}",
            get(promotions::get_promotion)
                .put(promotions::update_promotion)
                .patch(promotions::update_promotion)
                .delete(promotions::delete_promotion),
        )
        // Phase 5: Finance (Fund Accounts, Ledger, Expenses, P&L & Break-even)
        .route("/finance/fund-accounts", get(finance::list_fund_accounts))
        .route(
            "/finance/fund-accounts/transfer",
            post(finance::transfer_funds),
        )
        .route(
            "/finance/transactions",
            get(finance::list_transactions),
        )
        .route(
            "/finance/transactions/manual",
            post(finance::create_manual_transaction),
        )
        .route(
            "/finance/expense-categories",
            get(finance::list_expense_categories).post(finance::create_expense_category),
        )
        .route(
            "/finance/expenses",
            get(finance::list_expenses).post(finance::create_expense),
        )
        .route(
            "/finance/expenses/{id}",
            put(finance::update_expense)
                .patch(finance::update_expense)
                .delete(finance::delete_expense),
        )
        .route("/finance/pnl", get(finance::get_pnl))
        // Phase 5: Advanced Reports & CSV Export
        .route(
            "/reports/menu-engineering",
            get(reports::menu_engineering),
        )
        .route("/reports/hourly-sales", get(reports::hourly_sales))
        .route(
            "/reports/staff-performance",
            get(reports::staff_performance),
        )
        .route("/reports/export.csv", get(reports::export_csv))
        // Phase 5: HR, Schedules, Attendance & Payroll
        .route("/hr/staff-profiles", get(hr::list_staff_profiles))
        .route(
            "/hr/staff-profiles/{user_id}",
            put(hr::upsert_staff_profile).patch(hr::upsert_staff_profile),
        )
        .route(
            "/hr/schedules",
            get(hr::list_schedules).post(hr::create_schedule),
        )
        .route(
            "/hr/schedules/{id}",
            axum::routing::delete(hr::delete_schedule),
        )
        .route("/hr/attendance", get(hr::list_attendance))
        .route("/hr/attendance/clock-in", post(hr::clock_in))
        .route("/hr/attendance/clock-out", post(hr::clock_out))
        .route("/hr/payroll-summary", get(hr::payroll_summary));

    Router::new()
        .nest("/api", api_routes)
        .layer(cors)
        .layer(middleware::from_fn(security_headers_middleware))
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
