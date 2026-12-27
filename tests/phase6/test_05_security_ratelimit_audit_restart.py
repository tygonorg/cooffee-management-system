"""TC-P6-052..064: Security headers, rate limiter (429), graceful shutdown, audit logs, constraints, regression & restart."""

from __future__ import annotations

import secrets
import shutil
import signal
import sqlite3
import subprocess
import tempfile
from pathlib import Path
from typing import Any, Dict, Optional

from common import (
    DEMO_ACCOUNTS,
    DEV_BACKUP_DIR,
    DEV_DB_PATH,
    HttpClient,
    SkipTest,
    TestContext,
    TestRunner,
    assert_eq,
    assert_error_json,
    assert_no_secret_leak_json,
    assert_security_headers,
    assert_status,
    assert_true,
    find_audit_logs,
    guard_not_dev_path,
    iter_all_audit_logs,
    list_all_tables,
    make_phase6_backend,
    open_sqlite_rw_temp,
    parse_audit_details,
    pick_free_port,
)


def run(runner: TestRunner, ctx: TestContext) -> None:
    group = "Security, Rate Limit & Hardening"
    rl_state: Dict[str, Any] = {"backend": None, "client": None, "admin_tok": None, "qr_tok": None}

    def _ensure_rl_backend() -> Dict[str, Any]:
        if rl_state["backend"] is not None:
            return rl_state
        if ctx.mode != "spawned":
            raise SkipTest("Chỉ chạy ở chế độ spawned để khởi động backend phụ AUTH_RATE_LIMIT_PER_MIN=3.")
        rl_port = pick_free_port(18093)
        rl_dir = Path(tempfile.mkdtemp(prefix="cafe_p6_qa_rl_"))
        guard_not_dev_path(rl_dir / "rl.db", "rl_db")
        guard_not_dev_path(rl_dir / "backups", "rl_backups")
        rl_secret = f"qa-p6-rl-{secrets.token_hex(16)}"
        rl_backend = make_phase6_backend(
            port=rl_port,
            jwt_secret=rl_secret,
            binary_path=ctx.binary_path,
            seed_demo_data=True,
            startup_timeout=ctx.startup_timeout,
            keep_temp=ctx.keep_temp,
            temp_dir=rl_dir,
            db_name="rl.db",
            auth_rate_limit_per_min=3,
        )
        rl_backend.start()
        rl_client = HttpClient(rl_backend.base_url)
        # Use dedicated IP 192.0.2.99 for bootstrap setup so loopback / 203.0.113.10 stay untouched
        r_login = rl_client.request(
            "POST",
            "/api/auth/login",
            json_body={"username": "admin", "password": DEMO_ACCOUNTS[0]["password"]},
            headers={"X-Forwarded-For": "192.0.2.99"},
        )
        assert_status(r_login, 200, "RL auxiliary backend admin login")
        admin_tok = r_login.json_body["token"]
        r_tables = rl_client.request("GET", "/api/tables", token=admin_tok)
        assert_status(r_tables, 200, "RL auxiliary backend GET /api/tables")
        rl_state.update(
            {
                "backend": rl_backend,
                "client": rl_client,
                "admin_tok": admin_tok,
                "qr_tok": r_tables.json_body[0]["qr_token"],
            }
        )
        return rl_state

    def _cleanup_rl_backend() -> None:
        be = rl_state.get("backend")
        if be is not None:
            be.cleanup()
            rl_state["backend"] = None

    def tc_052() -> None:
        tokens = ctx.ensure_demo_tokens()
        tables = list_all_tables(ctx, role="admin", include_inactive=False)
        qr_tok = tables[0]["qr_token"]

        checks = [
            ("GET /api/health (200)", ctx.client.request("GET", "/api/health"), 200),
            ("GET public menu (200)", ctx.client.request("GET", f"/api/public/qr/{qr_tok}/menu"), 200),
            ("GET public menu invalid (404)", ctx.client.request("GET", "/api/public/qr/invalid-tok/menu"), 404),
            ("GET /api/auth/me unauth (401)", ctx.client.request("GET", "/api/auth/me"), 401),
            ("GET /api/auth/me admin (200)", ctx.client.request("GET", "/api/auth/me", token=tokens["admin"]), 200),
            ("GET /api/system/info cashier (403)", ctx.client.request("GET", "/api/system/info", token=tokens["cashier"]), 403),
            ("GET /api/system/info admin (200)", ctx.client.request("GET", "/api/system/info", token=tokens["admin"]), 200),
        ]
        for label, resp, expected_status in checks:
            assert_status(resp, expected_status, label)
            assert_security_headers(resp, label)

    def tc_053() -> None:
        if ctx.mode != "spawned":
            raise SkipTest("Chỉ kiểm chứng AUTH_RATE_LIMIT_PER_MIN=0 mặc định trên backend spawned.")
        for i in range(10):
            r = ctx.client.request(
                "POST",
                "/api/auth/login",
                json_body={"username": "admin", "password": "wrong-password-check"},
                headers={"X-Forwarded-For": "198.51.100.77"},
            )
            assert_true(r.status != 429, f"Khi rate limit=0 không được trả 429 (lần {i + 1})")
            assert_status(r, 401, f"bad password lần {i + 1}")

    def tc_064() -> None:
        s = _ensure_rl_backend()
        r = s["client"].request("GET", "/api/system/info", token=s["admin_tok"])
        assert_status(r, 200, "RL auxiliary /api/system/info")
        assert_eq(r.json_body["auth_rate_limit_per_min"], 3, "auth_rate_limit_per_min phải = 3")
        assert_eq(
            Path(r.json_body["backup_dir"]).resolve(),
            s["backend"].backup_dir.resolve(),
            "RL auxiliary backup_dir phải cô lập",
        )

    def tc_054() -> None:
        s = _ensure_rl_backend()
        rl_client: HttpClient = s["client"]
        # Real loopback ConnectInfo (no X-Forwarded-For / X-Real-IP headers)
        for i in range(3):
            r = rl_client.request(
                "POST",
                "/api/auth/login",
                json_body={"username": "admin", "password": "wrong-rl-password"},
            )
            assert_status(r, 401, f"RL loopback login lần {i + 1}/3 phải xử lý bình thường (401)")
        r4 = rl_client.request(
            "POST",
            "/api/auth/login",
            json_body={"username": "admin", "password": "wrong-rl-password"},
        )
        assert_status(r4, 429, "RL loopback login lần 4 phải trả 429 Too Many Requests")
        retry_after = r4.header("Retry-After")
        assert_true(
            retry_after is not None and retry_after.isdigit() and 1 <= int(retry_after) <= 60,
            f"Retry-After không hợp lệ: {retry_after!r}",
        )
        err = assert_error_json(r4, "429 JSON error")
        assert_true(
            "quá nhiều yêu cầu" in err.lower(),
            f"Thông báo lỗi 429 phải tiếng Việt rõ ràng: {err!r}",
        )
        assert_security_headers(r4, "429 rate-limited response")

    def tc_055() -> None:
        s = _ensure_rl_backend()
        rl_client: HttpClient = s["client"]
        qr_tok: str = s["qr_tok"]
        ip_a = {"X-Forwarded-For": "203.0.113.10"}
        ip_b = {"X-Forwarded-For": "203.0.113.11"}
        ip_real = {"X-Real-IP": "198.51.100.20"}

        # Consume 3 requests on IP A across /auth/login (2) + /auth/pin-login (1)
        assert_status(
            rl_client.request("POST", "/api/auth/login", json_body={"username": "admin", "password": "bad"}, headers=ip_a),
            401,
            "IP A req 1",
        )
        assert_status(
            rl_client.request("POST", "/api/auth/login", json_body={"username": "admin", "password": "bad"}, headers=ip_a),
            401,
            "IP A req 2",
        )
        assert_status(
            rl_client.request("POST", "/api/auth/pin-login", json_body={"pin": "9999"}, headers=ip_a),
            401,
            "IP A req 3 (pin-login)",
        )
        # 4th on public QR menu must share IP bucket -> 429
        r_qr_blocked = rl_client.request("GET", f"/api/public/qr/{qr_tok}/menu", headers=ip_a)
        assert_status(r_qr_blocked, 429, "IP A public QR phải dùng chung bucket và bị 429")
        # IP B is unaffected
        r_b = rl_client.request("GET", f"/api/public/qr/{qr_tok}/menu", headers=ip_b)
        assert_status(r_b, 200, "IP B riêng không bị ảnh hưởng bởi IP A")
        # /api/health is NOT rate-limited even from blocked IP A
        r_health = rl_client.request("GET", "/api/health", headers=ip_a)
        assert_status(r_health, 200, "/api/health không bị rate-limit")
        # X-Real-IP fallback works independently
        for i in range(3):
            r_xri = rl_client.request("GET", f"/api/public/qr/{qr_tok}/menu", headers=ip_real)
            assert_status(r_xri, 200, f"X-Real-IP req {i + 1}/3")
        r_xri_4 = rl_client.request("GET", f"/api/public/qr/{qr_tok}/menu", headers=ip_real)
        assert_status(r_xri_4, 429, "X-Real-IP req 4 phải 429")

    def tc_056() -> None:
        s = _ensure_rl_backend()
        be = s["backend"]
        proc: Optional[subprocess.Popen[bytes]] = be.process
        assert_true(proc is not None and proc.poll() is None, "RL auxiliary process phải đang chạy")
        import os

        os.killpg(os.getpgid(proc.pid), signal.SIGTERM)
        exit_code = proc.wait(timeout=8)
        assert_eq(exit_code, 0, f"Graceful shutdown SIGTERM phải thoát exit_code=0, got {exit_code}")
        log_tail = be.read_log_tail(max_chars=4000)
        assert_true("SIGTERM" in log_tail, f"Log thiếu tín hiệu SIGTERM: {log_tail!r}")
        assert_true("tắt an toàn" in log_tail, f"Log thiếu thông điệp 'tắt an toàn': {log_tail!r}")

    def tc_057() -> None:
        admin_tok = ctx.ensure_demo_tokens()["admin"]
        logs = list(iter_all_audit_logs(ctx.client, admin_tok))
        rot_logs = find_audit_logs(logs, action="table.qr_token.rotate")
        app_logs = find_audit_logs(logs, action="qr_order.approve")
        rej_logs = find_audit_logs(logs, action="qr_order.reject")
        assert_true(len(rot_logs) >= 1, "Thiếu audit table.qr_token.rotate")
        assert_true(len(app_logs) >= 2, f"Cần >= 2 audit qr_order.approve (A & B), thực tế {len(app_logs)}")
        assert_true(len(rej_logs) >= 1, "Thiếu audit qr_order.reject")

        app_flags = {parse_audit_details(e).get("created_new_order") for e in app_logs}
        assert_true(True in app_flags and False in app_flags, f"Audit approve phải ghi cả true và false: {app_flags}")
        for e in app_logs:
            d = parse_audit_details(e)
            assert_true(bool(d.get("approved_order_id")) and bool(d.get("invoice_number")), f"Audit approve thiếu thông tin đơn: {d}")
        for e in rej_logs:
            d = parse_audit_details(e)
            assert_true(bool(d.get("reject_reason")), f"Audit reject thiếu reject_reason: {d}")

    def tc_058() -> None:
        admin_tok = ctx.ensure_demo_tokens()["admin"]
        logs = list(iter_all_audit_logs(ctx.client, admin_tok))
        create_logs = find_audit_logs(logs, action="system.backup.create")
        delete_logs = find_audit_logs(logs, action="system.backup.delete")
        assert_true(len(create_logs) >= 1, "Thiếu audit system.backup.create")
        assert_true(len(delete_logs) >= 1, "Thiếu audit system.backup.delete")
        for e in create_logs:
            d = parse_audit_details(e)
            assert_true(bool(d.get("filename")) and int(d.get("size_bytes", 0)) > 0, f"Audit backup create thiếu chi tiết: {d}")
        for e in delete_logs:
            d = parse_audit_details(e)
            assert_true(bool(d.get("filename")), f"Audit backup delete thiếu filename: {d}")

    def tc_059() -> None:
        admin_tok = ctx.ensure_demo_tokens()["admin"]
        forbidden = [acc["password"] for acc in DEMO_ACCOUNTS] + [acc["pin"] for acc in DEMO_ACCOUNTS]
        if ctx.jwt_secret:
            forbidden.append(ctx.jwt_secret)
        tables = list_all_tables(ctx, role="admin", include_inactive=False)
        qr_tok = tables[0]["qr_token"]

        for label, path, tok in (
            ("system/info", "/api/system/info", admin_tok),
            ("system/backups", "/api/system/backups", admin_tok),
            ("qr-orders", "/api/qr-orders", admin_tok),
            ("tables", "/api/tables", admin_tok),
            ("public menu", f"/api/public/qr/{qr_tok}/menu", None),
        ):
            r = ctx.client.request("GET", path, token=tok)
            assert_status(r, 200, f"secret scan {label}")
            assert_no_secret_leak_json(r.json_body, label, forbidden_values=forbidden)

        logs = list(iter_all_audit_logs(ctx.client, admin_tok))
        assert_no_secret_leak_json(logs, "audit-logs", forbidden_values=forbidden)

    def tc_060() -> None:
        if ctx.mode != "spawned" or ctx.backend is None or ctx.db_path is None:
            raise SkipTest("Chỉ chạy ở chế độ spawned để kiểm tra constraints trên bản sao SQLite tạm.")
        copy_path = ctx.backend.temp_dir / f"constraints_p6_{ctx.run_id}.db"
        shutil.copy2(ctx.db_path, copy_path)
        conn = open_sqlite_rw_temp(copy_path)
        try:
            conn.execute("PRAGMA foreign_keys = ON")
            row = conn.execute("SELECT id, zone_id, qr_token FROM cafe_tables LIMIT 1").fetchone()
            assert_true(row is not None, "Thiếu bảng seed")
            tbl_id, zone_id, existing_qr = row[0], row[1], row[2]

            def _expect_integrity(sql: str, params: tuple, label: str) -> None:
                try:
                    conn.execute(sql, params)
                    conn.rollback()
                except sqlite3.IntegrityError:
                    conn.rollback()
                    return
                raise AssertionError(f"Kỳ vọng IntegrityError cho: {label}")

            _expect_integrity(
                "INSERT INTO cafe_tables (id, zone_id, name, capacity, status, sort_order, is_active, qr_token, created_at, updated_at) "
                "VALUES ('dup-qr', ?, 'Dup', 2, 'available', 1, 1, ?, '2026-12-27T00:00:00Z', '2026-12-27T00:00:00Z')",
                (zone_id, existing_qr),
                "duplicate cafe_tables.qr_token",
            )
            _expect_integrity(
                "INSERT INTO qr_order_requests (id, request_code, table_id, status, items_json, estimated_total, created_at) "
                "VALUES ('bad-st', 'QR-TEST-0001', ?, 'invalid', '[]', 0, '2026-12-27T00:00:00Z')",
                (tbl_id,),
                "qr_order_requests invalid status CHECK",
            )
            _expect_integrity(
                "INSERT INTO qr_order_requests (id, request_code, table_id, status, items_json, estimated_total, created_at) "
                "VALUES ('neg-tot', 'QR-TEST-0002', ?, 'pending', '[]', -1, '2026-12-27T00:00:00Z')",
                (tbl_id,),
                "qr_order_requests estimated_total < 0 CHECK",
            )
            _expect_integrity(
                "INSERT INTO backup_records (id, filename, driver, size_bytes, created_at) "
                "VALUES ('bad-drv', 'f1.db', 'mysql', 10, '2026-12-27T00:00:00Z')",
                (),
                "backup_records invalid driver CHECK",
            )
            _expect_integrity(
                "INSERT INTO backup_records (id, filename, driver, size_bytes, created_at) "
                "VALUES ('neg-sz', 'f2.db', 'sqlite', -5, '2026-12-27T00:00:00Z')",
                (),
                "backup_records size_bytes < 0 CHECK",
            )
            conn.execute(
                "INSERT INTO backup_records (id, filename, driver, size_bytes, created_at) "
                "VALUES ('bk-uniq-1', 'uniq-p6.db', 'sqlite', 10, '2026-12-27T00:00:00Z')"
            )
            conn.commit()
            _expect_integrity(
                "INSERT INTO backup_records (id, filename, driver, size_bytes, created_at) "
                "VALUES ('bk-uniq-2', 'uniq-p6.db', 'sqlite', 10, '2026-12-27T00:00:00Z')",
                (),
                "backup_records duplicate filename UNIQUE",
            )
            # Duplicate request_code + FK CASCADE delete cafe_tables
            conn.execute(
                "INSERT INTO cafe_tables (id, zone_id, name, capacity, status, sort_order, is_active, qr_token, created_at, updated_at) "
                "VALUES ('tmp-casc-tbl', ?, 'Casc', 2, 'available', 1, 1, '0123456789abcdef0123456789abcdef', '2026-12-27T00:00:00Z', '2026-12-27T00:00:00Z')",
                (zone_id,),
            )
            conn.execute(
                "INSERT INTO qr_order_requests (id, request_code, table_id, status, items_json, estimated_total, created_at) "
                "VALUES ('casc-qr-1', 'QR-CASC-0001', 'tmp-casc-tbl', 'pending', '[]', 0, '2026-12-27T00:00:00Z')"
            )
            conn.commit()
            _expect_integrity(
                "INSERT INTO qr_order_requests (id, request_code, table_id, status, items_json, estimated_total, created_at) "
                "VALUES ('casc-qr-2', 'QR-CASC-0001', 'tmp-casc-tbl', 'pending', '[]', 0, '2026-12-27T00:00:00Z')",
                (),
                "qr_order_requests duplicate request_code UNIQUE",
            )
            conn.execute("DELETE FROM cafe_tables WHERE id = 'tmp-casc-tbl'")
            conn.commit()
            leftover = int(conn.execute("SELECT COUNT(*) FROM qr_order_requests WHERE id = 'casc-qr-1'").fetchone()[0])
            assert_eq(leftover, 0, "Xóa cafe_tables phải CASCADE xóa qr_order_requests")
        finally:
            conn.close()
            if copy_path.exists():
                copy_path.unlink()

    def tc_061() -> None:
        admin_tok = ctx.ensure_demo_tokens()["admin"]
        regression_paths = [
            "/api/health",
            "/api/dashboard/overview",
            "/api/menu/pos",
            "/api/tables",
            "/api/kds/queue",
            "/api/shifts",
            "/api/ingredients",
            "/api/customers",
            "/api/finance/fund-accounts",
            "/api/hr/staff-profiles",
        ]
        for path in regression_paths:
            r = ctx.client.request("GET", path, token=admin_tok if path != "/api/health" else None)
            assert_status(r, 200, f"Hồi quy Phase 0-5 {path}")

    def tc_062() -> None:
        if ctx.mode != "spawned" or ctx.backend is None:
            raise SkipTest("Chỉ chạy ở chế độ spawned để kiểm tra persistence sau backend.restart().")
        admin_tok = ctx.ensure_demo_tokens()["admin"]
        before_qr = ctx.client.request("GET", "/api/qr-orders", token=admin_tok).json_body
        before_bk = ctx.client.request("GET", "/api/system/backups", token=admin_tok).json_body
        before_tables = {t["id"]: t["qr_token"] for t in list_all_tables(ctx, role="admin", include_inactive=True)}

        ctx.backend.restart()
        ctx.tokens.clear()

        admin_tok2 = ctx.ensure_demo_tokens()["admin"]
        after_qr = ctx.client.request("GET", "/api/qr-orders", token=admin_tok2).json_body
        after_bk = ctx.client.request("GET", "/api/system/backups", token=admin_tok2).json_body
        after_tables = {t["id"]: t["qr_token"] for t in list_all_tables(ctx, role="admin", include_inactive=True)}

        assert_eq(after_tables, before_tables, "qr_token các bàn phải bền vững sau restart")
        assert_eq(
            [(x["id"], x["status"], x["approved_order_id"], x["reject_reason"]) for x in after_qr],
            [(x["id"], x["status"], x["approved_order_id"], x["reject_reason"]) for x in before_qr],
            "qr_order_requests phải bền vững sau restart",
        )
        assert_eq(
            [(x["id"], x["filename"], x["file_exists"]) for x in after_bk],
            [(x["id"], x["filename"], x["file_exists"]) for x in before_bk],
            "backup_records và file vật lý phải bền vững sau restart",
        )

    def tc_063() -> None:
        if ctx.mode != "spawned" or ctx.backend is None:
            raise SkipTest("Chỉ chạy ở chế độ spawned để đối chiếu cô lập đường dẫn tạm.")
        assert_true(
            ctx.backend.db_path.resolve() != DEV_DB_PATH,
            "db_path không được trùng dev DB",
        )
        assert_true(
            ctx.backend.backup_dir.resolve() != DEV_BACKUP_DIR,
            "backup_dir không được trùng backend/data/backups",
        )
        assert_true(
            "/cafe_p6_qa_" in str(ctx.backend.backup_dir),
            f"backup_dir phải nằm trong thư mục tạm /tmp/cafe_p6_qa_*, got {ctx.backend.backup_dir}",
        )

    try:
        runner.run("TC-P6-052", group, "3 Security Headers trên mọi response (200/401/403/404)", tc_052)
        runner.run("TC-P6-053", group, "AUTH_RATE_LIMIT_PER_MIN=0 tắt rate limit ở dev/test (Spawned)", tc_053)
        runner.run("TC-P6-064", group, "system/info instance phụ báo AUTH_RATE_LIMIT_PER_MIN=3 (Spawned)", tc_064)
        runner.run("TC-P6-054", group, "Rate limiter: 3 req OK -> req 4 trả 429 + Retry-After + tiếng Việt (Spawned)", tc_054)
        runner.run("TC-P6-055", group, "Rate limiter chia sẻ IP, cô lập IP khác, X-Real-IP & miễn /api/health (Spawned)", tc_055)
        runner.run("TC-P6-056", group, "Graceful shutdown SIGTERM exit_code=0 & log sạch (Spawned)", tc_056)
        runner.run("TC-P6-057", group, "Audit logs QR (rotate, approve A/B, reject) qua details_json", tc_057)
        runner.run("TC-P6-058", group, "Audit logs Backup (create, delete) qua details_json", tc_058)
        runner.run("TC-P6-059", group, "Quét rò rỉ secret/password/PIN/jwt_secret trên toàn bộ API Phase 6", tc_059)
        runner.run("TC-P6-060", group, "Raw SQLite constraints Phase 6 (UNIQUE, CHECK, FK CASCADE, Spawned)", tc_060)
        runner.run("TC-P6-061", group, "Hồi quy nhanh 10 endpoint đại diện Phase 0-5", tc_061)
        runner.run("TC-P6-062", group, "Bền vững qr_token, qr_orders & backups sau restart() (Spawned)", tc_062)
        runner.run("TC-P6-063", group, "Xác nhận cô lập tuyệt đối khỏi backend/data/dashboard.db & backups", tc_063)
    finally:
        _cleanup_rl_backend()
