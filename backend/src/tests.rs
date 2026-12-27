use axum::{
    Router,
    body::Body,
    http::{Method, Request, StatusCode, header},
};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;

use crate::{config::Config, db::DbPool, routes::create_router};

async fn setup_app() -> (Router, DbPool) {
    let cfg = Config::for_test();
    let db = DbPool::connect(&cfg.database_url).await.unwrap();
    db.run_migrations().await.unwrap();
    db.seed_demo_data_if_empty(&cfg.store_timezone)
        .await
        .unwrap();
    let app = create_router(db.clone(), cfg);
    (app, db)
}

async fn send_json(
    app: &Router,
    method: Method,
    uri: &str,
    token: Option<&str>,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut builder = Request::builder().method(method).uri(uri);
    if let Some(tok) = token {
        builder = builder.header(header::AUTHORIZATION, format!("Bearer {}", tok));
    }
    let req = match body {
        Some(val) => builder
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(val.to_string()))
            .unwrap(),
        None => builder.body(Body::empty()).unwrap(),
    };

    let response = app.clone().oneshot(req).await.unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let json_val = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap_or(Value::Null)
    };
    (status, json_val)
}

async fn login_with_password(app: &Router, username: &str, password: &str) -> String {
    let (status, body) = send_json(
        app,
        Method::POST,
        "/api/auth/login",
        None,
        Some(json!({ "username": username, "password": password })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "login failed: {:?}", body);
    body["token"].as_str().unwrap().to_string()
}

#[tokio::test]
async fn health_returns_app_metadata() {
    let (app, _) = setup_app().await;
    let (status, body) = send_json(&app, Method::GET, "/api/health", None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["status"], "ok");
    assert_eq!(body["app_name"], "Cafe Management System");
    assert_eq!(body["db_driver"], "sqlite");
    assert_eq!(body["timezone"], "Asia/Ho_Chi_Minh");
    assert!(body["version"].as_str().is_some());
}

#[tokio::test]
async fn auth_password_and_pin_login_and_me_work() {
    let (app, _) = setup_app().await;

    // Missing token -> 401
    let (status, _) = send_json(&app, Method::GET, "/api/auth/me", None, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // Wrong password -> 401
    let (status, _) = send_json(
        &app,
        Method::POST,
        "/api/auth/login",
        None,
        Some(json!({ "username": "admin", "password": "wrong" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // Password login -> 200
    let (status, body) = send_json(
        &app,
        Method::POST,
        "/api/auth/login",
        None,
        Some(json!({ "username": "admin", "password": "admin123" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let admin_token = body["token"].as_str().unwrap();
    assert_eq!(body["user"]["username"], "admin");
    assert_eq!(body["user"]["role"], "admin");
    assert_eq!(body["user"]["has_pin"], true);
    assert!(body["user"].get("password_hash").is_none());
    assert!(body["user"].get("pin_hash").is_none());

    // /me with token -> 200
    let (status, me) = send_json(&app, Method::GET, "/api/auth/me", Some(admin_token), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(me["username"], "admin");

    // PIN login for cashier -> 200
    let (status, pin_body) = send_json(
        &app,
        Method::POST,
        "/api/auth/pin-login",
        None,
        Some(json!({ "pin": "3333" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(pin_body["user"]["username"], "cashier");
    assert_eq!(pin_body["user"]["role"], "cashier");

    // Wrong PIN -> 401
    let (status, _) = send_json(
        &app,
        Method::POST,
        "/api/auth/pin-login",
        None,
        Some(json!({ "pin": "9999" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn rbac_enforces_role_boundaries() {
    let (app, _) = setup_app().await;

    let admin_token = login_with_password(&app, "admin", "admin123").await;
    let manager_token = login_with_password(&app, "manager", "manager123").await;
    let cashier_token = login_with_password(&app, "cashier", "cashier123").await;
    let barista_token = login_with_password(&app, "barista", "barista123").await;

    // Cashier & barista cannot access /api/users or /api/audit-logs
    for token in [&cashier_token, &barista_token] {
        let (status, _) = send_json(&app, Method::GET, "/api/users", Some(token), None).await;
        assert_eq!(status, StatusCode::FORBIDDEN);

        let (status, _) =
            send_json(&app, Method::GET, "/api/audit-logs", Some(token), None).await;
        assert_eq!(status, StatusCode::FORBIDDEN);

        // Cashier & barista CAN read settings and overview
        let (status, _) = send_json(&app, Method::GET, "/api/settings", Some(token), None).await;
        assert_eq!(status, StatusCode::OK);

        let (status, overview) =
            send_json(&app, Method::GET, "/api/dashboard/overview", Some(token), None).await;
        assert_eq!(status, StatusCode::OK);
        assert!(overview["total_users"].is_null());
    }

    // Manager can read users & audit-logs, but CANNOT update store settings
    let (status, _) = send_json(&app, Method::GET, "/api/users", Some(&manager_token), None).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = send_json(
        &app,
        Method::GET,
        "/api/audit-logs",
        Some(&manager_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let (status, _) = send_json(
        &app,
        Method::PUT,
        "/api/settings",
        Some(&manager_token),
        Some(json!({
            "store_name": "Hack Store",
            "receipt_paper_width": "80mm",
            "timezone": "Asia/Ho_Chi_Minh"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // Manager cannot create an admin account
    let (status, _) = send_json(
        &app,
        Method::POST,
        "/api/users",
        Some(&manager_token),
        Some(json!({
            "username": "rogueadmin",
            "full_name": "Rogue",
            "role": "admin",
            "password": "password123"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // Admin can see management overview metrics
    let (status, overview) = send_json(
        &app,
        Method::GET,
        "/api/dashboard/overview",
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(overview["total_users"], 4);
    assert_eq!(overview["active_users"], 4);
    assert_eq!(overview["vietqr_configured"], true);
}

#[tokio::test]
async fn users_crud_pin_uniqueness_lock_and_audit_logs_work() {
    let (app, _) = setup_app().await;
    let admin_token = login_with_password(&app, "admin", "admin123").await;

    // Duplicate PIN rejected (1111 belongs to admin)
    let (status, _) = send_json(
        &app,
        Method::POST,
        "/api/users",
        Some(&admin_token),
        Some(json!({
            "username": "staff1",
            "full_name": "Nhân viên 1",
            "role": "cashier",
            "password": "password123",
            "pin": "1111"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);

    // Create new cashier with unique PIN 5555
    let (status, created) = send_json(
        &app,
        Method::POST,
        "/api/users",
        Some(&admin_token),
        Some(json!({
            "username": "staff1",
            "full_name": "Nguyễn Văn An",
            "role": "cashier",
            "password": "password123",
            "pin": "5555"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let user_id = created["id"].as_str().unwrap().to_string();
    assert_eq!(created["has_pin"], true);

    // New user can login with PIN 5555
    let (status, login_res) = send_json(
        &app,
        Method::POST,
        "/api/auth/pin-login",
        None,
        Some(json!({ "pin": "5555" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let staff_token = login_res["token"].as_str().unwrap().to_string();

    // Update user profile & promote to manager
    let (status, updated) = send_json(
        &app,
        Method::PUT,
        &format!("/api/users/{}", user_id),
        Some(&admin_token),
        Some(json!({
            "full_name": "Nguyễn Văn An (Trưởng ca)",
            "role": "manager"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(updated["role"], "manager");
    assert_eq!(updated["full_name"], "Nguyễn Văn An (Trưởng ca)");

    // Lock the user -> existing token immediately revoked & PIN login rejected
    let (status, locked) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/users/{}/status", user_id),
        Some(&admin_token),
        Some(json!({ "is_active": false })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(locked["is_active"], false);

    let (status, _) = send_json(&app, Method::GET, "/api/auth/me", Some(&staff_token), None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let (status, _) = send_json(
        &app,
        Method::POST,
        "/api/auth/pin-login",
        None,
        Some(json!({ "pin": "5555" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // Reset password & clear PIN after unlocking
    let (status, _) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/users/{}/status", user_id),
        Some(&admin_token),
        Some(json!({ "is_active": true })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let (status, _) = send_json(
        &app,
        Method::POST,
        &format!("/api/users/{}/password", user_id),
        Some(&admin_token),
        Some(json!({ "password": "newpassword456" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let _ = login_with_password(&app, "staff1", "newpassword456").await;

    let (status, no_pin) = send_json(
        &app,
        Method::POST,
        &format!("/api/users/{}/pin", user_id),
        Some(&admin_token),
        Some(json!({ "pin": null })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(no_pin["has_pin"], false);

    // Cannot deactivate self (admin)
    let (_, me) = send_json(&app, Method::GET, "/api/auth/me", Some(&admin_token), None).await;
    let admin_id = me["id"].as_str().unwrap();
    let (status, _) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/users/{}/status", admin_id),
        Some(&admin_token),
        Some(json!({ "is_active": false })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Audit logs recorded the mutations without leaking plaintext password/pin
    let (status, logs) = send_json(
        &app,
        Method::GET,
        "/api/audit-logs?page=1&page_size=20&entity_type=user",
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let dumped = logs.to_string();
    assert!(dumped.contains("user.create"));
    assert!(dumped.contains("user.update"));
    assert!(dumped.contains("user.status"));
    assert!(dumped.contains("user.password"));
    assert!(dumped.contains("user.pin"));
    assert!(!dumped.contains("newpassword456"));
    assert!(!dumped.contains("5555"));
}

#[tokio::test]
async fn settings_update_and_validation_work() {
    let (app, _) = setup_app().await;
    let admin_token = login_with_password(&app, "admin", "admin123").await;

    // Invalid paper width -> 400
    let (status, _) = send_json(
        &app,
        Method::PUT,
        "/api/settings",
        Some(&admin_token),
        Some(json!({
            "store_name": "Cà Phê Thử Nghiệm",
            "vat_percent": 8,
            "receipt_paper_width": "100mm",
            "timezone": "Asia/Ho_Chi_Minh"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Invalid VAT -> 400
    let (status, _) = send_json(
        &app,
        Method::PUT,
        "/api/settings",
        Some(&admin_token),
        Some(json!({
            "store_name": "Cà Phê Thử Nghiệm",
            "vat_percent": 150,
            "receipt_paper_width": "58mm",
            "timezone": "Asia/Ho_Chi_Minh"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Valid update -> 200
    let (status, updated) = send_json(
        &app,
        Method::PUT,
        "/api/settings",
        Some(&admin_token),
        Some(json!({
            "store_name": "Cà Phê Sài Gòn Roastery",
            "address": "45 Lê Lợi, Quận 1, TP.HCM",
            "phone": "0909 888 777",
            "bank_bin": "970436",
            "bank_account_no": "1234 5678 90",
            "bank_account_name": "nguyen minh quan",
            "vat_percent": 8,
            "receipt_paper_width": "58mm",
            "receipt_footer": "Hẹn gặp lại quý khách!",
            "timezone": "Asia/Ho_Chi_Minh"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(updated["store_name"], "Cà Phê Sài Gòn Roastery");
    assert_eq!(updated["bank_account_no"], "1234567890");
    assert_eq!(updated["bank_account_name"], "NGUYEN MINH QUAN");
    assert_eq!(updated["vat_percent"], 8);
    assert_eq!(updated["receipt_paper_width"], "58mm");

    // Audit log recorded settings.update
    let (status, logs) = send_json(
        &app,
        Method::GET,
        "/api/audit-logs?action=settings.update",
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(logs["total"], 1);
}

#[tokio::test]
async fn vietnamese_case_insensitive_search_works_for_users_and_audit_logs() {
    let (app, _) = setup_app().await;
    let admin_token = login_with_password(&app, "admin", "admin123").await;

    // Create users with Vietnamese Đ/đ and diacritics to exercise full Unicode case-folding
    let (status, _) = send_json(
        &app,
        Method::POST,
        "/api/users",
        Some(&admin_token),
        Some(json!({
            "username": "staff_dien",
            "full_name": "Đặng Quốc Điện",
            "role": "cashier",
            "password": "password123",
            "pin": "5555"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);

    let (status, _) = send_json(
        &app,
        Method::POST,
        "/api/users",
        Some(&admin_token),
        Some(json!({
            "username": "staff_dong",
            "full_name": "Đình Đồng",
            "role": "barista",
            "password": "password123",
            "pin": "6666"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);

    let (status, _) = send_json(
        &app,
        Method::PUT,
        "/api/settings",
        Some(&admin_token),
        Some(json!({
            "store_name": "Cà Phê Điện Biên Phủ",
            "vat_percent": 8,
            "receipt_paper_width": "80mm",
            "timezone": "Asia/Ho_Chi_Minh"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    // /api/users: uppercase Vietnamese with tone mark (TC-P0-067)
    let (status, users) = send_json(
        &app,
        Method::GET,
        "/api/users?search=MINH%20QU%E1%BA%A2N",
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let arr = users.as_array().unwrap();
    assert_eq!(arr.len(), 1);
    assert_eq!(arr[0]["username"], "admin");

    // /api/users: lowercase Vietnamese with tone mark & leading/trailing whitespace
    let (status, users) = send_json(
        &app,
        Method::GET,
        "/api/users?search=%20%20nguy%E1%BB%85n%20%20",
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let arr = users.as_array().unwrap();
    assert_eq!(arr.len(), 1);
    assert_eq!(arr[0]["username"], "admin");

    // /api/users: Đ/đ case folding
    let (status, users) = send_json(
        &app,
        Method::GET,
        "/api/users?search=%C4%91i%E1%BB%87n",
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let arr = users.as_array().unwrap();
    assert_eq!(arr.len(), 1);
    assert_eq!(arr[0]["username"], "staff_dien");

    let (status, users) = send_json(
        &app,
        Method::GET,
        "/api/users?search=%C4%90%E1%BA%B6NG",
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let arr = users.as_array().unwrap();
    assert_eq!(arr.len(), 1);
    assert_eq!(arr[0]["username"], "staff_dien");

    // /api/users: combined with role filter
    let (status, users) = send_json(
        &app,
        Method::GET,
        "/api/users?role=cashier&search=MINH%20QU%E1%BA%A2N",
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(users.as_array().unwrap().len(), 0);

    // /api/audit-logs: matches actor user_full_name ("Nguyễn Minh Quản") case-insensitively
    let (status, logs) = send_json(
        &app,
        Method::GET,
        "/api/audit-logs?search=MINH%20QU%E1%BA%A2N",
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let total_admin = logs["total"].as_i64().unwrap();
    assert!(total_admin >= 3);

    // /api/audit-logs: matches details_json for both "Đặng Quốc Điện" and "Cà Phê Điện Biên Phủ"
    let (status, logs) = send_json(
        &app,
        Method::GET,
        "/api/audit-logs?search=%C4%91i%E1%BB%87n",
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(logs["total"], 2);
    let actions: Vec<&str> = logs["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["action"].as_str().unwrap())
        .collect();
    assert!(actions.contains(&"user.create"));
    assert!(actions.contains(&"settings.update"));

    // /api/audit-logs: combined action filter + uppercase Vietnamese search
    let (status, logs) = send_json(
        &app,
        Method::GET,
        "/api/audit-logs?action=settings.update&search=%C4%90I%E1%BB%86N%20BI%C3%8AN",
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(logs["total"], 1);
    assert_eq!(logs["items"][0]["action"], "settings.update");

    // /api/audit-logs: pagination metadata and created_at DESC ordering for Đ/đ search
    let (status, all_d) = send_json(
        &app,
        Method::GET,
        "/api/audit-logs?search=%C4%91&page=1&page_size=100",
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let total_d = all_d["total"].as_i64().unwrap();
    assert!(total_d >= 3);
    let all_items = all_d["items"].as_array().unwrap();
    assert_eq!(all_items.len() as i64, total_d);
    for pair in all_items.windows(2) {
        let t0 = pair[0]["created_at"].as_str().unwrap();
        let t1 = pair[1]["created_at"].as_str().unwrap();
        assert!(t0 >= t1, "expected created_at DESC: {} >= {}", t0, t1);
    }

    let (status, p1) = send_json(
        &app,
        Method::GET,
        "/api/audit-logs?search=%C4%91&page=1&page_size=2",
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(p1["total"], total_d);
    assert_eq!(p1["page"], 1);
    assert_eq!(p1["page_size"], 2);
    assert_eq!(p1["total_pages"], (total_d + 1) / 2);
    assert_eq!(p1["items"].as_array().unwrap().len(), 2);

    let (status, p2) = send_json(
        &app,
        Method::GET,
        "/api/audit-logs?search=%C4%91&page=2&page_size=2",
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(p2["total"], total_d);
    assert_eq!(p2["page"], 2);
    assert_eq!(p2["page_size"], 2);
    assert_eq!(p2["total_pages"], (total_d + 1) / 2);
    assert!(!p2["items"].as_array().unwrap().is_empty());

    let p1_ids: Vec<&str> = p1["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["id"].as_str().unwrap())
        .collect();
    let p2_ids: Vec<&str> = p2["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["id"].as_str().unwrap())
        .collect();
    for id in &p2_ids {
        assert!(!p1_ids.contains(id), "duplicate id across pages: {}", id);
    }

    // /api/audit-logs: non-matching search returns empty list with total_pages = 1
    let (status, empty) = send_json(
        &app,
        Method::GET,
        "/api/audit-logs?search=KHONG_TON_TAI_12345",
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(empty["total"], 0);
    assert_eq!(empty["total_pages"], 1);
    assert_eq!(empty["items"].as_array().unwrap().len(), 0);
}

// ======================================================================
// Phase 1 Integration Tests: Menu, Tables, POS, Split Pay, Cash Ledger,
// Refund reversal, and Dashboard Sales Summary
// ======================================================================

#[tokio::test]
async fn phase1_menu_crud_rbac_and_vietnamese_search_work() {
    let (app, _) = setup_app().await;
    let admin_token = login_with_password(&app, "admin", "admin123").await;
    let cashier_token = login_with_password(&app, "cashier", "cashier123").await;
    let barista_token = login_with_password(&app, "barista", "barista123").await;

    // Seeded POS menu has 5 categories, 15 products, 3 modifier groups
    let (status, menu) = send_json(&app, Method::GET, "/api/menu/pos", Some(&cashier_token), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(menu["categories"].as_array().unwrap().len(), 5);
    assert_eq!(menu["products"].as_array().unwrap().len(), 15);
    assert_eq!(menu["modifier_groups"].as_array().unwrap().len(), 3);

    // Unicode Vietnamese case-insensitive product search
    let (status, found) = send_json(
        &app,
        Method::GET,
        "/api/products?search=%C4%90%C3%80O",
        Some(&cashier_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let items = found.as_array().unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["sku"], "TR01");

    let cat_id = menu["categories"][0]["id"].as_str().unwrap().to_string();

    // Cashier cannot create category/product
    let (status, _) = send_json(
        &app,
        Method::POST,
        "/api/categories",
        Some(&cashier_token),
        Some(json!({ "name": "Test Fail" })),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // Admin creates a product with duplicate SKU -> 409
    let (status, _) = send_json(
        &app,
        Method::POST,
        "/api/products",
        Some(&admin_token),
        Some(json!({
            "category_id": cat_id,
            "sku": "cf01",
            "name": "Trùng SKU",
            "base_price": 30000
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);

    // Admin creates a new product with variants
    let (status, created) = send_json(
        &app,
        Method::POST,
        "/api/products",
        Some(&admin_token),
        Some(json!({
            "category_id": cat_id,
            "sku": "cf99",
            "name": "Cà phê trứng đặc biệt",
            "base_price": 45000,
            "variants": [
                { "name": "Size M", "price_adjustment": 0, "is_default": true },
                { "name": "Size L", "price_adjustment": 10000 }
            ]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let prod_id = created["id"].as_str().unwrap().to_string();
    assert_eq!(created["sku"], "CF99");
    assert_eq!(created["variants"].as_array().unwrap().len(), 2);

    // Barista can toggle out_of_stock quickly, cashier cannot
    let (status, _) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/products/{}/status", prod_id),
        Some(&cashier_token),
        Some(json!({ "status": "out_of_stock" })),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let (status, toggled) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/products/{}/status", prod_id),
        Some(&barista_token),
        Some(json!({ "status": "out_of_stock" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(toggled["status"], "out_of_stock");

    // Cannot order out_of_stock product
    let (status, _) = send_json(
        &app,
        Method::POST,
        "/api/orders",
        Some(&cashier_token),
        Some(json!({
            "channel": "take_away",
            "items": [{ "product_id": prod_id, "quantity": 1 }]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn phase1_tables_transfer_merge_and_split_order_work() {
    let (app, _) = setup_app().await;
    let cashier_token = login_with_password(&app, "cashier", "cashier123").await;

    let (_, zones) = send_json(&app, Method::GET, "/api/zones", Some(&cashier_token), None).await;
    assert_eq!(zones.as_array().unwrap().len(), 3);

    let (_, tables) = send_json(&app, Method::GET, "/api/tables", Some(&cashier_token), None).await;
    let tables_arr = tables.as_array().unwrap();
    assert_eq!(tables_arr.len(), 12);

    let t1 = tables_arr[0]["id"].as_str().unwrap().to_string();
    let t2 = tables_arr[1]["id"].as_str().unwrap().to_string();
    let t3 = tables_arr[2]["id"].as_str().unwrap().to_string();

    let (_, menu) = send_json(&app, Method::GET, "/api/menu/pos", Some(&cashier_token), None).await;
    let products = menu["products"].as_array().unwrap();
    let p_milk = products.iter().find(|p| p["sku"] == "CF02").unwrap();
    let p_milk_id = p_milk["id"].as_str().unwrap();
    let p_tea = products.iter().find(|p| p["sku"] == "TR01").unwrap();
    let p_tea_id = p_tea["id"].as_str().unwrap();

    // Open order on table 1 with 2 milk coffee (35k each) + 1 peach tea (45k)
    let (status, o1) = send_json(
        &app,
        Method::POST,
        "/api/orders",
        Some(&cashier_token),
        Some(json!({
            "channel": "dine_in",
            "table_id": t1,
            "items": [
                { "product_id": p_milk_id, "quantity": 2 },
                { "product_id": p_tea_id, "quantity": 1 }
            ]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{:?}", o1);
    let o1_id = o1["id"].as_str().unwrap().to_string();
    assert_eq!(o1["total_amount"], 115000);
    let milk_item_id = o1["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["product_id"] == p_milk_id)
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();

    // Table 1 is now occupied with active_order_id
    let (_, t1_state) = send_json(&app, Method::GET, &format!("/api/tables/{}", t1), Some(&cashier_token), None).await;
    assert_eq!(t1_state["status"], "occupied");
    assert_eq!(t1_state["active_order_id"], o1_id);
    assert_eq!(t1_state["current_total"], 115000);

    // Split 1 milk coffee from o1 to table 2
    let (status, split_res) = send_json(
        &app,
        Method::POST,
        &format!("/api/orders/{}/split", o1_id),
        Some(&cashier_token),
        Some(json!({
            "target_table_id": t2,
            "items": [{ "order_item_id": milk_item_id, "quantity": 1 }]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{:?}", split_res);
    assert_eq!(split_res["source_order"]["total_amount"], 80000);
    assert_eq!(split_res["new_order"]["total_amount"], 35000);
    let o2_id = split_res["new_order"]["id"].as_str().unwrap().to_string();

    // Transfer table 2 -> table 3
    let (status, transfer_res) = send_json(
        &app,
        Method::POST,
        &format!("/api/tables/{}/transfer", t2),
        Some(&cashier_token),
        Some(json!({ "target_table_id": t3 })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{:?}", transfer_res);
    let (_, t2_after) = send_json(&app, Method::GET, &format!("/api/tables/{}", t2), Some(&cashier_token), None).await;
    let (_, t3_after) = send_json(&app, Method::GET, &format!("/api/tables/{}", t3), Some(&cashier_token), None).await;
    assert_eq!(t2_after["status"], "available");
    assert_eq!(t3_after["status"], "occupied");
    assert_eq!(t3_after["active_order_id"], o2_id);

    // Merge table 3 back into table 1
    let (status, merge_res) = send_json(
        &app,
        Method::POST,
        &format!("/api/tables/{}/merge", t3),
        Some(&cashier_token),
        Some(json!({ "target_table_id": t1 })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{:?}", merge_res);
    assert_eq!(merge_res["order"]["total_amount"], 115000);

    let (_, t3_final) = send_json(&app, Method::GET, &format!("/api/tables/{}", t3), Some(&cashier_token), None).await;
    assert_eq!(t3_final["status"], "available");
}

#[tokio::test]
async fn phase1_pos_split_payment_cash_ledger_refund_and_dashboard_work() {
    let (app, _) = setup_app().await;
    let admin_token = login_with_password(&app, "admin", "admin123").await;
    let cashier_token = login_with_password(&app, "cashier", "cashier123").await;
    let barista_token = login_with_password(&app, "barista", "barista123").await;

    // Enable VAT 10% to verify integer rounding math
    let (status, _) = send_json(
        &app,
        Method::PUT,
        "/api/settings",
        Some(&admin_token),
        Some(json!({
            "store_name": "Cà Phê Mộc — Test",
            "address": "123 Nguyễn Huệ",
            "phone": "0901234567",
            "bank_bin": "970422",
            "bank_account_no": "0901234567",
            "bank_account_name": "NGUYEN MINH QUAN",
            "vat_percent": 10,
            "receipt_paper_width": "80mm",
            "receipt_footer": "Cảm ơn!",
            "timezone": "Asia/Ho_Chi_Minh"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let (_, menu) = send_json(&app, Method::GET, "/api/menu/pos", Some(&cashier_token), None).await;
    let products = menu["products"].as_array().unwrap();
    let cf02 = products.iter().find(|p| p["sku"] == "CF02").unwrap();
    let cf02_id = cf02["id"].as_str().unwrap();
    let size_l_id = cf02["variants"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["name"] == "Size L")
        .unwrap()["id"]
        .as_str()
        .unwrap();
    let topping_group = menu["modifier_groups"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["name"] == "Topping")
        .unwrap();
    let cheese_id = topping_group["options"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["name"] == "Kem cheese")
        .unwrap()["id"]
        .as_str()
        .unwrap();

    // Order 1 (take_away, instant pay cash): 2x (35k + 12k + 12k) = 118,000 subtotal
    // discount fixed 18,000 -> 100,000 -> VAT 10% = 10,000 -> total 110,000
    // Reject mismatched payment amount
    let (status, _) = send_json(
        &app,
        Method::POST,
        "/api/orders",
        Some(&cashier_token),
        Some(json!({
            "channel": "take_away",
            "discount_type": "fixed",
            "discount_value": 18000,
            "items": [{
                "product_id": cf02_id,
                "variant_id": size_l_id,
                "modifier_option_ids": [cheese_id],
                "quantity": 2
            }],
            "payments": [{ "method": "cash", "amount": 100000, "cash_received": 100000 }]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Reject insufficient cash_received
    let (status, _) = send_json(
        &app,
        Method::POST,
        "/api/orders",
        Some(&cashier_token),
        Some(json!({
            "channel": "take_away",
            "discount_type": "fixed",
            "discount_value": 18000,
            "items": [{
                "product_id": cf02_id,
                "variant_id": size_l_id,
                "modifier_option_ids": [cheese_id],
                "quantity": 2
            }],
            "payments": [{ "method": "cash", "amount": 110000, "cash_received": 100000 }]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Pay Order 1 with 200,000 cash -> change 90,000, running balance 110,000
    let (status, o1) = send_json(
        &app,
        Method::POST,
        "/api/orders",
        Some(&cashier_token),
        Some(json!({
            "channel": "take_away",
            "discount_type": "fixed",
            "discount_value": 18000,
            "items": [{
                "product_id": cf02_id,
                "variant_id": size_l_id,
                "modifier_option_ids": [cheese_id],
                "quantity": 2
            }],
            "payments": [{ "method": "cash", "amount": 110000, "cash_received": 200000 }]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{:?}", o1);
    let inv1 = o1["invoice_number"].as_str().unwrap().to_string();
    assert!(inv1.starts_with("HD-") && inv1.ends_with("-0001"), "unexpected invoice: {}", inv1);
    assert_eq!(o1["subtotal"], 118000);
    assert_eq!(o1["discount_amount"], 18000);
    assert_eq!(o1["vat_amount"], 10000);
    assert_eq!(o1["total_amount"], 110000);
    assert_eq!(o1["payments"][0]["change_given"], 90000);
    assert_eq!(o1["cash_ledger_entries"][0]["running_balance"], 110000);

    // Order 2 (dine_in draft -> split payment: 60k cash + 28k bank_transfer)
    // 1x Trà đào cam sả (45k) + 1x Croissant (35k) = 80,000 -> VAT 10% = 8,000 -> total 88,000
    let (_, tables) = send_json(&app, Method::GET, "/api/tables", Some(&cashier_token), None).await;
    let table_id = tables[0]["id"].as_str().unwrap().to_string();
    let tr01_id = products.iter().find(|p| p["sku"] == "TR01").unwrap()["id"].as_str().unwrap();
    let bk01_id = products.iter().find(|p| p["sku"] == "BK01").unwrap()["id"].as_str().unwrap();

    let (status, o2) = send_json(
        &app,
        Method::POST,
        "/api/orders",
        Some(&cashier_token),
        Some(json!({
            "channel": "dine_in",
            "table_id": table_id,
            "items": [
                { "product_id": tr01_id, "quantity": 1 },
                { "product_id": bk01_id, "quantity": 1 }
            ]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let o2_id = o2["id"].as_str().unwrap().to_string();
    let inv2 = o2["invoice_number"].as_str().unwrap().to_string();
    assert!(inv2.ends_with("-0002"), "expected sequential 0002, got {}", inv2);
    assert_eq!(o2["total_amount"], 88000);

    let (status, paid_o2) = send_json(
        &app,
        Method::POST,
        &format!("/api/orders/{}/pay", o2_id),
        Some(&cashier_token),
        Some(json!({
            "payments": [
                { "method": "cash", "amount": 60000, "cash_received": 100000 },
                { "method": "bank_transfer", "amount": 28000, "reference_code": "VIETQR-TEST" }
            ]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{:?}", paid_o2);
    assert_eq!(paid_o2["status"], "paid");
    // Only cash leg enters cash_ledger: running balance = 110,000 + 60,000 = 170,000
    assert_eq!(paid_o2["cash_ledger_entries"].as_array().unwrap().len(), 1);
    assert_eq!(paid_o2["cash_ledger_entries"][0]["cash_due"], 60000);
    assert_eq!(paid_o2["cash_ledger_entries"][0]["cash_received"], 100000);
    assert_eq!(paid_o2["cash_ledger_entries"][0]["change_given"], 40000);
    assert_eq!(paid_o2["cash_ledger_entries"][0]["running_balance"], 170000);

    // Table automatically released after payment
    let (_, table_after) = send_json(&app, Method::GET, &format!("/api/tables/{}", table_id), Some(&cashier_token), None).await;
    assert_eq!(table_after["status"], "available");

    // Cashier CANNOT refund a paid order (403)
    let (status, _) = send_json(
        &app,
        Method::POST,
        &format!("/api/orders/{}/refund", o2_id),
        Some(&cashier_token),
        Some(json!({ "reason": "Khách đổi ý" })),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // Manager/Admin refunds Order 2 with mandatory reason -> reverses ONLY cash leg (-60,000 -> balance 110,000)
    let (status, _) = send_json(
        &app,
        Method::POST,
        &format!("/api/orders/{}/refund", o2_id),
        Some(&admin_token),
        Some(json!({ "reason": "   " })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (status, refunded) = send_json(
        &app,
        Method::POST,
        &format!("/api/orders/{}/refund", o2_id),
        Some(&admin_token),
        Some(json!({ "reason": "Khách báo nhầm món" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{:?}", refunded);
    assert_eq!(refunded["status"], "refunded");

    // Barista cannot read cash ledger (403)
    let (status, _) = send_json(&app, Method::GET, "/api/cash-ledger", Some(&barista_token), None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // Cash ledger summary reconciles accurately: +110,000 + 60,000 - 60,000 = 110,000
    let (status, ledger) = send_json(&app, Method::GET, "/api/cash-ledger", Some(&cashier_token), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(ledger["total"], 3);
    assert_eq!(ledger["total_cash_in"], 170000);
    assert_eq!(ledger["total_cash_refund"], 60000);
    assert_eq!(ledger["current_balance"], 110000);
    assert_eq!(ledger["items"][0]["entry_type"], "refund_cash");
    assert_eq!(ledger["items"][0]["net_cash_delta"], -60000);
    assert_eq!(ledger["items"][0]["running_balance"], 110000);

    // Sales summary counts only paid Order 1 (110,000), not refunded Order 2
    let (status, summary) = send_json(&app, Method::GET, "/api/dashboard/sales-summary", Some(&admin_token), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(summary["today_revenue"], 110000);
    assert_eq!(summary["paid_orders_count"], 1);
    assert_eq!(summary["average_order_value"], 110000);
    assert_eq!(summary["current_cash_balance"], 110000);
    assert_eq!(summary["revenue_last_7_days"].as_array().unwrap().len(), 7);
    assert_eq!(summary["top_products"][0]["product_name"], "Cà phê sữa đá");

    // Overview retains Phase 0 fields + adds Phase 1 metrics
    let (status, overview) = send_json(&app, Method::GET, "/api/dashboard/overview", Some(&admin_token), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(overview["total_users"], 4);
    assert_eq!(overview["today_revenue"], 110000);
    assert_eq!(overview["paid_orders_today"], 1);
    assert_eq!(overview["active_products_count"], 15);
    assert_eq!(overview["current_cash_balance"], 110000);

    // Audit log captured order.refund
    let (status, logs) = send_json(
        &app,
        Method::GET,
        "/api/audit-logs?action=order.refund",
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(logs["total"], 1);
}

#[tokio::test]
async fn phase1_concurrent_cash_orders_on_sqlite_file_succeed_atomically() {
    struct TempSqliteGuard(String);
    impl Drop for TempSqliteGuard {
        fn drop(&mut self) {
            for suffix in ["", "-wal", "-shm"] {
                let _ = std::fs::remove_file(format!("{}{}", self.0, suffix));
            }
        }
    }

    let db_path = format!("/tmp/cafe_concurrency_test_{}.db", uuid::Uuid::new_v4());
    let guard = TempSqliteGuard(db_path.clone());

    let mut cfg = Config::for_test();
    cfg.database_url = format!("sqlite://{}?mode=rwc", db_path);

    let db = DbPool::connect(&cfg.database_url).await.unwrap();
    db.run_migrations().await.unwrap();
    db.seed_demo_data_if_empty(&cfg.store_timezone)
        .await
        .unwrap();
    let app = create_router(db.clone(), cfg);

    let cashier_token = login_with_password(&app, "cashier", "cashier123").await;
    let (status, menu) =
        send_json(&app, Method::GET, "/api/menu/pos", Some(&cashier_token), None).await;
    assert_eq!(status, StatusCode::OK);
    let cf02 = menu["products"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["sku"] == "CF02")
        .unwrap();
    let cf02_id = cf02["id"].as_str().unwrap().to_string();
    let unit_price = cf02["base_price"].as_i64().unwrap();
    assert_eq!(unit_price, 35_000);

    const CONCURRENT_ORDERS: usize = 8;
    let barrier = std::sync::Arc::new(tokio::sync::Barrier::new(CONCURRENT_ORDERS));
    let mut handles = Vec::with_capacity(CONCURRENT_ORDERS);

    for _ in 0..CONCURRENT_ORDERS {
        let app_clone = app.clone();
        let token_clone = cashier_token.clone();
        let prod_id = cf02_id.clone();
        let b = barrier.clone();
        handles.push(tokio::spawn(async move {
            b.wait().await;
            send_json(
                &app_clone,
                Method::POST,
                "/api/orders",
                Some(&token_clone),
                Some(json!({
                    "channel": "take_away",
                    "items": [{ "product_id": prod_id, "quantity": 1 }],
                    "payments": [{
                        "method": "cash",
                        "amount": unit_price,
                        "cash_received": 50_000
                    }]
                })),
            )
            .await
        }));
    }

    let mut invoice_numbers = Vec::with_capacity(CONCURRENT_ORDERS);
    for handle in handles {
        let (status, body) = handle.await.unwrap();
        assert_eq!(
            status,
            StatusCode::CREATED,
            "concurrent POST /api/orders failed: {:?}",
            body
        );
        assert_eq!(body["total_amount"], unit_price);
        invoice_numbers.push(body["invoice_number"].as_str().unwrap().to_string());
    }

    invoice_numbers.sort();
    let prefix = &invoice_numbers[0][..invoice_numbers[0].len() - 4];
    for (idx, inv) in invoice_numbers.iter().enumerate() {
        let expected = format!("{}{:04}", prefix, idx + 1);
        assert_eq!(
            inv, &expected,
            "expected sequential unique invoice_number {}, got {:?}",
            expected, invoice_numbers
        );
    }

    let (status, ledger) = send_json(
        &app,
        Method::GET,
        "/api/cash-ledger?page=1&page_size=20",
        Some(&cashier_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let expected_total = unit_price * CONCURRENT_ORDERS as i64;
    assert_eq!(ledger["total"], CONCURRENT_ORDERS as i64);
    assert_eq!(ledger["total_cash_in"], expected_total);
    assert_eq!(ledger["current_balance"], expected_total);

    let mut items = ledger["items"].as_array().unwrap().clone();
    assert_eq!(items.len(), CONCURRENT_ORDERS);
    items.reverse(); // API returns newest first (DESC)
    for (idx, entry) in items.iter().enumerate() {
        assert_eq!(entry["net_cash_delta"], unit_price);
        assert_eq!(entry["running_balance"], unit_price * (idx as i64 + 1));
    }

    drop(app);
    drop(db);
    drop(guard);
}

#[tokio::test]
async fn phase2_kds_queue_status_rbac_and_sse_work() {
    let (app, _db) = setup_app().await;
    let admin_token = login_with_password(&app, "admin", "admin123").await;
    let cashier_token = login_with_password(&app, "cashier", "cashier123").await;
    let barista_token = login_with_password(&app, "barista", "barista123").await;

    // SSE requires auth
    let (status, _) = send_json(&app, Method::GET, "/api/kds/stream", None, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // Connect SSE using ?token= query param (EventSource browser flow)
    let sse_req = Request::builder()
        .method(Method::GET)
        .uri(format!("/api/kds/stream?token={}", barista_token))
        .body(Body::empty())
        .unwrap();
    let sse_res = app.clone().oneshot(sse_req).await.unwrap();
    assert_eq!(sse_res.status(), StatusCode::OK);
    let content_type = sse_res
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    assert!(
        content_type.contains("text/event-stream"),
        "expected text/event-stream, got {}",
        content_type
    );
    let mut sse_body = sse_res.into_body();
    let first_chunk = tokio::time::timeout(std::time::Duration::from_secs(2), sse_body.frame())
        .await
        .expect("timed out waiting for SSE connected event")
        .unwrap()
        .unwrap()
        .into_data()
        .unwrap();
    let first_text = String::from_utf8_lossy(&first_chunk);
    assert!(
        first_text.contains("event: connected"),
        "expected connected event, got: {}",
        first_text
    );

    // Pick 2 products from POS menu
    let (status, menu) = send_json(&app, Method::GET, "/api/menu/pos", Some(&cashier_token), None).await;
    assert_eq!(status, StatusCode::OK);
    let products = menu["products"].as_array().unwrap();
    let p1 = products[0]["id"].as_str().unwrap().to_string();
    let p2 = products[1]["id"].as_str().unwrap().to_string();

    // Create Order 1 (2 items) and Order 2 (1 item)
    let (status, order1) = send_json(
        &app,
        Method::POST,
        "/api/orders",
        Some(&cashier_token),
        Some(json!({
            "channel": "take_away",
            "notes": "Ít ngọt",
            "items": [
                { "product_id": p1, "quantity": 2 },
                { "product_id": p2, "quantity": 1 }
            ],
            "payments": []
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "order1 failed: {:?}", order1);
    let order1_id = order1["id"].as_str().unwrap().to_string();
    let item1_id = order1["items"][0]["id"].as_str().unwrap().to_string();

    let (status, order2) = send_json(
        &app,
        Method::POST,
        "/api/orders",
        Some(&cashier_token),
        Some(json!({
            "channel": "take_away",
            "items": [{ "product_id": p1, "quantity": 1 }],
            "payments": []
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let order2_id = order2["id"].as_str().unwrap().to_string();

    // Verify SSE emitted order.created
    let mut collected_events = String::new();
    for _ in 0..4 {
        if let Ok(Some(Ok(frame))) =
            tokio::time::timeout(std::time::Duration::from_millis(500), sse_body.frame()).await
        {
            if let Ok(data) = frame.into_data() {
                collected_events.push_str(&String::from_utf8_lossy(&data));
            }
        }
    }
    assert!(
        collected_events.contains("event: order.created"),
        "expected order.created SSE event, got: {}",
        collected_events
    );

    // KDS queue FIFO: order1 before order2
    let (status, queue) = send_json(
        &app,
        Method::GET,
        "/api/kds/queue?status=active",
        Some(&barista_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let q_arr = queue.as_array().unwrap();
    assert_eq!(q_arr.len(), 2);
    assert_eq!(q_arr[0]["id"], order1_id);
    assert_eq!(q_arr[1]["id"], order2_id);

    // Cashier RBAC: cannot set preparing (403) or mark pending->served (400)
    let (status, _) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/kds/items/{}/status", item1_id),
        Some(&cashier_token),
        Some(json!({ "kitchen_status": "preparing" })),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let (status, _) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/kds/items/{}/status", item1_id),
        Some(&cashier_token),
        Some(json!({ "kitchen_status": "served" })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Barista advances item1: pending -> preparing -> ready
    let (status, card) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/kds/items/{}/status", item1_id),
        Some(&barista_token),
        Some(json!({ "kitchen_status": "preparing" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(card["items"][0]["kitchen_status"], "preparing");
    assert!(card["items"][0]["kitchen_updated_at"].is_string());

    let (status, card) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/kds/items/{}/status", item1_id),
        Some(&barista_token),
        Some(json!({ "kitchen_status": "ready" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(card["items"][0]["kitchen_status"], "ready");

    // Cashier CAN mark ready -> served
    let (status, card) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/kds/items/{}/status", item1_id),
        Some(&cashier_token),
        Some(json!({ "kitchen_status": "served" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(card["items"][0]["kitchen_status"], "served");

    // Cashier cannot bulk-serve order1 while item2 is still pending
    let (status, _) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/kds/orders/{}/status", order1_id),
        Some(&cashier_token),
        Some(json!({ "kitchen_status": "served" })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Barista marks whole order1 served -> moves to completed
    let (status, card) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/kds/orders/{}/status", order1_id),
        Some(&barista_token),
        Some(json!({ "kitchen_status": "served" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(card["overall_status"], "served");

    let (status, active_after) = send_json(
        &app,
        Method::GET,
        "/api/kds/queue?status=active",
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(active_after.as_array().unwrap().len(), 1);
    assert_eq!(active_after[0]["id"], order2_id);

    let (status, completed_after) = send_json(
        &app,
        Method::GET,
        "/api/kds/queue?status=completed",
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(completed_after.as_array().unwrap().len(), 1);
    assert_eq!(completed_after[0]["id"], order1_id);

    // Barista 86s a product -> SSE product.status_changed
    let (status, _) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/products/{}/status", p2),
        Some(&barista_token),
        Some(json!({ "status": "out_of_stock" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let mut status_events = String::new();
    for _ in 0..8 {
        if let Ok(Some(Ok(frame))) =
            tokio::time::timeout(std::time::Duration::from_millis(300), sse_body.frame()).await
        {
            if let Ok(data) = frame.into_data() {
                status_events.push_str(&String::from_utf8_lossy(&data));
                if status_events.contains("event: product.status_changed") {
                    break;
                }
            }
        }
    }
    assert!(
        status_events.contains("event: product.status_changed"),
        "expected product.status_changed SSE event, got: {}",
        status_events
    );
}

#[tokio::test]
async fn phase2_shift_full_lifecycle_denominations_and_pin_handover_work() {
    let (app, _db) = setup_app().await;
    let admin_token = login_with_password(&app, "admin", "admin123").await;
    let manager_token = login_with_password(&app, "manager", "manager123").await;
    let cashier_token = login_with_password(&app, "cashier", "cashier123").await;
    let barista_token = login_with_password(&app, "barista", "barista123").await;

    // Barista blocked from shift endpoints
    let (status, _) = send_json(&app, Method::GET, "/api/shifts/current", Some(&barista_token), None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = send_json(
        &app,
        Method::POST,
        "/api/shifts/open",
        Some(&barista_token),
        Some(json!({ "opening_float": 500_000 })),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // Get a product for test orders
    let (status, menu) = send_json(&app, Method::GET, "/api/menu/pos", Some(&cashier_token), None).await;
    assert_eq!(status, StatusCode::OK);
    let prod = &menu["products"][0];
    let prod_id = prod["id"].as_str().unwrap().to_string();
    let base_price = prod["base_price"].as_i64().unwrap();
    let default_variant_adj = prod["variants"]
        .as_array()
        .and_then(|arr| arr.iter().find(|v| v["is_default"] == true).or_else(|| arr.first()))
        .and_then(|v| v["price_adjustment"].as_i64())
        .unwrap_or(0);
    let unit_price = base_price + default_variant_adj;

    // Backward compat: paying without any open shift still succeeds with shift_id = null
    let (status, pre_shift_order) = send_json(
        &app,
        Method::POST,
        "/api/orders",
        Some(&cashier_token),
        Some(json!({
            "channel": "take_away",
            "items": [{ "product_id": prod_id, "quantity": 1 }],
            "payments": [{ "method": "cash", "amount": unit_price, "cash_received": unit_price }]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert!(pre_shift_order["payments"][0]["shift_id"].is_null());
    assert!(pre_shift_order["cash_ledger_entries"][0]["shift_id"].is_null());

    // Open Shift 1
    let (status, shift1) = send_json(
        &app,
        Method::POST,
        "/api/shifts/open",
        Some(&cashier_token),
        Some(json!({ "opening_float": 1_000_000, "opening_note": "Mở ca sáng" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "open shift failed: {:?}", shift1);
    let shift1_id = shift1["id"].as_str().unwrap().to_string();
    assert!(shift1["shift_code"].as_str().unwrap().ends_with("-01"));

    // Duplicate open shift -> 409 Conflict
    let (status, _) = send_json(
        &app,
        Method::POST,
        "/api/shifts/open",
        Some(&manager_token),
        Some(json!({ "opening_float": 500_000 })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);

    // Order A: Cash sale (2 units) -> auto-linked to shift1
    let order_a_total = unit_price * 2;
    let (status, order_a) = send_json(
        &app,
        Method::POST,
        "/api/orders",
        Some(&cashier_token),
        Some(json!({
            "channel": "take_away",
            "items": [{ "product_id": prod_id, "quantity": 2 }],
            "payments": [{ "method": "cash", "amount": order_a_total, "cash_received": order_a_total + 10_000 }]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let order_a_id = order_a["id"].as_str().unwrap().to_string();
    assert_eq!(order_a["payments"][0]["shift_id"], shift1_id);
    assert_eq!(order_a["cash_ledger_entries"][0]["shift_id"], shift1_id);

    // Order B: Split payment (20k cash + remainder bank_transfer)
    let order_b_total = unit_price * 2;
    let split_cash = 20_000_i64;
    let split_bank = order_b_total - split_cash;
    let (status, order_b) = send_json(
        &app,
        Method::POST,
        "/api/orders",
        Some(&cashier_token),
        Some(json!({
            "channel": "take_away",
            "items": [{ "product_id": prod_id, "quantity": 2 }],
            "payments": [
                { "method": "cash", "amount": split_cash, "cash_received": 50_000 },
                { "method": "bank_transfer", "amount": split_bank, "reference_code": "VQR123" }
            ]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(order_b["payments"][0]["shift_id"], shift1_id);
    assert_eq!(order_b["payments"][1]["shift_id"], shift1_id);

    // Order C: Draft order then pay via POST /pay (card)
    let (status, order_c_draft) = send_json(
        &app,
        Method::POST,
        "/api/orders",
        Some(&cashier_token),
        Some(json!({
            "channel": "take_away",
            "items": [{ "product_id": prod_id, "quantity": 1 }],
            "payments": []
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let order_c_id = order_c_draft["id"].as_str().unwrap().to_string();
    let (status, order_c) = send_json(
        &app,
        Method::POST,
        &format!("/api/orders/{}/pay", order_c_id),
        Some(&cashier_token),
        Some(json!({
            "payments": [{ "method": "card", "amount": unit_price }]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(order_c["payments"][0]["shift_id"], shift1_id);

    // Refund Order A -> refund_cash linked to shift1
    let (status, refunded_a) = send_json(
        &app,
        Method::POST,
        &format!("/api/orders/{}/refund", order_a_id),
        Some(&manager_token),
        Some(json!({ "reason": "Khách đổi ý" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let refund_entry = refunded_a["cash_ledger_entries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["entry_type"] == "refund_cash")
        .unwrap();
    assert_eq!(refund_entry["shift_id"], shift1_id);

    // Cash movements: cash_in 50k, cash_out 30k (with manager PIN 2222), cash_drop 200k
    let (status, _) = send_json(
        &app,
        Method::POST,
        "/api/shifts/current/movements",
        Some(&cashier_token),
        Some(json!({ "movement_type": "cash_in", "amount": 50_000, "reason": "Bổ sung tiền lẻ" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);

    let (status, mov_out) = send_json(
        &app,
        Method::POST,
        "/api/shifts/current/movements",
        Some(&cashier_token),
        Some(json!({
            "movement_type": "cash_out",
            "amount": 30_000,
            "reason": "Mua đá viên",
            "approved_by_pin": "2222"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert!(mov_out["movement"]["approved_by"].is_string());

    let (status, _) = send_json(
        &app,
        Method::POST,
        "/api/shifts/current/movements",
        Some(&cashier_token),
        Some(json!({ "movement_type": "cash_drop", "amount": 200_000, "reason": "Nộp két tổng giữa ca" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);

    // Check live formula in GET /api/shifts/current
    let expected_cash = 1_000_000 + (order_a_total + split_cash) - order_a_total + 50_000 - 30_000 - 200_000;
    assert_eq!(expected_cash, 840_000);
    let (status, current) = send_json(&app, Method::GET, "/api/shifts/current", Some(&cashier_token), None).await;
    assert_eq!(status, StatusCode::OK);
    let active = &current["active_shift"];
    assert_eq!(active["expected_cash"], expected_cash);
    assert_eq!(active["total_cash_sales"], order_a_total + split_cash);
    assert_eq!(active["total_cash_refunds"], order_a_total);
    assert_eq!(active["total_bank_transfer"], split_bank);
    assert_eq!(active["total_card_sales"], unit_price);
    assert_eq!(active["total_cash_in"], 50_000);
    assert_eq!(active["total_cash_out"], 30_000);
    assert_eq!(active["total_cash_drop"], 200_000);
    assert_eq!(active["total_orders_count"], 3);
    assert_eq!(active["cash_ledger_entries"].as_array().unwrap().len(), 3);
    assert_eq!(active["cash_movements"].as_array().unwrap().len(), 3);

    // Close validations
    // 1) invalid denom key
    let (status, _) = send_json(
        &app,
        Method::POST,
        "/api/shifts/current/close",
        Some(&cashier_token),
        Some(json!({
            "denominations": { "3000": 1 },
            "cash_dropped_to_safe": 3000,
            "next_shift_float": 0
        })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // 2) denom sum != explicit actual_cash
    let (status, _) = send_json(
        &app,
        Method::POST,
        "/api/shifts/current/close",
        Some(&cashier_token),
        Some(json!({
            "denominations": { "500000": 1, "200000": 1, "100000": 1, "50000": 1 },
            "actual_cash": 840_000,
            "cash_dropped_to_safe": 40_000,
            "next_shift_float": 800_000
        })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // 3) variance != 0 without variance_reason
    let (status, _) = send_json(
        &app,
        Method::POST,
        "/api/shifts/current/close",
        Some(&cashier_token),
        Some(json!({
            "denominations": { "500000": 1, "200000": 1, "100000": 1, "50000": 1 },
            "cash_dropped_to_safe": 50_000,
            "next_shift_float": 800_000
        })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // 4) cash_dropped_to_safe + next_shift_float != actual_cash
    let (status, _) = send_json(
        &app,
        Method::POST,
        "/api/shifts/current/close",
        Some(&cashier_token),
        Some(json!({
            "denominations": { "500000": 1, "200000": 1, "100000": 1, "50000": 1 },
            "variance_reason": "Thừa lẻ",
            "cash_dropped_to_safe": 100_000,
            "next_shift_float": 700_000
        })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // 5) wrong PIN -> 400 (NOT 401)
    let (status, _) = send_json(
        &app,
        Method::POST,
        "/api/shifts/current/close",
        Some(&cashier_token),
        Some(json!({
            "denominations": { "500000": 1, "200000": 1, "100000": 1, "50000": 1 },
            "variance_reason": "Thừa lẻ",
            "cash_dropped_to_safe": 50_000,
            "next_shift_float": 800_000,
            "handover_to_pin": "9999"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // 6) barista PIN -> 403
    let (status, _) = send_json(
        &app,
        Method::POST,
        "/api/shifts/current/close",
        Some(&cashier_token),
        Some(json!({
            "denominations": { "500000": 1, "200000": 1, "100000": 1, "50000": 1 },
            "variance_reason": "Thừa lẻ",
            "cash_dropped_to_safe": 50_000,
            "next_shift_float": 800_000,
            "handover_to_pin": "4444"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // Successful close with +10k surplus and manager PIN 2222
    let (status, closed) = send_json(
        &app,
        Method::POST,
        "/api/shifts/current/close",
        Some(&cashier_token),
        Some(json!({
            "denominations": { "500000": 1, "200000": 1, "100000": 1, "50000": 1 },
            "actual_cash": 850_000,
            "variance_reason": "Khách để lại tiền lẻ thừa",
            "cash_dropped_to_safe": 50_000,
            "next_shift_float": 800_000,
            "handover_to_pin": "2222",
            "closing_note": "Bàn giao ca sáng sang ca chiều"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "close shift failed: {:?}", closed);
    assert_eq!(closed["status"], "closed");
    assert_eq!(closed["expected_cash"], 840_000);
    assert_eq!(closed["actual_cash"], 850_000);
    assert_eq!(closed["cash_variance"], 10_000);
    assert_eq!(closed["cash_dropped_to_safe"], 50_000);
    assert_eq!(closed["next_shift_float"], 800_000);
    assert!(closed["handover_to_user_id"].is_string());
    assert!(closed["handover_verified_at"].is_string());
    assert_eq!(closed["denominations"]["500000"], 1);

    // Confirm plaintext PIN is NEVER logged in audit_logs
    let (status, audits) = send_json(
        &app,
        Method::GET,
        "/api/audit-logs?page=1&page_size=50",
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let audit_str = audits.to_string();
    assert!(!audit_str.contains("\"2222\""), "plaintext PIN leaked into audit_logs!");
    assert!(audit_str.contains("shift.open"));
    assert!(audit_str.contains("shift.cash_movement"));
    assert!(audit_str.contains("shift.close"));

    // Next shift suggests 800_000 and links previous_shift_id
    let (status, cur_after) = send_json(&app, Method::GET, "/api/shifts/current", Some(&cashier_token), None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(cur_after["active_shift"].is_null());
    assert_eq!(cur_after["suggested_opening_float"], 800_000);

    let (status, shift2) = send_json(
        &app,
        Method::POST,
        "/api/shifts/open",
        Some(&manager_token),
        Some(json!({ "opening_float": 800_000 })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert!(shift2["shift_code"].as_str().unwrap().ends_with("-02"));
    assert_eq!(shift2["previous_shift_id"], shift1_id);

    // List & detail endpoints
    let (status, list) = send_json(&app, Method::GET, "/api/shifts?page=1&page_size=10", Some(&admin_token), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(list["total"], 2);

    let (status, zreport) = send_json(
        &app,
        Method::GET,
        &format!("/api/shifts/{}", shift1_id),
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(zreport["cash_ledger_entries"].as_array().unwrap().len(), 3);
    assert_eq!(zreport["cash_movements"].as_array().unwrap().len(), 3);
}

#[tokio::test]
async fn phase3_suppliers_po_wac_and_payables_work() {
    let (app, _db) = setup_app().await;
    let admin_token = login_with_password(&app, "admin", "admin123").await;
    let manager_token = login_with_password(&app, "manager", "manager123").await;
    let cashier_token = login_with_password(&app, "cashier", "cashier123").await;
    let barista_token = login_with_password(&app, "barista", "barista123").await;

    // RBAC: cashier & barista cannot access suppliers or purchase orders
    for tok in [&cashier_token, &barista_token] {
        let (st, _) = send_json(&app, Method::GET, "/api/suppliers", Some(tok), None).await;
        assert_eq!(st, StatusCode::FORBIDDEN);
        let (st, _) = send_json(&app, Method::GET, "/api/purchase-orders", Some(tok), None).await;
        assert_eq!(st, StatusCode::FORBIDDEN);
        let (st, _) = send_json(
            &app,
            Method::POST,
            "/api/ingredients",
            Some(tok),
            Some(json!({
                "sku": "NL-RBAC",
                "name": "RBAC Check",
                "base_unit": "g",
                "purchase_unit": "kg",
                "conversion_factor": 1000.0
            })),
        )
        .await;
        assert_eq!(st, StatusCode::FORBIDDEN);
        let (st, _) = send_json(&app, Method::GET, "/api/recipes/cost-analysis", Some(tok), None).await;
        assert_eq!(st, StatusCode::FORBIDDEN);
    }

    // RBAC: cashier & barista CAN read ingredients & low stock alerts
    let (st, ings) = send_json(&app, Method::GET, "/api/ingredients", Some(&barista_token), None).await;
    assert_eq!(st, StatusCode::OK);
    assert!(ings.as_array().unwrap().len() >= 12);
    let (st, _) = send_json(&app, Method::GET, "/api/inventory/alerts", Some(&cashier_token), None).await;
    assert_eq!(st, StatusCode::OK);

    // Create supplier & test supplier_ingredients price list
    let (st, sup) = send_json(
        &app,
        Method::POST,
        "/api/suppliers",
        Some(&admin_token),
        Some(json!({
            "code": "NCC-TEST",
            "name": "Nhà Cung Cấp Rang Xay Test",
            "contact_name": "Anh Test",
            "phone": "0988777666",
            "bank_bin": "970422",
            "bank_account_no": "1234567890",
            "bank_account_name": "NCC TEST",
            "payment_term_days": 10
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED, "create supplier failed: {:?}", sup);
    let sup_id = sup["id"].as_str().unwrap().to_string();

    // Duplicate supplier code -> 409
    let (st, _) = send_json(
        &app,
        Method::POST,
        "/api/suppliers",
        Some(&admin_token),
        Some(json!({ "code": "ncc-test", "name": "Trùng mã" })),
    )
    .await;
    assert_eq!(st, StatusCode::CONFLICT);

    // Create fresh ingredient: 1000g @ 200 VND/g (200_000 VND/kg)
    let (st, ing) = send_json(
        &app,
        Method::POST,
        "/api/ingredients",
        Some(&manager_token),
        Some(json!({
            "sku": "NL-WAC-TEST",
            "name": "Hạt Test WAC",
            "category": "Cà phê",
            "base_unit": "g",
            "purchase_unit": "kg",
            "conversion_factor": 1000.0,
            "current_stock": 1000.0,
            "min_stock": 500.0,
            "weighted_avg_cost": 200.0,
            "last_purchase_price": 200000
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let ing_id = ing["id"].as_str().unwrap().to_string();

    // Update supplier ingredients price list
    let (st, sup_detail) = send_json(
        &app,
        Method::PUT,
        &format!("/api/suppliers/{}/ingredients", sup_id),
        Some(&admin_token),
        Some(json!({
            "items": [{
                "ingredient_id": ing_id,
                "last_unit_price": 200000,
                "lead_time_days": 2,
                "notes": "Giao sáng"
            }]
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(sup_detail["ingredients"].as_array().unwrap().len(), 1);

    // Create PO: 1 kg @ 320,000 VND/kg -> incoming 1000g @ 320 VND/g
    // Expected WAC = (1000*200 + 1000*320) / 2000 = 260.0 VND/g
    let (st, po) = send_json(
        &app,
        Method::POST,
        "/api/purchase-orders",
        Some(&manager_token),
        Some(json!({
            "supplier_id": sup_id,
            "discount_amount": 0,
            "vat_amount": 0,
            "notes": "Nhập lô test WAC",
            "items": [{
                "ingredient_id": ing_id,
                "quantity_in_purchase_unit": 1.0,
                "unit_price": 320000,
                "batch_number": "LOT-001",
                "expiry_date": "2026-12-31"
            }]
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED, "create po failed: {:?}", po);
    assert!(po["po_number"].as_str().unwrap().starts_with("PN-"));
    assert_eq!(po["status"], "draft");
    assert_eq!(po["total_amount"], 320_000);
    let po_id = po["id"].as_str().unwrap().to_string();

    // Receive PO -> stock 2000g, WAC 260.0, payment_status unpaid, due_date set
    let (st, received) = send_json(
        &app,
        Method::POST,
        &format!("/api/purchase-orders/{}/receive", po_id),
        Some(&admin_token),
        Some(json!({})),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "receive po failed: {:?}", received);
    assert_eq!(received["status"], "received");
    assert_eq!(received["payment_status"], "unpaid");
    assert!(received["due_date"].is_string());

    let (st, ing_after) = send_json(
        &app,
        Method::GET,
        &format!("/api/ingredients/{}", ing_id),
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert!((ing_after["current_stock"].as_f64().unwrap() - 2000.0).abs() < 1e-6);
    assert!((ing_after["weighted_avg_cost"].as_f64().unwrap() - 260.0).abs() < 1e-4);
    assert_eq!(ing_after["last_purchase_price"], 320_000);

    // Double receive rejected -> 400
    let (st, _) = send_json(
        &app,
        Method::POST,
        &format!("/api/purchase-orders/{}/receive", po_id),
        Some(&admin_token),
        Some(json!({})),
    )
    .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);

    // Overpayment rejected -> 400
    let (st, _) = send_json(
        &app,
        Method::POST,
        &format!("/api/purchase-orders/{}/payments", po_id),
        Some(&admin_token),
        Some(json!({
            "amount": 320_001,
            "payment_method": "bank_transfer",
            "fund_source": "bank_account"
        })),
    )
    .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);

    // Partial payment 120,000 -> status partial, remaining 200,000
    let (st, po_p1) = send_json(
        &app,
        Method::POST,
        &format!("/api/purchase-orders/{}/payments", po_id),
        Some(&admin_token),
        Some(json!({
            "amount": 120_000,
            "payment_method": "cash",
            "fund_source": "main_cash",
            "note": "Trả đợt 1"
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(po_p1["paid_amount"], 120_000);
    assert_eq!(po_p1["payment_status"], "partial");
    assert_eq!(po_p1["remaining_amount"], 200_000);

    // Payables summary reflects 200,000 remaining
    let (st, payables) = send_json(
        &app,
        Method::GET,
        "/api/suppliers/payables-summary",
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(payables["total_outstanding"], 200_000);

    // Final payment 200,000 -> status paid
    let (st, po_p2) = send_json(
        &app,
        Method::POST,
        &format!("/api/purchase-orders/{}/payments", po_id),
        Some(&admin_token),
        Some(json!({
            "amount": 200_000,
            "payment_method": "bank_transfer",
            "fund_source": "bank_account",
            "reference_code": "FT-999"
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(po_p2["paid_amount"], 320_000);
    assert_eq!(po_p2["payment_status"], "paid");
    assert_eq!(po_p2["remaining_amount"], 0);

    // Cancel draft PO works; cancel received PO rejected
    let (st, _) = send_json(
        &app,
        Method::POST,
        &format!("/api/purchase-orders/{}/cancel", po_id),
        Some(&admin_token),
        Some(json!({ "reason": "Không hủy được" })),
    )
    .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);

    let (st, draft_po) = send_json(
        &app,
        Method::POST,
        "/api/purchase-orders",
        Some(&admin_token),
        Some(json!({
            "supplier_id": sup_id,
            "items": [{
                "ingredient_id": ing_id,
                "quantity_in_purchase_unit": 1.0,
                "unit_price": 250000
            }]
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let draft_id = draft_po["id"].as_str().unwrap();
    let (st, cancelled) = send_json(
        &app,
        Method::POST,
        &format!("/api/purchase-orders/{}/cancel", draft_id),
        Some(&admin_token),
        Some(json!({ "reason": "Đặt nhầm SL" })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(cancelled["status"], "cancelled");

    // Verify expiring batch shows up in alerts (2026-12-31 is within 14 days of 2026-12-27)
    let (st, alerts) = send_json(&app, Method::GET, "/api/inventory/alerts", Some(&admin_token), None).await;
    assert_eq!(st, StatusCode::OK);
    assert!(alerts["expiring_batches"].as_array().unwrap().iter().any(|b| b["batch_number"] == "LOT-001"));
}

#[tokio::test]
async fn phase3_bom_snapshot_deduct_refund_waste_stocktake_and_negative_stock_work() {
    let (app, _db) = setup_app().await;
    let admin_token = login_with_password(&app, "admin", "admin123").await;
    let manager_token = login_with_password(&app, "manager", "manager123").await;
    let cashier_token = login_with_password(&app, "cashier", "cashier123").await;

    // Fetch supplier, products, ingredients
    let (_, sups) = send_json(&app, Method::GET, "/api/suppliers", Some(&admin_token), None).await;
    let sup_id = sups[0]["id"].as_str().unwrap().to_string();

    let (_, menu) = send_json(&app, Method::GET, "/api/menu/pos", Some(&cashier_token), None).await;
    let cf01 = menu["products"].as_array().unwrap().iter().find(|p| p["sku"] == "CF01").unwrap();
    let cf01_id = cf01["id"].as_str().unwrap().to_string();
    let cf01_price = cf01["base_price"].as_i64().unwrap();

    // Create dedicated ingredient with small stock (25g) @ 500 VND/g -> 1 cup using 20g costs 10,000 VND
    // For CF01 (29,000 VND): 10,000 / 29,000 = 34.5% (no warning); let's use 22g -> 11,000 / 29,000 = 37.9% (> 35% warning!)
    let (st, ing) = send_json(
        &app,
        Method::POST,
        "/api/ingredients",
        Some(&admin_token),
        Some(json!({
            "sku": "NL-BOM-TEST",
            "name": "Cà phê BOM Test",
            "category": "Cà phê",
            "base_unit": "g",
            "purchase_unit": "kg",
            "conversion_factor": 1000.0,
            "current_stock": 25.0,
            "min_stock": 10.0,
            "weighted_avg_cost": 500.0,
            "last_purchase_price": 500000
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let ing_id = ing["id"].as_str().unwrap().to_string();

    // Set default BOM for CF01: 22g -> estimated_cogs = 11,000 VND (> 35% warning)
    let (st, recipe_res) = send_json(
        &app,
        Method::PUT,
        &format!("/api/products/{}/recipes", cf01_id),
        Some(&admin_token),
        Some(json!({
            "variant_id": null,
            "lines": [{ "ingredient_id": ing_id, "quantity_required": 22.0 }]
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(recipe_res["default_recipe"]["estimated_cogs"], 11_000);
    assert_eq!(recipe_res["default_recipe"]["gross_profit"], cf01_price - 11_000);
    assert_eq!(recipe_res["default_recipe"]["high_cost_warning"], true);

    // Sell 2 cups of CF01 (needs 44g, stock only 25g -> MUST SUCCEED and go negative to -19g!)
    let (_, settings) = send_json(&app, Method::GET, "/api/settings", Some(&cashier_token), None).await;
    let vat_pct = settings["vat_percent"].as_i64().unwrap();
    let subtotal = cf01_price * 2;
    let vat_amt = (subtotal * vat_pct + 50) / 100;
    let total = subtotal + vat_amt;

    let (st, order1) = send_json(
        &app,
        Method::POST,
        "/api/orders",
        Some(&cashier_token),
        Some(json!({
            "channel": "take_away",
            "items": [{ "product_id": cf01_id, "quantity": 2 }],
            "payments": [{ "method": "cash", "amount": total, "cash_received": total }]
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED, "negative stock sale must NOT be blocked: {:?}", order1);
    assert_eq!(order1["items"][0]["unit_cost_snapshot"], 11_000);
    let order1_id = order1["id"].as_str().unwrap().to_string();

    let (_, ing_neg) = send_json(&app, Method::GET, &format!("/api/ingredients/{}", ing_id), Some(&admin_token), None).await;
    assert!((ing_neg["current_stock"].as_f64().unwrap() - (-19.0)).abs() < 1e-6);
    assert_eq!(ing_neg["is_low_stock"], true);
    assert_eq!(ing_neg["is_negative_stock"], true);

    // Receive PO when old_stock <= 0 -> WAC MUST reset to incoming_unit_cost (800 VND/g)
    let (st, po) = send_json(
        &app,
        Method::POST,
        "/api/purchase-orders",
        Some(&admin_token),
        Some(json!({
            "supplier_id": sup_id,
            "items": [{
                "ingredient_id": ing_id,
                "quantity_in_purchase_unit": 1.0,
                "unit_price": 800000
            }]
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let (st, _) = send_json(
        &app,
        Method::POST,
        &format!("/api/purchase-orders/{}/receive", po["id"].as_str().unwrap()),
        Some(&admin_token),
        Some(json!({})),
    )
    .await;
    assert_eq!(st, StatusCode::OK);

    let (_, ing_after_po) = send_json(&app, Method::GET, &format!("/api/ingredients/{}", ing_id), Some(&admin_token), None).await;
    assert!((ing_after_po["current_stock"].as_f64().unwrap() - 981.0).abs() < 1e-6);
    assert!((ing_after_po["weighted_avg_cost"].as_f64().unwrap() - 800.0).abs() < 1e-4);

    // Historical snapshot MUST remain fixed at 11,000 VND (not changed to 22*800 = 17,600)!
    let (_, order1_reload) = send_json(&app, Method::GET, &format!("/api/orders/{}", order1_id), Some(&admin_token), None).await;
    assert_eq!(order1_reload["items"][0]["unit_cost_snapshot"], 11_000);

    // Refund order1 with restore_inventory = true -> +44g back -> 1025g
    let (st, _) = send_json(
        &app,
        Method::POST,
        &format!("/api/orders/{}/refund", order1_id),
        Some(&manager_token),
        Some(json!({ "reason": "Pha nhầm", "restore_inventory": true })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let (_, ing_restored) = send_json(&app, Method::GET, &format!("/api/ingredients/{}", ing_id), Some(&admin_token), None).await;
    assert!((ing_restored["current_stock"].as_f64().unwrap() - 1025.0).abs() < 1e-6);

    // Waste 25g -> 1000g, waste cost = 25 * 800 = 20,000 VND
    let (st, waste_res) = send_json(
        &app,
        Method::POST,
        "/api/inventory/waste",
        Some(&manager_token),
        Some(json!({
            "ingredient_id": ing_id,
            "quantity": 25.0,
            "waste_type": "Pha hỏng",
            "reason": "Trà/cà phê bị đổ"
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    assert_eq!(waste_res["transaction"]["tx_type"], "waste_out");
    assert_eq!(waste_res["transaction"]["total_cost"], 20_000);
    assert!((waste_res["ingredient"]["current_stock"].as_f64().unwrap() - 1000.0).abs() < 1e-6);

    // Stocktake actual = 990g (variance = -10g, variance_value = -8,000 VND)
    let (st, st_res) = send_json(
        &app,
        Method::POST,
        "/api/stocktakes",
        Some(&admin_token),
        Some(json!({
            "note": "Kiểm kho cuối ngày",
            "items": [{ "ingredient_id": ing_id, "actual_stock": 990.0, "note": "Hao hụt xay" }]
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    assert!(st_res["stocktake_code"].as_str().unwrap().starts_with("KK-"));
    assert_eq!(st_res["total_variance_value"], -8_000);
    assert!((st_res["items"][0]["variance_qty"].as_f64().unwrap() - (-10.0)).abs() < 1e-6);

    // Cost analysis includes waste & stocktake variance
    let (st, analysis) = send_json(&app, Method::GET, "/api/recipes/cost-analysis", Some(&admin_token), None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(analysis["theoretical_vs_actual"]["total_waste_cost"], 20_000);
    assert_eq!(analysis["theoretical_vs_actual"]["total_stocktake_variance_cost"], 8_000);
}

#[tokio::test]
async fn phase4_crm_loyalty_tier_upgrade_adjust_and_refund_reversal_work() {
    let (app, _db) = setup_app().await;

    let admin_token = login_with_password(&app, "admin", "admin123").await;
    let manager_token = login_with_password(&app, "manager", "manager123").await;
    let cashier_token = login_with_password(&app, "cashier", "cashier123").await;
    let barista_token = login_with_password(&app, "barista", "barista123").await;

    // Seed check: 4 customers & 3 promotions
    let (st, cust_list) = send_json(&app, Method::GET, "/api/customers", Some(&cashier_token), None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(cust_list["total"], 4);
    assert_eq!(cust_list["summary"]["gold_count"], 1);
    assert_eq!(cust_list["summary"]["silver_count"], 1);

    // Barista forbidden on CRM create
    let (st, _) = send_json(
        &app,
        Method::POST,
        "/api/customers",
        Some(&barista_token),
        Some(json!({ "phone": "0988777666", "full_name": "Test Barista" })),
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);

    // Lower loyalty thresholds for fast tier upgrade test (silver=50k, gold=100k, VAT=10%)
    let (st, settings_res) = send_json(
        &app,
        Method::PUT,
        "/api/settings",
        Some(&admin_token),
        Some(json!({
            "store_name": "Cà Phê Mộc",
            "address": "Q1",
            "phone": "0901234567",
            "bank_bin": "970422",
            "bank_account_no": "0901234567",
            "bank_account_name": "NGUYEN MINH QUAN",
            "vat_percent": 10,
            "receipt_paper_width": "80mm",
            "receipt_footer": "Cảm ơn",
            "timezone": "Asia/Ho_Chi_Minh",
            "loyalty_earn_vnd_per_point": 10000,
            "loyalty_redeem_vnd_per_point": 1000,
            "loyalty_silver_threshold": 50000,
            "loyalty_gold_threshold": 100000
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(settings_res["loyalty_gold_threshold"], 100_000);

    // Create customer with spaces & dashes -> normalized phone
    let (st, created) = send_json(
        &app,
        Method::POST,
        "/api/customers",
        Some(&cashier_token),
        Some(json!({
            "phone": "0912 345-678",
            "full_name": "Đặng Thảo Nhiên",
            "birthday": "1998-05-20",
            "notes": "Thích ít đá"
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let cid = created["id"].as_str().unwrap().to_string();
    assert_eq!(created["phone"], "0912345678");
    assert_eq!(created["tier"], "member");

    // Duplicate phone after normalization -> 409 Conflict
    let (st, _) = send_json(
        &app,
        Method::POST,
        "/api/customers",
        Some(&cashier_token),
        Some(json!({ "phone": "0912345678", "full_name": "Trùng SĐT" })),
    )
    .await;
    assert_eq!(st, StatusCode::CONFLICT);

    // Lookup existing & missing returns 200 { customer: ... | null }
    let (st, lk) = send_json(&app, Method::GET, "/api/customers/lookup?phone=0912-345%20678", Some(&cashier_token), None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(lk["customer"]["id"], cid);
    let (st, lk_miss) = send_json(&app, Method::GET, "/api/customers/lookup?phone=0999999999", Some(&cashier_token), None).await;
    assert_eq!(st, StatusCode::OK);
    assert!(lk_miss["customer"].is_null());

    // Vietnamese unicode search works
    let (st, search_res) = send_json(&app, Method::GET, "/api/customers?search=thảo", Some(&cashier_token), None).await;
    assert_eq!(st, StatusCode::OK);
    let items = search_res["items"].as_array().unwrap();
    assert!(items.iter().any(|c| c["id"] == cid));

    // Cashier forbidden on adjust-points and changing is_active
    let (st, _) = send_json(
        &app,
        Method::POST,
        &format!("/api/customers/{}/adjust-points", cid),
        Some(&cashier_token),
        Some(json!({ "points_delta": 20, "note": "Không được phép" })),
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    let (st, _) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/customers/{}", cid),
        Some(&cashier_token),
        Some(json!({ "is_active": false })),
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);

    // Manager adjusts points +30; deducting -50 -> 400 (cannot go negative)
    let (st, adj) = send_json(
        &app,
        Method::POST,
        &format!("/api/customers/{}/adjust-points", cid),
        Some(&manager_token),
        Some(json!({ "points_delta": 30, "note": "Quà khai trương" })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(adj["customer"]["points_balance"], 30);

    let (st, _) = send_json(
        &app,
        Method::POST,
        &format!("/api/customers/{}/adjust-points", cid),
        Some(&manager_token),
        Some(json!({ "points_delta": -50, "note": "Âm điểm" })),
    )
    .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);

    // Find product CF02 (35,000 VND)
    let (_, products) = send_json(&app, Method::GET, "/api/products", Some(&admin_token), None).await;
    let cf02 = products
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["sku"] == "CF02")
        .unwrap();
    let cf02_id = cf02["id"].as_str().unwrap().to_string();

    // Order 1: 2x CF02 (70,000), redeem 10 pts (10,000) -> taxable 60,000 -> VAT 10% = 6,000 -> total 66,000
    // Earn = 66,000 / 10,000 = 6 pts. Balance = 30 - 10 + 6 = 26. total_spent = 66,000 -> SILVER!
    let (st, o1) = send_json(
        &app,
        Method::POST,
        "/api/orders",
        Some(&cashier_token),
        Some(json!({
            "channel": "take_away",
            "customer_id": cid,
            "points_to_redeem": 10,
            "items": [{ "product_id": cf02_id, "quantity": 2 }],
            "payments": [{ "method": "cash", "amount": 66000, "cash_received": 100000 }]
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    assert_eq!(o1["points_redeemed"], 10);
    assert_eq!(o1["points_discount_amount"], 10_000);
    assert_eq!(o1["vat_amount"], 6_000);
    assert_eq!(o1["total_amount"], 66_000);
    assert_eq!(o1["points_earned"], 6);
    let o1_id = o1["id"].as_str().unwrap().to_string();

    let (st, detail1) = send_json(&app, Method::GET, &format!("/api/customers/{}", cid), Some(&cashier_token), None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(detail1["points_balance"], 26);
    assert_eq!(detail1["total_spent"], 66_000);
    assert_eq!(detail1["visit_count"], 1);
    assert_eq!(detail1["tier"], "silver");
    assert_eq!(detail1["favorite_products"][0]["total_quantity"], 2);

    // Order 2: 2x CF02 (70,000), VAT 10% = 7,000 -> total 77,000 -> total_spent = 143,000 -> GOLD!
    let (st, o2) = send_json(
        &app,
        Method::POST,
        "/api/orders",
        Some(&cashier_token),
        Some(json!({
            "channel": "take_away",
            "customer_id": cid,
            "items": [{ "product_id": cf02_id, "quantity": 2 }],
            "payments": [{ "method": "bank_transfer", "amount": 77000 }]
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    assert_eq!(o2["points_earned"], 7);
    let (_, detail2) = send_json(&app, Method::GET, &format!("/api/customers/{}", cid), Some(&cashier_token), None).await;
    assert_eq!(detail2["tier"], "gold");
    assert_eq!(detail2["points_balance"], 33);
    assert_eq!(detail2["total_spent"], 143_000);

    // Refund Order 1: restore 10 pts, clawback 6 pts -> 33 + 10 - 6 = 37; total_spent = 143,000 - 66,000 = 77,000 -> SILVER!
    let (st, _) = send_json(
        &app,
        Method::POST,
        &format!("/api/orders/{}/refund", o1_id),
        Some(&manager_token),
        Some(json!({ "reason": "Khách đổi ý" })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let (_, detail3) = send_json(&app, Method::GET, &format!("/api/customers/{}", cid), Some(&cashier_token), None).await;
    assert_eq!(detail3["points_balance"], 37);
    assert_eq!(detail3["total_spent"], 77_000);
    assert_eq!(detail3["tier"], "silver");
}

#[tokio::test]
async fn phase4_promotions_voucher_happy_hour_combo_and_totals_work() {
    let (app, _db) = setup_app().await;

    let admin_token = login_with_password(&app, "admin", "admin123").await;
    let manager_token = login_with_password(&app, "manager", "manager123").await;
    let cashier_token = login_with_password(&app, "cashier", "cashier123").await;

    let (_, products) = send_json(&app, Method::GET, "/api/products", Some(&admin_token), None).await;
    let cf02_id = products.as_array().unwrap().iter().find(|p| p["sku"] == "CF02").unwrap()["id"].as_str().unwrap().to_string();
    let bk01_id = products.as_array().unwrap().iter().find(|p| p["sku"] == "BK01").unwrap()["id"].as_str().unwrap().to_string();

    // Seeded promotions count = 3
    let (st, promos) = send_json(&app, Method::GET, "/api/promotions", Some(&cashier_token), None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(promos.as_array().unwrap().len(), 3);

    // Evaluate Happy Hour inside (15:00) vs outside (10:00) + Combo (CF02 + BK01) + Voucher CHAOBAN15
    let (st, eval_in) = send_json(
        &app,
        Method::POST,
        "/api/promotions/evaluate",
        Some(&cashier_token),
        Some(json!({
            "items": [
                { "product_id": cf02_id, "quantity": 1 },
                { "product_id": bk01_id, "quantity": 1 }
            ],
            "subtotal": 70000,
            "code": "chaoban15",
            "now_hhmm": "15:00"
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert!(eval_in["code_error"].is_null());
    // All 3 eligible: Combo (-15,000), Voucher (-10,500), Happy Hour (-10,500)
    assert_eq!(eval_in["eligible"].as_array().unwrap().len(), 3);

    let (st, eval_out) = send_json(
        &app,
        Method::POST,
        "/api/promotions/evaluate",
        Some(&cashier_token),
        Some(json!({
            "items": [{ "product_id": cf02_id, "quantity": 1 }],
            "subtotal": 35000,
            "code": "CHAOBAN15",
            "now_hhmm": "10:00"
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    // Outside happy hour, missing BK01 for combo, subtotal < 50k for voucher
    assert_eq!(eval_out["eligible"].as_array().unwrap().len(), 0);
    assert!(eval_out["code_error"].as_str().is_some());

    // Cashier cannot create promotions
    let (st, _) = send_json(
        &app,
        Method::POST,
        "/api/promotions",
        Some(&cashier_token),
        Some(json!({
            "code": "NOPE",
            "name": "No",
            "promo_type": "voucher",
            "discount_type": "fixed",
            "discount_value": 5000
        })),
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);

    // Create voucher with usage_limit = 1
    let (st, limited_v) = send_json(
        &app,
        Method::POST,
        "/api/promotions",
        Some(&manager_token),
        Some(json!({
            "code": "onlyone",
            "name": "Giảm 1 lần duy nhất",
            "promo_type": "voucher",
            "discount_type": "fixed",
            "discount_value": 10000,
            "min_order_amount": 30000,
            "usage_limit": 1
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    assert_eq!(limited_v["code"], "ONLYONE");
    let v_id = limited_v["id"].as_str().unwrap().to_string();

    // Update VAT to 10% and apply ONLYONE (10k) + manual fixed discount (5k) on CF02+BK01 (70k)
    let _ = send_json(
        &app,
        Method::PUT,
        "/api/settings",
        Some(&admin_token),
        Some(json!({
            "store_name": "Cà Phê Mộc",
            "address": "Q1",
            "phone": "0901234567",
            "bank_bin": "970422",
            "bank_account_no": "0901234567",
            "bank_account_name": "NGUYEN MINH QUAN",
            "vat_percent": 10,
            "receipt_paper_width": "80mm",
            "receipt_footer": "Cảm ơn",
            "timezone": "Asia/Ho_Chi_Minh"
        })),
    )
    .await;

    // subtotal=70k, manual=5k, promo=10k -> taxable=55k -> VAT=5,500 -> total=60,500
    let (st, order) = send_json(
        &app,
        Method::POST,
        "/api/orders",
        Some(&cashier_token),
        Some(json!({
            "channel": "take_away",
            "discount_type": "fixed",
            "discount_value": 5000,
            "promotion_code": "onlyone",
            "items": [
                { "product_id": cf02_id, "quantity": 1 },
                { "product_id": bk01_id, "quantity": 1 }
            ],
            "payments": [{ "method": "card", "amount": 60500 }]
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    assert_eq!(order["discount_amount"], 5_000);
    assert_eq!(order["promotion_discount_amount"], 10_000);
    assert_eq!(order["promotion_code_snapshot"], "ONLYONE");
    assert_eq!(order["vat_amount"], 5_500);
    assert_eq!(order["total_amount"], 60_500);

    // Second use of ONLYONE must fail (usage_limit = 1 reached)
    let (st, _) = send_json(
        &app,
        Method::POST,
        "/api/orders",
        Some(&cashier_token),
        Some(json!({
            "channel": "take_away",
            "promotion_code": "ONLYONE",
            "items": [{ "product_id": cf02_id, "quantity": 1 }],
            "payments": [{ "method": "cash", "amount": 25000 }]
        })),
    )
    .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);

    // Deleting a promotion referenced by an order soft-deactivates it instead of losing history
    let (st, del_res) = send_json(
        &app,
        Method::DELETE,
        &format!("/api/promotions/{}", v_id),
        Some(&manager_token),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(del_res["deactivated"], true);
    assert_eq!(del_res["deleted"], false);
}

async fn send_text(
    app: &axum::Router,
    method: Method,
    uri: &str,
    token: Option<&str>,
) -> (StatusCode, axum::http::HeaderMap, String) {
    let mut builder = Request::builder().method(method).uri(uri);
    if let Some(t) = token {
        builder = builder.header("authorization", format!("Bearer {}", t));
    }
    let resp = app
        .clone()
        .oneshot(builder.body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = resp.status();
    let headers = resp.headers().clone();
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    (status, headers, String::from_utf8_lossy(&bytes).to_string())
}

#[tokio::test]
async fn phase5_fund_accounts_autosync_and_no_seed_safety_work() {
    let (app, db) = setup_app().await;
    let admin_token = login_with_password(&app, "admin", "admin123").await;
    let manager_token = login_with_password(&app, "manager", "manager123").await;
    let cashier_token = login_with_password(&app, "cashier", "cashier123").await;
    let barista_token = login_with_password(&app, "barista", "barista123").await;

    // RBAC: cashier/barista strictly forbidden on finance endpoints
    for tok in [&cashier_token, &barista_token] {
        let (st, _) = send_json(&app, Method::GET, "/api/finance/fund-accounts", Some(tok), None).await;
        assert_eq!(st, StatusCode::FORBIDDEN);
        let (st, _) = send_json(&app, Method::GET, "/api/finance/pnl", Some(tok), None).await;
        assert_eq!(st, StatusCode::FORBIDDEN);
        let (st, _) = send_json(&app, Method::GET, "/api/reports/menu-engineering", Some(tok), None).await;
        assert_eq!(st, StatusCode::FORBIDDEN);
        let (st, _, _) = send_text(&app, Method::GET, "/api/reports/export.csv?report=pnl", Some(tok)).await;
        assert_eq!(st, StatusCode::FORBIDDEN);
    }

    // Seed check: 4 fund accounts & 8 expense categories
    let (st, funds) = send_json(&app, Method::GET, "/api/finance/fund-accounts", Some(&manager_token), None).await;
    assert_eq!(st, StatusCode::OK);
    let funds_arr = funds.as_array().unwrap();
    assert_eq!(funds_arr.len(), 4);
    let by_code = |arr: &[Value], code: &str| arr.iter().find(|f| f["code"] == code).unwrap().clone();
    let drawer = by_code(funds_arr, "CASH_DRAWER");
    let main_cash = by_code(funds_arr, "MAIN_CASH");
    let bank = by_code(funds_arr, "BANK_ACCOUNT");
    let ewallet = by_code(funds_arr, "EWALLET_DELIVERY");

    let init_drawer = drawer["current_balance"].as_i64().unwrap();
    let init_main = main_cash["current_balance"].as_i64().unwrap();
    let init_bank = bank["current_balance"].as_i64().unwrap();
    let init_ewallet = ewallet["current_balance"].as_i64().unwrap();

    // Transfer validation: same account -> 400, overdraft -> 400
    let (st, _) = send_json(
        &app,
        Method::POST,
        "/api/finance/fund-accounts/transfer",
        Some(&admin_token),
        Some(json!({
            "from_account_id": drawer["id"],
            "to_account_id": drawer["id"],
            "amount": 100000,
            "note": "Trùng quỹ"
        })),
    )
    .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);

    let (st, _) = send_json(
        &app,
        Method::POST,
        "/api/finance/fund-accounts/transfer",
        Some(&admin_token),
        Some(json!({
            "from_account_id": drawer["id"],
            "to_account_id": main_cash["id"],
            "amount": init_drawer + 1_000_000,
            "note": "Vượt số dư"
        })),
    )
    .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);

    // Valid transfer: MAIN_CASH -> BANK_ACCOUNT 1,000,000
    let (st, tr) = send_json(
        &app,
        Method::POST,
        "/api/finance/fund-accounts/transfer",
        Some(&admin_token),
        Some(json!({
            "from_account_id": main_cash["id"],
            "to_account_id": bank["id"],
            "amount": 1_000_000,
            "note": "Nộp tiền mặt vào ngân hàng"
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    assert_eq!(tr["transfer_out"]["tx_type"], "transfer_out");
    assert_eq!(tr["transfer_in"]["tx_type"], "transfer_in");

    // Manual inflow & outflow
    let (st, _) = send_json(
        &app,
        Method::POST,
        "/api/finance/transactions/manual",
        Some(&admin_token),
        Some(json!({
            "fund_account_id": main_cash["id"],
            "tx_type": "manual_in",
            "amount": 500_000,
            "note": "Bổ sung vốn tiền lẻ"
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);

    // POS auto-sync: bank_transfer + card -> BANK_ACCOUNT & EWALLET_DELIVERY
    let (_, products) = send_json(&app, Method::GET, "/api/products", Some(&admin_token), None).await;
    let cf02_id = products.as_array().unwrap().iter().find(|p| p["sku"] == "CF02").unwrap()["id"].as_str().unwrap().to_string();

    let (st, order_bank) = send_json(
        &app,
        Method::POST,
        "/api/orders",
        Some(&cashier_token),
        Some(json!({
            "channel": "take_away",
            "items": [{ "product_id": cf02_id, "quantity": 2 }],
            "payments": [
                { "method": "bank_transfer", "amount": 40000 },
                { "method": "card", "amount": 30000 }
            ]
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let order_bank_id = order_bank["id"].as_str().unwrap().to_string();

    // Open shift, do cash_drop 200k, close shift with cash_dropped_to_safe 300k
    let (st, _) = send_json(
        &app,
        Method::POST,
        "/api/shifts/open",
        Some(&cashier_token),
        Some(json!({ "opening_float": 500000, "opening_note": "Mở ca test P5" })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let (st, _) = send_json(
        &app,
        Method::POST,
        "/api/shifts/current/movements",
        Some(&cashier_token),
        Some(json!({
            "movement_type": "cash_drop",
            "amount": 200000,
            "reason": "Nộp giữa ca P5"
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let (st, _) = send_json(
        &app,
        Method::POST,
        "/api/shifts/current/close",
        Some(&cashier_token),
        Some(json!({
            "actual_cash": 300000,
            "cash_dropped_to_safe": 150000,
            "next_shift_float": 150000
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);

    // Supplier payment auto-sync from BANK_ACCOUNT
    let (_, sups) = send_json(&app, Method::GET, "/api/suppliers", Some(&admin_token), None).await;
    let sup_id = sups.as_array().unwrap()[0]["id"].as_str().unwrap().to_string();
    let (_, ings) = send_json(&app, Method::GET, "/api/ingredients", Some(&admin_token), None).await;
    let ing_id = ings.as_array().unwrap()[0]["id"].as_str().unwrap().to_string();
    let (st, po) = send_json(
        &app,
        Method::POST,
        "/api/purchase-orders",
        Some(&admin_token),
        Some(json!({
            "supplier_id": sup_id,
            "items": [{ "ingredient_id": ing_id, "quantity_in_purchase_unit": 2.0, "unit_price": 100000 }]
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let po_id = po["id"].as_str().unwrap().to_string();
    let (st, _) = send_json(
        &app,
        Method::POST,
        &format!("/api/purchase-orders/{}/receive", po_id),
        Some(&admin_token),
        Some(json!({
            "initial_payment": {
                "amount": 50000,
                "payment_method": "bank_transfer",
                "fund_source": "bank_account"
            }
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let (st, _) = send_json(
        &app,
        Method::POST,
        &format!("/api/purchase-orders/{}/payments", po_id),
        Some(&admin_token),
        Some(json!({
            "amount": 75000,
            "payment_method": "bank_transfer",
            "fund_source": "bank_account"
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);

    // Refund the bank+card order -> auto-sync outflows
    let (st, _) = send_json(
        &app,
        Method::POST,
        &format!("/api/orders/{}/refund", order_bank_id),
        Some(&manager_token),
        Some(json!({ "reason": "Khách đổi ý test P5" })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);

    // Verify all 4 balances reconciled down to exact VND!
    let (_, funds_after) = send_json(&app, Method::GET, "/api/finance/fund-accounts", Some(&admin_token), None).await;
    let fa = funds_after.as_array().unwrap();
    assert_eq!(by_code(fa, "CASH_DRAWER")["current_balance"].as_i64().unwrap(), init_drawer - 200_000 - 150_000);
    assert_eq!(by_code(fa, "MAIN_CASH")["current_balance"].as_i64().unwrap(), init_main - 1_000_000 + 500_000 + 200_000 + 150_000);
    assert_eq!(by_code(fa, "BANK_ACCOUNT")["current_balance"].as_i64().unwrap(), init_bank + 1_000_000 + 40_000 - 40_000 - 50_000 - 75_000);
    assert_eq!(by_code(fa, "EWALLET_DELIVERY")["current_balance"].as_i64().unwrap(), init_ewallet + 30_000 - 30_000);

    // Vietnamese unicode search on financial_transactions
    let (st, tx_search) = send_json(&app, Method::GET, "/api/finance/transactions?search=giữa%20ca", Some(&admin_token), None).await;
    assert_eq!(st, StatusCode::OK);
    assert!(tx_search["total"].as_i64().unwrap() >= 2);

    // Critical safety: delete all fund_accounts (simulate SEED_DEMO_DATA=false) and verify POS bank payment still returns 201!
    if let DbPool::Sqlite(pool) = &db {
        sqlx::query("DELETE FROM financial_transactions").execute(pool).await.unwrap();
        sqlx::query("DELETE FROM fund_accounts").execute(pool).await.unwrap();
    }
    let (st, _) = send_json(
        &app,
        Method::POST,
        "/api/orders",
        Some(&cashier_token),
        Some(json!({
            "channel": "take_away",
            "items": [{ "product_id": cf02_id, "quantity": 1 }],
            "payments": [{ "method": "bank_transfer", "amount": 35000 }]
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
}

#[tokio::test]
async fn phase5_expenses_amortization_pnl_breakeven_and_reports_csv_work() {
    let (app, _db) = setup_app().await;
    let admin_token = login_with_password(&app, "admin", "admin123").await;
    let manager_token = login_with_password(&app, "manager", "manager123").await;
    let cashier_token = login_with_password(&app, "cashier", "cashier123").await;

    let (_, cats) = send_json(&app, Method::GET, "/api/finance/expense-categories", Some(&admin_token), None).await;
    let cats_arr = cats.as_array().unwrap();
    assert_eq!(cats_arr.len(), 8);
    let rent_cat_id = cats_arr.iter().find(|c| c["code"] == "RENT").unwrap()["id"].as_str().unwrap().to_string();
    let utils_cat_id = cats_arr.iter().find(|c| c["code"] == "UTILITIES").unwrap()["id"].as_str().unwrap().to_string();

    let (_, funds) = send_json(&app, Method::GET, "/api/finance/fund-accounts", Some(&admin_token), None).await;
    let bank = funds.as_array().unwrap().iter().find(|f| f["code"] == "BANK_ACCOUNT").unwrap();
    let bank_id = bank["id"].as_str().unwrap().to_string();
    let init_bank = bank["current_balance"].as_i64().unwrap();

    // Create custom expense category
    let (st, new_cat) = send_json(
        &app,
        Method::POST,
        "/api/finance/expense-categories",
        Some(&admin_token),
        Some(json!({ "code": "MUSIC", "name": "Bản quyền nhạc", "cost_type": "fixed", "sort_order": 9 })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    assert_eq!(new_cat["code"], "MUSIC");

    // Prepaid 3-month rent expense (90M VND, amortize_months = 3) starting 2026-12-01 -> deducts BANK_ACCOUNT
    let (st, rent_exp) = send_json(
        &app,
        Method::POST,
        "/api/finance/expenses",
        Some(&admin_token),
        Some(json!({
            "category_id": rent_cat_id,
            "fund_account_id": bank_id,
            "title": "Thuê mặt bằng quý 4/2026 - Q1/2027",
            "amount": 90_000_000,
            "expense_date": "2026-12-01",
            "is_recurring": true,
            "recurrence_day": 1,
            "amortize_months": 3
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let rent_exp_id = rent_exp["id"].as_str().unwrap().to_string();
    assert!(rent_exp["expense_code"].as_str().unwrap().starts_with("CP-"));

    // Check bank balance decreased by 90M
    let (_, funds_mid) = send_json(&app, Method::GET, "/api/finance/fund-accounts", Some(&admin_token), None).await;
    let cur_bank = funds_mid.as_array().unwrap().iter().find(|f| f["code"] == "BANK_ACCOUNT").unwrap()["current_balance"].as_i64().unwrap();
    assert_eq!(cur_bank, init_bank - 90_000_000);

    // Check amortization across Dec 2026, Jan 2027, Feb 2027, and full 3 months
    let (st, pnl_dec) = send_json(&app, Method::GET, "/api/finance/pnl?from=2026-12-01&to=2026-12-31", Some(&manager_token), None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(pnl_dec["fixed_expenses"], 30_000_000);
    let (st, pnl_jan) = send_json(&app, Method::GET, "/api/finance/pnl?from=2027-01-01&to=2027-01-31", Some(&manager_token), None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(pnl_jan["fixed_expenses"], 30_000_000);
    let (st, pnl_3m) = send_json(&app, Method::GET, "/api/finance/pnl?from=2026-12-01&to=2027-02-28", Some(&manager_token), None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(pnl_3m["fixed_expenses"], 90_000_000);

    // Delete rent expense -> bank balance refunded!
    let (st, _) = send_json(&app, Method::DELETE, &format!("/api/finance/expenses/{}", rent_exp_id), Some(&admin_token), None).await;
    assert_eq!(st, StatusCode::OK);
    let (_, funds_restored) = send_json(&app, Method::GET, "/api/finance/fund-accounts", Some(&admin_token), None).await;
    let restored_bank = funds_restored.as_array().unwrap().iter().find(|f| f["code"] == "BANK_ACCOUNT").unwrap()["current_balance"].as_i64().unwrap();
    assert_eq!(restored_bank, init_bank);

    // Record realistic today fixed + variable expenses and sell drinks + waste to check P&L + break-even
    let today_str = crate::db::time::local_today("Asia/Ho_Chi_Minh").format("%Y-%m-%d").to_string();
    let (st, _) = send_json(
        &app,
        Method::POST,
        "/api/finance/expenses",
        Some(&admin_token),
        Some(json!({
            "category_id": rent_cat_id,
            "title": "Mặt bằng ngày test",
            "amount": 100_000,
            "expense_date": today_str,
            "amortize_months": 1
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let (st, _) = send_json(
        &app,
        Method::POST,
        "/api/finance/expenses",
        Some(&admin_token),
        Some(json!({
            "category_id": utils_cat_id,
            "title": "Điện nước ngày test",
            "amount": 20_000,
            "expense_date": today_str,
            "amortize_months": 1
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);

    let (_, products) = send_json(&app, Method::GET, "/api/products", Some(&admin_token), None).await;
    let prod_arr = products.as_array().unwrap();
    let cf02_id = prod_arr.iter().find(|p| p["sku"] == "CF02").unwrap()["id"].as_str().unwrap().to_string();
    let tr01_id = prod_arr.iter().find(|p| p["sku"] == "TR01").unwrap()["id"].as_str().unwrap().to_string();
    let (st, _) = send_json(
        &app,
        Method::POST,
        "/api/orders",
        Some(&cashier_token),
        Some(json!({
            "channel": "dine_in",
            "items": [
                { "product_id": cf02_id, "quantity": 5 },
                { "product_id": tr01_id, "quantity": 1 }
            ],
            "discount_type": "fixed",
            "discount_value": 10_000,
            "payments": [{ "method": "cash", "amount": 210000 }]
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);

    let (st, pnl_today) = send_json(
        &app,
        Method::GET,
        &format!("/api/finance/pnl?from={}&to={}", today_str, today_str),
        Some(&manager_token),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let gross_sales = pnl_today["gross_sales"].as_i64().unwrap();
    let net_rev = pnl_today["net_revenue"].as_i64().unwrap();
    let total_cogs = pnl_today["total_cogs"].as_i64().unwrap();
    let total_opex = pnl_today["total_opex"].as_i64().unwrap();
    assert_eq!(gross_sales, 220_000);
    assert_eq!(net_rev, 210_000);
    assert_eq!(total_opex, 120_000);
    assert_eq!(pnl_today["gross_profit"].as_i64().unwrap(), net_rev - total_cogs);
    assert_eq!(pnl_today["net_profit"].as_i64().unwrap(), net_rev - total_cogs - total_opex);
    assert!(pnl_today["break_even_revenue"].as_i64().unwrap() > 0);
    assert_eq!(pnl_today["daily_series"].as_array().unwrap().len(), 1);

    // Reports: Menu Engineering, Hourly Sales, Staff Performance
    let (st, me) = send_json(&app, Method::GET, &format!("/api/reports/menu-engineering?from={}&to={}", today_str, today_str), Some(&manager_token), None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(me["items"].as_array().unwrap().len(), 2);

    let (st, hs) = send_json(&app, Method::GET, &format!("/api/reports/hourly-sales?from={}&to={}", today_str, today_str), Some(&manager_token), None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(hs["hours"].as_array().unwrap().len(), 24);
    assert_eq!(hs["total_orders"], 1);

    let (st, sp) = send_json(&app, Method::GET, &format!("/api/reports/staff-performance?from={}&to={}", today_str, today_str), Some(&manager_token), None).await;
    assert_eq!(st, StatusCode::OK);
    assert!(!sp["items"].as_array().unwrap().is_empty());

    // CSV exports: verify UTF-8 BOM + header for all 6 report types
    for rep in ["pnl", "orders", "cash_ledger", "menu_engineering", "payables", "payroll"] {
        let (st, headers, body) = send_text(
            &app,
            Method::GET,
            &format!("/api/reports/export.csv?report={}&from={}&to={}", rep, today_str, today_str),
            Some(&manager_token),
        )
        .await;
        assert_eq!(st, StatusCode::OK, "export failed for {}", rep);
        assert!(headers.get("content-type").unwrap().to_str().unwrap().contains("text/csv"));
        assert!(body.starts_with('\u{FEFF}'), "missing UTF-8 BOM for {}", rep);
    }

    // CSV formula injection check
    assert_eq!(crate::models::reports::csv_escape("=SUM(A1:A2)"), "'=SUM(A1:A2)");
    assert_eq!(crate::models::reports::csv_escape("-50000"), "-50000");
    assert_eq!(crate::models::reports::csv_escape("Cà phê, sữa đá"), "\"Cà phê, sữa đá\"");
}

#[tokio::test]
async fn phase5_hr_profiles_schedules_pin_attendance_and_payroll_work() {
    let (app, _db) = setup_app().await;
    let admin_token = login_with_password(&app, "admin", "admin123").await;
    let manager_token = login_with_password(&app, "manager", "manager123").await;
    let cashier_token = login_with_password(&app, "cashier", "cashier123").await;
    let barista_token = login_with_password(&app, "barista", "barista123").await;

    // Seed check: 4 staff profiles
    let (st, profiles) = send_json(&app, Method::GET, "/api/hr/staff-profiles", Some(&manager_token), None).await;
    assert_eq!(st, StatusCode::OK);
    let arr = profiles.as_array().unwrap();
    assert_eq!(arr.len(), 4);
    let cashier_uid = arr.iter().find(|p| p["username"] == "cashier").unwrap()["user_id"].as_str().unwrap().to_string();

    // RBAC: cashier cannot update staff profiles or view payroll summary
    let (st, _) = send_json(&app, Method::GET, "/api/hr/payroll-summary", Some(&cashier_token), None).await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    let (st, _) = send_json(
        &app,
        Method::PUT,
        &format!("/api/hr/staff-profiles/{}", cashier_uid),
        Some(&cashier_token),
        Some(json!({ "employment_type": "part_time", "hourly_rate": 40000 })),
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);

    // Manager updates cashier profile
    let (st, updated_p) = send_json(
        &app,
        Method::PUT,
        &format!("/api/hr/staff-profiles/{}", cashier_uid),
        Some(&manager_token),
        Some(json!({
            "employment_type": "part_time",
            "hourly_rate": 35000,
            "monthly_allowance": 300000,
            "standard_hours_per_month": 160
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(updated_p["hourly_rate"], 35000);

    // Schedules: create, list (all roles can view), delete
    let today_str = crate::db::time::local_today("Asia/Ho_Chi_Minh").format("%Y-%m-%d").to_string();
    let (st, sched) = send_json(
        &app,
        Method::POST,
        "/api/hr/schedules",
        Some(&manager_token),
        Some(json!({
            "user_id": cashier_uid,
            "work_date": today_str,
            "shift_name": "morning",
            "start_time": "07:00",
            "end_time": "12:00",
            "note": "Ca sáng cuối tuần"
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let sched_id = sched["id"].as_str().unwrap().to_string();

    let (st, sched_list) = send_json(
        &app,
        Method::GET,
        &format!("/api/hr/schedules?from={}&to={}", today_str, today_str),
        Some(&barista_token),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(sched_list.as_array().unwrap().len(), 1);

    let (st, _) = send_json(&app, Method::DELETE, &format!("/api/hr/schedules/{}", sched_id), Some(&manager_token), None).await;
    assert_eq!(st, StatusCode::NO_CONTENT);

    // Wrong PIN returns 400 (NOT 401 so cashier isn't logged out!)
    let (st, _) = send_json(
        &app,
        Method::POST,
        "/api/hr/attendance/clock-in",
        Some(&cashier_token),
        Some(json!({ "pin": "999999" })),
    )
    .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);

    // Valid PIN clock-in (demo barista PIN = 4444) from cashier terminal
    let (st, ci) = send_json(
        &app,
        Method::POST,
        "/api/hr/attendance/clock-in",
        Some(&cashier_token),
        Some(json!({ "pin": "4444", "note": "Chấm công bằng PIN tại quầy" })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    assert_eq!(ci["clock_in_method"], "pin");

    // Duplicate clock-in -> 409 Conflict
    let (st, _) = send_json(
        &app,
        Method::POST,
        "/api/hr/attendance/clock-in",
        Some(&barista_token),
        Some(json!({})),
    )
    .await;
    assert_eq!(st, StatusCode::CONFLICT);

    // Verify plaintext PIN is NOT stored anywhere in audit_logs
    let (_, audits) = send_json(&app, Method::GET, "/api/audit-logs?page_size=50", Some(&admin_token), None).await;
    let audit_str = audits.to_string();
    assert!(!audit_str.contains("\"4444\""), "plaintext PIN leaked into audit logs!");

    // Clock-out via web session for barista
    let (st, co) = send_json(
        &app,
        Method::POST,
        "/api/hr/attendance/clock-out",
        Some(&barista_token),
        Some(json!({ "note": "Hết ca" })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert!(co["clock_out_at"].is_string());

    // Payroll summary accessible to manager
    let (st, payroll) = send_json(
        &app,
        Method::GET,
        &format!("/api/hr/payroll-summary?from={}&to={}", today_str, today_str),
        Some(&manager_token),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(payroll["items"].as_array().unwrap().len(), 4);
}

#[tokio::test]
async fn phase5_regression_tc_p5_036_mid_month_prepaid_expense_pnl_additivity() {
    let (app, _db) = setup_app().await;
    let admin_token = login_with_password(&app, "admin", "admin123").await;
    let manager_token = login_with_password(&app, "manager", "manager123").await;

    let (_, cats) = send_json(&app, Method::GET, "/api/finance/expense-categories", Some(&admin_token), None).await;
    let cats_arr = cats.as_array().unwrap();
    let rent_cat_id = cats_arr.iter().find(|c| c["code"] == "RENT").unwrap()["id"].as_str().unwrap().to_string();
    let utils_cat_id = cats_arr.iter().find(|c| c["code"] == "UTILITIES").unwrap()["id"].as_str().unwrap().to_string();

    // Prepaid 3-month expense dated mid-month (2028-03-15): March slice = 30_000_000₫ over 31 days.
    let (st, _) = send_json(
        &app,
        Method::POST,
        "/api/finance/expenses",
        Some(&admin_token),
        Some(json!({
            "category_id": rent_cat_id,
            "title": "Chi phí trả trước giữa tháng 3/2028",
            "amount": 90_000_000,
            "expense_date": "2028-03-15",
            "amortize_months": 3
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);

    // Non-amortized expense dated 2028-03-15 must NOT leak into 2028-03-01..2028-03-10.
    let (st, _) = send_json(
        &app,
        Method::POST,
        "/api/finance/expenses",
        Some(&admin_token),
        Some(json!({
            "category_id": utils_cat_id,
            "title": "Điện nước 15/03/2028 (không phân bổ)",
            "amount": 500_000,
            "expense_date": "2028-03-15",
            "amortize_months": 1
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);

    let (st, pnl_01_10) = send_json(
        &app,
        Method::GET,
        "/api/finance/pnl?from=2028-03-01&to=2028-03-10",
        Some(&manager_token),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let (st, pnl_11_31) = send_json(
        &app,
        Method::GET,
        "/api/finance/pnl?from=2028-03-11&to=2028-03-31",
        Some(&manager_token),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let (st, pnl_01_31) = send_json(
        &app,
        Method::GET,
        "/api/finance/pnl?from=2028-03-01&to=2028-03-31",
        Some(&manager_token),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);

    assert_eq!(pnl_01_10["fixed_expenses"].as_i64().unwrap(), 9_677_419);
    assert_eq!(pnl_01_10["variable_expenses"].as_i64().unwrap(), 0);
    assert_eq!(pnl_01_10["total_opex"].as_i64().unwrap(), 9_677_419);

    assert_eq!(pnl_11_31["fixed_expenses"].as_i64().unwrap(), 20_322_581);
    assert_eq!(pnl_11_31["variable_expenses"].as_i64().unwrap(), 500_000);

    assert_eq!(pnl_01_31["fixed_expenses"].as_i64().unwrap(), 30_000_000);
    assert_eq!(pnl_01_31["variable_expenses"].as_i64().unwrap(), 500_000);

    assert_eq!(
        pnl_01_10["fixed_expenses"].as_i64().unwrap() + pnl_11_31["fixed_expenses"].as_i64().unwrap(),
        pnl_01_31["fixed_expenses"].as_i64().unwrap(),
    );
    assert_eq!(
        pnl_01_10["total_opex"].as_i64().unwrap() + pnl_11_31["total_opex"].as_i64().unwrap(),
        pnl_01_31["total_opex"].as_i64().unwrap(),
    );

    for pnl in [&pnl_01_10, &pnl_11_31, &pnl_01_31] {
        let daily_opex_sum: i64 = pnl["daily_series"]
            .as_array()
            .unwrap()
            .iter()
            .map(|d| d["opex"].as_i64().unwrap())
            .sum();
        assert_eq!(daily_opex_sum, pnl["total_opex"].as_i64().unwrap());
    }
}

#[tokio::test]
async fn phase5_regression_tc_p5_068_split_same_fund_monotonic_financial_tx_order() {
    let (app, _db) = setup_app().await;
    let admin_token = login_with_password(&app, "admin", "admin123").await;
    let manager_token = login_with_password(&app, "manager", "manager123").await;
    let cashier_token = login_with_password(&app, "cashier", "cashier123").await;

    let by_code = |arr: &[serde_json::Value], code: &str| -> serde_json::Value {
        arr.iter().find(|f| f["code"] == code).unwrap().clone()
    };
    let (_, funds_init) = send_json(&app, Method::GET, "/api/finance/fund-accounts", Some(&admin_token), None).await;
    let fa_init = funds_init.as_array().unwrap();
    let ewallet_init_obj = by_code(fa_init, "EWALLET_DELIVERY");
    let ewallet_id = ewallet_init_obj["id"].as_str().unwrap().to_string();
    let bank_id = by_code(fa_init, "BANK_ACCOUNT")["id"].as_str().unwrap().to_string();
    let init_ewallet = ewallet_init_obj["current_balance"].as_i64().unwrap();

    let (_, products) = send_json(&app, Method::GET, "/api/products", Some(&admin_token), None).await;
    let cf02 = products.as_array().unwrap().iter().find(|p| p["sku"] == "CF02").unwrap();
    let cf02_id = cf02["id"].as_str().unwrap().to_string();
    let cf02_price = cf02["base_price"].as_i64().unwrap();
    let total = cf02_price * 2;
    let card_amt = cf02_price + 5_000;
    let ewallet_amt = total - card_amt;
    assert!(ewallet_amt > 0);

    // Split payment with card + ewallet (both route to EWALLET_DELIVERY in the same DB transaction).
    let (st, order) = send_json(
        &app,
        Method::POST,
        "/api/orders",
        Some(&cashier_token),
        Some(json!({
            "channel": "take_away",
            "items": [{ "product_id": cf02_id, "quantity": 2 }],
            "payments": [
                { "method": "card", "amount": card_amt },
                { "method": "ewallet", "amount": ewallet_amt }
            ]
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let order_id = order["id"].as_str().unwrap().to_string();

    let assert_ledger_consistent = |items: &[serde_json::Value], start_bal: i64, cur_bal: i64| {
        assert!(!items.is_empty());
        assert_eq!(items[0]["balance_after"].as_i64().unwrap(), cur_bal);
        for w in items.windows(2) {
            let t_newer = chrono::DateTime::parse_from_rfc3339(w[0]["created_at"].as_str().unwrap()).unwrap();
            let t_older = chrono::DateTime::parse_from_rfc3339(w[1]["created_at"].as_str().unwrap()).unwrap();
            assert!(
                t_newer > t_older,
                "expected strictly monotonic created_at DESC: {} <= {}",
                t_newer,
                t_older
            );
        }
        let mut running = start_bal;
        for row in items.iter().rev() {
            let amt = row["amount"].as_i64().unwrap();
            let tx_type = row["tx_type"].as_str().unwrap();
            if matches!(tx_type, "inflow" | "transfer_in") {
                running += amt;
            } else {
                running -= amt;
            }
            assert_eq!(row["balance_after"].as_i64().unwrap(), running);
        }
        assert_eq!(running, cur_bal);
    };

    let (_, funds_after_pay) = send_json(&app, Method::GET, "/api/finance/fund-accounts", Some(&admin_token), None).await;
    let cur_after_pay = by_code(funds_after_pay.as_array().unwrap(), "EWALLET_DELIVERY")["current_balance"].as_i64().unwrap();
    assert_eq!(cur_after_pay, init_ewallet + total);
    let (st, tx_pay) = send_json(
        &app,
        Method::GET,
        &format!("/api/finance/transactions?fund_account_id={}&page_size=50", ewallet_id),
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let pay_items = tx_pay["items"].as_array().unwrap();
    assert_eq!(pay_items.len(), 2);
    assert_ledger_consistent(pay_items, init_ewallet, cur_after_pay);

    // Refund the split order (two outflows on EWALLET_DELIVERY in the same DB transaction).
    let (st, _) = send_json(
        &app,
        Method::POST,
        &format!("/api/orders/{}/refund", order_id),
        Some(&manager_token),
        Some(json!({ "reason": "Test thứ tự sổ quỹ TC-P5-068" })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);

    let (_, funds_after_refund) = send_json(&app, Method::GET, "/api/finance/fund-accounts", Some(&admin_token), None).await;
    let cur_after_refund = by_code(funds_after_refund.as_array().unwrap(), "EWALLET_DELIVERY")["current_balance"].as_i64().unwrap();
    assert_eq!(cur_after_refund, init_ewallet);
    let (st, tx_refund) = send_json(
        &app,
        Method::GET,
        &format!("/api/finance/transactions?fund_account_id={}&page_size=50", ewallet_id),
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let refund_items = tx_refund["items"].as_array().unwrap();
    assert_eq!(refund_items.len(), 4);
    assert_ledger_consistent(refund_items, init_ewallet, cur_after_refund);

    // Immediate transfer and manual transaction must also stay strictly monotonic.
    let (st, _) = send_json(
        &app,
        Method::POST,
        "/api/finance/fund-accounts/transfer",
        Some(&admin_token),
        Some(json!({
            "from_account_id": ewallet_id,
            "to_account_id": bank_id,
            "amount": 100_000,
            "note": "Đối soát sau hoàn tiền"
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let (st, _) = send_json(
        &app,
        Method::POST,
        "/api/finance/transactions/manual",
        Some(&admin_token),
        Some(json!({
            "fund_account_id": ewallet_id,
            "tx_type": "inflow",
            "amount": 25_000,
            "note": "Điều chỉnh thủ công"
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);

    let (_, funds_final) = send_json(&app, Method::GET, "/api/finance/fund-accounts", Some(&admin_token), None).await;
    let cur_final = by_code(funds_final.as_array().unwrap(), "EWALLET_DELIVERY")["current_balance"].as_i64().unwrap();
    assert_eq!(cur_final, init_ewallet - 100_000 + 25_000);
    let (st, tx_final) = send_json(
        &app,
        Method::GET,
        &format!("/api/finance/transactions?fund_account_id={}&page_size=50", ewallet_id),
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let final_items = tx_final["items"].as_array().unwrap();
    assert_eq!(final_items.len(), 6);
    assert_ledger_consistent(final_items, init_ewallet, cur_final);
}

// ======================================================================
// Phase 6: QR Order, SQLite Backup/Verify/Download, Rate Limit & Headers
// ======================================================================

struct TempDirGuard {
    path: std::path::PathBuf,
}

impl TempDirGuard {
    fn new(prefix: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("{}-{}", prefix, uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        Self { path: dir }
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

#[tokio::test]
async fn phase6_qr_order_public_menu_submit_approve_reject_and_token_rotate_work() {
    let (app, _db) = setup_app().await;
    let admin_token = login_with_password(&app, "admin", "admin123").await;
    let manager_token = login_with_password(&app, "manager", "manager123").await;
    let cashier_token = login_with_password(&app, "cashier", "cashier123").await;
    let barista_token = login_with_password(&app, "barista", "barista123").await;

    // 1. All seeded tables automatically have qr_token
    let (st, tables) = send_json(&app, Method::GET, "/api/tables", Some(&admin_token), None).await;
    assert_eq!(st, StatusCode::OK);
    let arr = tables.as_array().unwrap();
    assert!(arr.len() >= 2);
    let t1_id = arr[0]["id"].as_str().unwrap().to_string();
    let t1_qr = arr[0]["qr_token"].as_str().unwrap().to_string();
    let t2_qr = arr[1]["qr_token"].as_str().unwrap().to_string();
    assert_eq!(t1_qr.len(), 32);
    assert_ne!(t1_qr, t2_qr);

    // 2. Mark one product out_of_stock and confirm it is hidden from public QR menu
    let (st, products) = send_json(&app, Method::GET, "/api/products", Some(&admin_token), None).await;
    assert_eq!(st, StatusCode::OK);
    let prod_list = products.as_array().unwrap();
    let avail_prod = prod_list
        .iter()
        .find(|p| p["status"] == "available" && p["modifier_group_ids"].as_array().map(|a| a.is_empty()).unwrap_or(true))
        .unwrap_or(&prod_list[0]);
    let avail_id = avail_prod["id"].as_str().unwrap().to_string();
    let expected_base_price = avail_prod["base_price"].as_i64().unwrap();
    let default_variant_adj = avail_prod["variants"]
        .as_array()
        .and_then(|vs| vs.iter().find(|v| v["is_default"] == true).or_else(|| vs.first()))
        .and_then(|v| v["price_adjustment"].as_i64())
        .unwrap_or(0);
    let default_variant_id = avail_prod["variants"]
        .as_array()
        .and_then(|vs| vs.iter().find(|v| v["is_default"] == true).or_else(|| vs.first()))
        .and_then(|v| v["id"].as_str())
        .map(ToOwned::to_owned);

    let oos_prod = prod_list.iter().find(|p| p["id"].as_str().unwrap() != avail_id).unwrap();
    let oos_id = oos_prod["id"].as_str().unwrap().to_string();
    let (st, _) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/products/{}/status", oos_id),
        Some(&admin_token),
        Some(json!({ "status": "out_of_stock" })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);

    // Invalid token -> 404
    let (st, _) = send_json(&app, Method::GET, "/api/public/qr/invalid-token-xyz/menu", None, None).await;
    assert_eq!(st, StatusCode::NOT_FOUND);

    // Public menu -> 200, no sensitive fields, no out_of_stock product
    let (st, menu) = send_json(&app, Method::GET, &format!("/api/public/qr/{}/menu", t1_qr), None, None).await;
    assert_eq!(st, StatusCode::OK);
    assert!(menu["store"]["store_name"].as_str().is_some());
    assert!(menu["store"].get("bank_account_no").is_none());
    let pub_products = menu["products"].as_array().unwrap();
    assert!(!pub_products.iter().any(|p| p["id"] == oos_id));
    let sample_p = &pub_products[0];
    assert!(sample_p.get("unit_cost").is_none());
    assert!(sample_p.get("stock_qty").is_none());

    // Required modifier options if the chosen product has required groups
    let mod_groups = menu["modifier_groups"].as_array().unwrap();
    let mut required_mod_ids: Vec<String> = Vec::new();
    let mut required_mod_adj: i64 = 0;
    if let Some(gids) = avail_prod["modifier_group_ids"].as_array() {
        for gid in gids {
            if let Some(g) = mod_groups.iter().find(|g| g["id"] == *gid && g["is_required"] == true) {
                if let Some(first_opt) = g["options"].as_array().and_then(|o| o.first()) {
                    required_mod_ids.push(first_opt["id"].as_str().unwrap().to_string());
                    required_mod_adj += first_opt["price_adjustment"].as_i64().unwrap_or(0);
                }
            }
        }
    }
    let expected_unit = (expected_base_price + default_variant_adj + required_mod_adj).max(0);

    // Empty items rejected -> 400
    let (st, _) = send_json(
        &app,
        Method::POST,
        &format!("/api/public/qr/{}/orders", t1_qr),
        None,
        Some(json!({ "customer_name": "An", "items": [] })),
    )
    .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);

    // 3. Submit request 1 with spoofed client unit_price & estimated_total -> server recalculates
    let (st, req1) = send_json(
        &app,
        Method::POST,
        &format!("/api/public/qr/{}/orders", t1_qr),
        None,
        Some(json!({
            "customer_name": "Nguyễn Văn An",
            "customer_phone": "0901234567",
            "notes": "Ít ngọt",
            "estimated_total": 1,
            "items": [{
                "product_id": avail_id,
                "variant_id": default_variant_id,
                "modifier_option_ids": required_mod_ids,
                "quantity": 2,
                "unit_price": 1,
                "notes": "Ly đá riêng"
            }]
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED, "submit qr order failed: {:?}", req1);
    let req1_id = req1["id"].as_str().unwrap().to_string();
    assert!(req1["request_code"].as_str().unwrap().starts_with("QR-"));
    assert_eq!(req1["status"], "pending");
    assert_eq!(req1["estimated_total"].as_i64().unwrap(), expected_unit * 2);

    // 4. Anti-IDOR: table 2 token cannot inspect table 1 request
    let (st, _) = send_json(
        &app,
        Method::GET,
        &format!("/api/public/qr/{}/requests/{}", t2_qr, req1_id),
        None,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::NOT_FOUND);

    // Table 1 token can inspect its own request
    let (st, req1_pub) = send_json(
        &app,
        Method::GET,
        &format!("/api/public/qr/{}/requests/{}", t1_qr, req1_id),
        None,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(req1_pub["status"], "pending");

    // 5. RBAC checks
    let (st, _) = send_json(&app, Method::GET, "/api/qr-orders", Some(&barista_token), None).await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    let (st, _) = send_json(
        &app,
        Method::POST,
        &format!("/api/tables/{}/qr-token/rotate", t1_id),
        Some(&cashier_token),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);

    // 6. Cashier approves request 1 -> creates new dine_in order & marks table occupied
    let (st, pending_list) = send_json(&app, Method::GET, "/api/qr-orders?status=pending", Some(&cashier_token), None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(pending_list.as_array().unwrap().len(), 1);

    let (st, app1) = send_json(
        &app,
        Method::POST,
        &format!("/api/qr-orders/{}/approve", req1_id),
        Some(&cashier_token),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "approve 1 failed: {:?}", app1);
    assert_eq!(app1["created_new_order"], true);
    let created_order_id = app1["order"]["id"].as_str().unwrap().to_string();
    let created_invoice = app1["order"]["invoice_number"].as_str().unwrap().to_string();
    assert!(created_invoice.starts_with("HD-"));
    assert_eq!(app1["order"]["channel"], "dine_in");
    assert_eq!(app1["order"]["subtotal"].as_i64().unwrap(), expected_unit * 2);

    // Public status now reflects approved + invoice_number
    let (st, req1_after) = send_json(
        &app,
        Method::GET,
        &format!("/api/public/qr/{}/requests/{}", t1_qr, req1_id),
        None,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(req1_after["status"], "approved");
    assert_eq!(req1_after["invoice_number"], created_invoice);

    // Re-approving returns 409 Conflict
    let (st, _) = send_json(
        &app,
        Method::POST,
        &format!("/api/qr-orders/{}/approve", req1_id),
        Some(&cashier_token),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::CONFLICT);

    // 7. Submit & approve request 2 on SAME table -> appends to existing open order
    let (st, req2) = send_json(
        &app,
        Method::POST,
        &format!("/api/public/qr/{}/orders", t1_qr),
        None,
        Some(json!({
            "items": [{
                "product_id": avail_id,
                "variant_id": default_variant_id,
                "modifier_option_ids": required_mod_ids,
                "quantity": 1,
                "notes": "Gọi thêm"
            }]
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let req2_id = req2["id"].as_str().unwrap().to_string();

    let (st, app2) = send_json(
        &app,
        Method::POST,
        &format!("/api/qr-orders/{}/approve", req2_id),
        Some(&manager_token),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(app2["created_new_order"], false);
    assert_eq!(app2["order"]["id"], created_order_id);
    assert_eq!(app2["order"]["subtotal"].as_i64().unwrap(), expected_unit * 3);

    // 8. Submit request 3 & test reject validation (empty reason -> 400, valid -> rejected)
    let (st, req3) = send_json(
        &app,
        Method::POST,
        &format!("/api/public/qr/{}/orders", t1_qr),
        None,
        Some(json!({
            "items": [{
                "product_id": avail_id,
                "variant_id": default_variant_id,
                "modifier_option_ids": required_mod_ids,
                "quantity": 1
            }]
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let req3_id = req3["id"].as_str().unwrap().to_string();

    let (st, _) = send_json(
        &app,
        Method::POST,
        &format!("/api/qr-orders/{}/reject", req3_id),
        Some(&cashier_token),
        Some(json!({ "reason": "   " })),
    )
    .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);

    let (st, rej3) = send_json(
        &app,
        Method::POST,
        &format!("/api/qr-orders/{}/reject", req3_id),
        Some(&cashier_token),
        Some(json!({ "reason": "Khách đổi ý" })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(rej3["status"], "rejected");
    assert_eq!(rej3["reject_reason"], "Khách đổi ý");

    let (st, req3_pub) = send_json(
        &app,
        Method::GET,
        &format!("/api/public/qr/{}/requests/{}", t1_qr, req3_id),
        None,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(req3_pub["status"], "rejected");
    assert_eq!(req3_pub["reject_reason"], "Khách đổi ý");

    // 9. Rotate QR token -> old token stops working (404), new token works (200)
    let (st, rotated) = send_json(
        &app,
        Method::POST,
        &format!("/api/tables/{}/qr-token/rotate", t1_id),
        Some(&manager_token),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let new_qr = rotated["qr_token"].as_str().unwrap().to_string();
    assert_ne!(new_qr, t1_qr);

    let (st, _) = send_json(&app, Method::GET, &format!("/api/public/qr/{}/menu", t1_qr), None, None).await;
    assert_eq!(st, StatusCode::NOT_FOUND);
    let (st, _) = send_json(&app, Method::GET, &format!("/api/public/qr/{}/menu", new_qr), None, None).await;
    assert_eq!(st, StatusCode::OK);
}

#[tokio::test]
async fn phase6_sqlite_backup_vacuum_into_verify_download_and_delete_work() {
    let tmp = TempDirGuard::new("cafe-p6-backup");
    let db_path = tmp.path.join("test-cafe.db");
    let backup_dir = tmp.path.join("backups");

    let mut cfg = Config::for_test();
    cfg.database_url = format!("sqlite://{}?mode=rwc", db_path.to_string_lossy());
    cfg.backup_dir = backup_dir.to_string_lossy().to_string();

    let db = DbPool::connect(&cfg.database_url).await.unwrap();
    db.run_migrations().await.unwrap();
    db.seed_demo_data_if_empty(&cfg.store_timezone).await.unwrap();
    let app = create_router(db, cfg);

    let admin_token = login_with_password(&app, "admin", "admin123").await;
    let manager_token = login_with_password(&app, "manager", "manager123").await;
    let cashier_token = login_with_password(&app, "cashier", "cashier123").await;

    // 1. Admin ONLY RBAC
    for tok in [&manager_token, &cashier_token] {
        let (st, _) = send_json(&app, Method::GET, "/api/system/info", Some(tok), None).await;
        assert_eq!(st, StatusCode::FORBIDDEN);
        let (st, _) = send_json(&app, Method::GET, "/api/system/backups", Some(tok), None).await;
        assert_eq!(st, StatusCode::FORBIDDEN);
        let (st, _) = send_json(&app, Method::POST, "/api/system/backups", Some(tok), Some(json!({}))).await;
        assert_eq!(st, StatusCode::FORBIDDEN);
    }

    // 2. System info
    let (st, info) = send_json(&app, Method::GET, "/api/system/info", Some(&admin_token), None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(info["db_driver"], "sqlite");
    assert_eq!(info["security_headers_enabled"], true);
    assert_eq!(info["total_backups"], 0);

    // 3. Create hot SQLite backup via VACUUM INTO
    let (st, created) = send_json(
        &app,
        Method::POST,
        "/api/system/backups",
        Some(&admin_token),
        Some(json!({ "note": "Sao lưu kiểm thử Phase 6" })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED, "backup create failed: {:?}", created);
    let backup_id = created["id"].as_str().unwrap().to_string();
    let filename = created["filename"].as_str().unwrap().to_string();
    assert!(filename.ends_with(".db"), "expected .db snapshot, got {}", filename);
    assert_eq!(created["file_exists"], true);
    assert!(created["size_bytes"].as_i64().unwrap() > 0);

    // 4. Verify integrity via read-only PRAGMA integrity_check
    let (st, verify) = send_json(
        &app,
        Method::POST,
        &format!("/api/system/backups/{}/verify", backup_id),
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "verify failed: {:?}", verify);
    assert_eq!(verify["ok"], true);
    assert_eq!(verify["file_exists"], true);
    assert!(verify["table_count"].as_i64().unwrap() >= 25);

    // 5. Path traversal defense helper check
    assert!(
        crate::db::backups::resolve_existing_backup_path(&backup_dir.to_string_lossy(), "../test-cafe.db").is_err()
    );

    // 6. Download streams valid SQLite file with attachment header
    let req = Request::builder()
        .method(Method::GET)
        .uri(format!("/api/system/backups/{}/download", backup_id))
        .header(header::AUTHORIZATION, format!("Bearer {}", admin_token))
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let cd = resp
        .headers()
        .get(header::CONTENT_DISPOSITION)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    assert!(cd.contains("attachment;") && cd.contains(&filename), "bad Content-Disposition: {}", cd);
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    assert!(bytes.starts_with(b"SQLite format 3\0"));

    // 7. Delete removes file + record
    let (st, _) = send_json(
        &app,
        Method::DELETE,
        &format!("/api/system/backups/{}", backup_id),
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::NO_CONTENT);
    assert!(!backup_dir.join(&filename).exists());

    let (st, list_after) = send_json(&app, Method::GET, "/api/system/backups", Some(&admin_token), None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(list_after.as_array().unwrap().len(), 0);
}

#[tokio::test]
async fn phase6_rate_limit_and_security_headers_work() {
    let mut cfg = Config::for_test();
    cfg.auth_rate_limit_per_min = 3;
    let db = DbPool::connect(&cfg.database_url).await.unwrap();
    db.run_migrations().await.unwrap();
    db.seed_demo_data_if_empty(&cfg.store_timezone).await.unwrap();
    let app = create_router(db, cfg);

    let send_with_ip = |method: Method, uri: &str, ip: &str, body: Option<Value>| {
        let app_clone = app.clone();
        let uri_s = uri.to_string();
        let ip_s = ip.to_string();
        async move {
            let builder = Request::builder()
                .method(method)
                .uri(&uri_s)
                .header("x-forwarded-for", &ip_s);
            let req = match body {
                Some(val) => builder
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(val.to_string()))
                    .unwrap(),
                None => builder.body(Body::empty()).unwrap(),
            };
            let resp = app_clone.oneshot(req).await.unwrap();
            let status = resp.status();
            let headers = resp.headers().clone();
            let bytes = resp.into_body().collect().await.unwrap().to_bytes();
            let json_val: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
            (status, headers, json_val)
        }
    };

    let assert_sec_headers = |headers: &axum::http::HeaderMap| {
        assert_eq!(
            headers.get(header::X_CONTENT_TYPE_OPTIONS).and_then(|v| v.to_str().ok()),
            Some("nosniff")
        );
        assert_eq!(
            headers.get(header::X_FRAME_OPTIONS).and_then(|v| v.to_str().ok()),
            Some("DENY")
        );
        assert_eq!(
            headers.get(header::REFERRER_POLICY).and_then(|v| v.to_str().ok()),
            Some("strict-origin-when-cross-origin")
        );
    };

    // Health check always includes security headers and is NOT rate limited
    let (st, h, _) = send_with_ip(Method::GET, "/api/health", "10.0.0.42", None).await;
    assert_eq!(st, StatusCode::OK);
    assert_sec_headers(&h);

    // First 3 requests from 10.0.0.42 pass rate limiter (401 because wrong password)
    for _ in 0..3 {
        let (st, h, _) = send_with_ip(
            Method::POST,
            "/api/auth/login",
            "10.0.0.42",
            Some(json!({ "username": "admin", "password": "wrong" })),
        )
        .await;
        assert_eq!(st, StatusCode::UNAUTHORIZED);
        assert_sec_headers(&h);
    }

    // 4th request from 10.0.0.42 -> 429 Too Many Requests + Retry-After + Vietnamese error + security headers
    let (st, h, body) = send_with_ip(
        Method::POST,
        "/api/auth/login",
        "10.0.0.42",
        Some(json!({ "username": "admin", "password": "wrong" })),
    )
    .await;
    assert_eq!(st, StatusCode::TOO_MANY_REQUESTS);
    assert_sec_headers(&h);
    let retry_after = h
        .get(header::RETRY_AFTER)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(0);
    assert!(retry_after >= 1);
    assert!(body["error"].as_str().unwrap_or("").contains("Quá nhiều yêu cầu"));

    // Public QR endpoint also rate-limited for same IP
    let (st, h, _) = send_with_ip(Method::GET, "/api/public/qr/any-token/menu", "10.0.0.42", None).await;
    assert_eq!(st, StatusCode::TOO_MANY_REQUESTS);
    assert_sec_headers(&h);

    // Different IP is unaffected
    let (st, h, _) = send_with_ip(
        Method::POST,
        "/api/auth/login",
        "10.0.0.99",
        Some(json!({ "username": "admin", "password": "wrong" })),
    )
    .await;
    assert_eq!(st, StatusCode::UNAUTHORIZED);
    assert_sec_headers(&h);
}
