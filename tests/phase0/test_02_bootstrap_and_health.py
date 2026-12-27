"""TC-P0-001..009: Health check, CORS, auto-migration, demo seed & idempotency."""

from __future__ import annotations

import contextlib
import json
import sqlite3
from typing import Dict

from common import (
    DEMO_ACCOUNTS,
    HttpClient,
    SkipTest,
    SpawnedBackend,
    TestContext,
    TestRunner,
    assert_eq,
    assert_true,
    assert_status,
    pick_free_port,
)


def _require_spawned_db(ctx: TestContext):
    if ctx.mode != "spawned" or ctx.db_path is None or not ctx.db_path.exists():
        raise SkipTest("Chỉ chạy ở chế độ Spawned (cần truy cập file SQLite tạm)")
    return ctx.db_path


def run(runner: TestRunner, ctx: TestContext) -> None:
    group = "Health & Bootstrap"

    def tc_001() -> None:
        resp = ctx.client.request("GET", "/api/health")
        assert_status(resp, 200, "GET /api/health")
        body = resp.json_body
        assert_true(isinstance(body, dict), "Response phải là JSON object")
        assert_eq(body.get("status"), "ok", "status")
        assert_eq(body.get("app_name"), "Cafe Management System", "app_name")
        assert_true(bool(str(body.get("version", "")).strip()), "version không được rỗng")
        assert_true(
            body.get("db_driver") in ("sqlite", "postgres"),
            f"db_driver không hợp lệ: {body.get('db_driver')!r}",
        )
        assert_eq(body.get("timezone"), "Asia/Ho_Chi_Minh", "timezone")

    def tc_002() -> None:
        origin = "http://localhost:5173"
        resp = ctx.client.request("GET", "/api/health", headers={"Origin": origin})
        assert_status(resp, 200, "GET /api/health with Origin")
        acao = resp.header("Access-Control-Allow-Origin")
        assert_true(
            acao in (origin, "*"),
            f"Mong đợi Access-Control-Allow-Origin là {origin!r} hoặc '*', thực tế: {acao!r}",
        )
        preflight = ctx.client.request(
            "OPTIONS",
            "/api/auth/login",
            headers={
                "Origin": origin,
                "Access-Control-Request-Method": "POST",
                "Access-Control-Request-Headers": "content-type,authorization",
            },
        )
        assert_true(
            preflight.status in (200, 204),
            f"Preflight OPTIONS thất bại: HTTP {preflight.status}",
        )

    def tc_003() -> None:
        db_path = _require_spawned_db(ctx)
        with contextlib.closing(sqlite3.connect(str(db_path))) as conn:
            tables = {
                row[0]
                for row in conn.execute(
                    "SELECT name FROM sqlite_master WHERE type='table'"
                ).fetchall()
            }
            assert_true("_sqlx_migrations" in tables, "Thiếu bảng _sqlx_migrations")
            assert_true("items" not in tables, "Bảng mẫu cũ 'items' chưa bị xóa!")
            for required in ("users", "store_settings", "audit_logs"):
                assert_true(required in tables, f"Thiếu bảng nền tảng '{required}'")
            mig_versions = [
                str(r[0])
                for r in conn.execute(
                    "SELECT version FROM _sqlx_migrations WHERE success = 1 ORDER BY version ASC"
                ).fetchall()
            ]
            assert_true(
                "20260101000001" in mig_versions and "20261227000001" in mig_versions,
                f"Danh sách migration chưa đủ: {mig_versions}",
            )

    def tc_004() -> None:
        db_path = _require_spawned_db(ctx)
        expected: Dict[str, str] = {acc["username"]: acc["role"] for acc in DEMO_ACCOUNTS}
        with contextlib.closing(sqlite3.connect(str(db_path))) as conn:
            rows = conn.execute(
                "SELECT username, role, is_active, pin_hash IS NOT NULL FROM users"
            ).fetchall()
        assert_eq(len(rows), 4, "Số lượng user demo seed")
        actual = {}
        for username, role, is_active, has_pin in rows:
            actual[username] = role
            assert_eq(is_active, 1, f"{username}.is_active")
            assert_eq(has_pin, 1, f"{username}.has_pin")
        assert_eq(actual, expected, "Tập username/role demo")

    def tc_005() -> None:
        db_path = _require_spawned_db(ctx)
        with contextlib.closing(sqlite3.connect(str(db_path))) as conn:
            rows = conn.execute(
                "SELECT username, password_hash, pin_hash FROM users"
            ).fetchall()
        assert_eq(len(rows), 4, "Cần đủ 4 tài khoản demo")
        plain_secrets = [acc["password"] for acc in DEMO_ACCOUNTS] + [
            acc["pin"] for acc in DEMO_ACCOUNTS
        ]
        for username, pw_hash, pin_hash in rows:
            assert_true(
                isinstance(pw_hash, str) and pw_hash.startswith("$argon2"),
                f"{username}.password_hash không phải Argon2",
            )
            assert_true(
                isinstance(pin_hash, str) and pin_hash.startswith("$argon2"),
                f"{username}.pin_hash không phải Argon2",
            )
            for s in plain_secrets:
                assert_true(s not in pw_hash, f"{username}.password_hash chứa plaintext secret")
                assert_true(s not in pin_hash, f"{username}.pin_hash chứa plaintext secret")

    def tc_006() -> None:
        db_path = _require_spawned_db(ctx)
        with contextlib.closing(sqlite3.connect(str(db_path))) as conn:
            conn.row_factory = sqlite3.Row
            rows = conn.execute("SELECT * FROM store_settings").fetchall()
        assert_eq(len(rows), 1, "store_settings phải là singleton 1 dòng")
        s = dict(rows[0])
        assert_eq(s["id"], 1, "store_settings.id")
        assert_eq(s["store_name"], "Cà Phê Mộc — Flagship", "store_name")
        assert_eq(s["bank_bin"], "970422", "bank_bin")
        assert_eq(s["bank_account_no"], "0901234567", "bank_account_no")
        assert_eq(s["bank_account_name"], "NGUYEN MINH QUAN", "bank_account_name")
        assert_eq(s["vat_percent"], 0, "vat_percent")
        assert_eq(s["receipt_paper_width"], "80mm", "receipt_paper_width")
        assert_eq(s["timezone"], "Asia/Ho_Chi_Minh", "timezone")

    def tc_007() -> None:
        db_path = _require_spawned_db(ctx)
        with contextlib.closing(sqlite3.connect(str(db_path))) as conn:
            rows = conn.execute(
                "SELECT user_id, entity_type, details_json FROM audit_logs WHERE action = 'system.seed'"
            ).fetchall()
        assert_eq(len(rows), 1, "Số lượng log system.seed")
        user_id, entity_type, details_json = rows[0]
        assert_eq(user_id, None, "system.seed.user_id")
        assert_eq(entity_type, "system", "system.seed.entity_type")
        details = json.loads(details_json)
        assert_eq(details.get("seeded_users"), True, "seeded_users")
        assert_eq(details.get("seeded_settings"), True, "seeded_settings")

    def tc_008() -> None:
        db_path = _require_spawned_db(ctx)
        if ctx.backend is None:
            raise SkipTest("Không có handle backend spawned để restart")
        ctx.backend.restart()
        with contextlib.closing(sqlite3.connect(str(db_path))) as conn:
            users_count = conn.execute("SELECT COUNT(*) FROM users").fetchone()[0]
            settings_count = conn.execute("SELECT COUNT(*) FROM store_settings").fetchone()[0]
            seed_logs = conn.execute(
                "SELECT COUNT(*) FROM audit_logs WHERE action = 'system.seed'"
            ).fetchone()[0]
        assert_eq(users_count, 4, "Số user sau restart (idempotent seed)")
        assert_eq(settings_count, 1, "Số store_settings sau restart")
        assert_eq(seed_logs, 1, "Số log system.seed sau restart")

    def tc_009() -> None:
        _require_spawned_db(ctx)
        assert_true(ctx.backend is not None, "Thiếu SpawnedBackend handle")
        alt_port = pick_free_port(ctx.backend.port + 1)
        alt_backend = SpawnedBackend(
            port=alt_port,
            jwt_secret=ctx.jwt_secret or "phase0-noseed-secret-key-at-least-32",
            binary_path=ctx.binary_path,
            seed_demo_data=False,
            startup_timeout=ctx.startup_timeout,
            keep_temp=ctx.keep_temp,
        )
        with alt_backend:
            alt_client = HttpClient(alt_backend.base_url)
            health = alt_client.request("GET", "/api/health")
            assert_status(health, 200, "no-seed /api/health")
            login_resp = alt_client.request(
                "POST",
                "/api/auth/login",
                json_body={"username": "admin", "password": "admin123"},
            )
            assert_status(login_resp, 401, "no-seed admin login")
            with contextlib.closing(sqlite3.connect(str(alt_backend.db_path))) as conn:
                u_cnt = conn.execute("SELECT COUNT(*) FROM users").fetchone()[0]
                s_cnt = conn.execute("SELECT COUNT(*) FROM store_settings").fetchone()[0]
                a_cnt = conn.execute("SELECT COUNT(*) FROM audit_logs").fetchone()[0]
            assert_eq(u_cnt, 0, "users count khi SEED_DEMO_DATA=false")
            assert_eq(s_cnt, 0, "store_settings count khi SEED_DEMO_DATA=false")
            assert_eq(a_cnt, 0, "audit_logs count khi SEED_DEMO_DATA=false")

    runner.run("TC-P0-001", group, "GET /api/health trả đầy đủ metadata", tc_001)
    runner.run("TC-P0-002", group, "CORS header & preflight OPTIONS cho frontend origin", tc_002)
    runner.run("TC-P0-003", group, "Auto-migration xóa bảng items cũ & tạo 3 bảng nền tảng", tc_003)
    runner.run("TC-P0-004", group, "Auto-seed đủ 4 tài khoản demo đúng vai trò", tc_004)
    runner.run("TC-P0-005", group, "Mật khẩu & PIN seed lưu Argon2, không plaintext", tc_005)
    runner.run("TC-P0-006", group, "Auto-seed store_settings singleton tiếng Việt", tc_006)
    runner.run("TC-P0-007", group, "Auto-seed ghi đúng 1 audit log system.seed", tc_007)
    runner.run("TC-P0-008", group, "Idempotent seed khi khởi động lại server", tc_008)
    runner.run("TC-P0-009", group, "SEED_DEMO_DATA=false không tạo dữ liệu mẫu", tc_009)
