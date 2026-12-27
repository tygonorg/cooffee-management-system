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
