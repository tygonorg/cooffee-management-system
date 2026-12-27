"""TC-P2-075..080: DB integrity (idx_shifts_single_open, FK RESTRICT), secret scan, regression & restart."""

from __future__ import annotations

import shutil
import sqlite3
import tempfile
from pathlib import Path

from common import (
    SkipTest,
    TestContext,
    TestRunner,
    assert_eq,
    assert_no_secret_leak_json,
    assert_status,
    assert_true,
    guard_not_dev_db,
    iter_all_audit_logs,
    open_sqlite_readonly,
)


def run(runner: TestRunner, ctx: TestContext) -> None:
    group = "Integrity & Regression"

    def tc_075() -> None:
        if ctx.mode != "spawned" or ctx.db_path is None:
            raise SkipTest("Chỉ chạy kiểm tra raw SQLite ở chế độ spawned.")
        # Work on a throwaway copy so we never mutate the live spawned DB
        tmp_dir = Path(tempfile.mkdtemp(prefix="cafe_p2_qa_dbcopy_"))
        copy_db = tmp_dir / "copy.db"
        try:
            guard_not_dev_db(ctx.db_path)
            shutil.copy2(ctx.db_path, copy_db)
            conn = sqlite3.connect(str(copy_db))
            try:
                conn.execute("PRAGMA foreign_keys = ON;")
                tables = {
                    r[0]
                    for r in conn.execute("SELECT name FROM sqlite_master WHERE type='table'").fetchall()
                }
                assert_true("shifts" in tables, "Thiếu bảng shifts")
                assert_true("cash_movements" in tables, "Thiếu bảng cash_movements")
                cols = {
                    r[1] for r in conn.execute("PRAGMA table_info(order_items)").fetchall()
                }
                assert_true("kitchen_updated_at" in cols, "order_items thiếu cột kitchen_updated_at")

                idx_row = conn.execute(
                    "SELECT sql FROM sqlite_master WHERE type='index' AND name='idx_shifts_single_open'"
                ).fetchone()
                assert_true(idx_row is not None and idx_row[0] is not None, "Thiếu idx_shifts_single_open")
                assert_true("unique" in idx_row[0].lower(), "idx_shifts_single_open phải là UNIQUE INDEX")

                # Ensure two concurrent 'open' rows are rejected by partial unique index
                conn.execute("UPDATE shifts SET status = 'closed' WHERE status = 'open'")
                user_id = conn.execute("SELECT id FROM users LIMIT 1").fetchone()[0]
                conn.execute(
                    "INSERT INTO shifts (id, shift_code, status, opened_by, opened_at, opening_float) "
                    "VALUES ('t-open-1', 'CA-TEST-98', 'open', ?, '2026-12-27T01:00:00Z', 0)",
                    (user_id,),
                )
                raised = False
                try:
                    conn.execute(
                        "INSERT INTO shifts (id, shift_code, status, opened_by, opened_at, opening_float) "
                        "VALUES ('t-open-2', 'CA-TEST-99', 'open', ?, '2026-12-27T01:05:00Z', 0)",
                        (user_id,),
                    )
                except sqlite3.IntegrityError:
                    raised = True
                assert_true(raised, "idx_shifts_single_open PHẢI chặn insert ca open thứ 2!")
            finally:
                conn.close()
        finally:
            shutil.rmtree(tmp_dir, ignore_errors=True)

    def tc_076() -> None:
        if ctx.mode != "spawned" or ctx.db_path is None:
            raise SkipTest("Chỉ chạy kiểm tra FK raw SQLite ở chế độ spawned.")
        tmp_dir = Path(tempfile.mkdtemp(prefix="cafe_p2_qa_fkcopy_"))
        copy_db = tmp_dir / "fk.db"
        try:
            guard_not_dev_db(ctx.db_path)
            shutil.copy2(ctx.db_path, copy_db)
            conn = sqlite3.connect(str(copy_db))
            try:
                conn.execute("PRAGMA foreign_keys = ON;")
                user_id = conn.execute("SELECT id FROM users LIMIT 1").fetchone()[0]
                raised_mov = False
                try:
                    conn.execute(
                        "INSERT INTO cash_movements "
                        "(id, shift_id, movement_type, amount, reason, created_by, created_at) "
                        "VALUES ('fk-bad-1', 'no-such-shift', 'cash_in', 1000, 'test', ?, '2026-12-27T01:00:00Z')",
                        (user_id,),
                    )
                except sqlite3.IntegrityError:
                    raised_mov = True
                assert_true(raised_mov, "FK cash_movements.shift_id phải chặn shift_id rác")

                raised_user = False
                try:
                    conn.execute(
                        "INSERT INTO shifts (id, shift_code, status, opened_by, opened_at, opening_float) "
                        "VALUES ('fk-bad-2', 'CA-FK-01', 'closed', 'no-such-user', '2026-12-27T01:00:00Z', 0)"
                    )
                except sqlite3.IntegrityError:
                    raised_user = True
                assert_true(raised_user, "FK shifts.opened_by phải chặn user_id rác")
            finally:
                conn.close()
        finally:
            shutil.rmtree(tmp_dir, ignore_errors=True)

    def tc_077() -> None:
        admin_tok = ctx.ensure_demo_tokens()["admin"]
        endpoints = [
            "/api/kds/queue?status=active",
            "/api/kds/queue?status=completed",
            "/api/shifts/current",
            "/api/shifts?page=1&page_size=50",
        ]
        for ep in endpoints:
            r = ctx.client.request("GET", ep, token=admin_tok)
            assert_status(r, 200, f"leak scan {ep}")
            assert_no_secret_leak_json(r.json_body, ep)
        logs = list(iter_all_audit_logs(ctx.client, admin_tok))
        assert_no_secret_leak_json(logs, "/api/audit-logs")

    def tc_078() -> None:
        admin_tok = ctx.ensure_demo_tokens()["admin"]
        r = ctx.client.request("GET", "/api/cash-ledger", token=admin_tok, query={"page": 1, "page_size": 100})
        assert_status(r, 200, "GET /api/cash-ledger regression")
        body = r.json_body
        items = body.get("items", [])
        if ctx.mode == "spawned" and ctx.db_path is not None:
            conn = open_sqlite_readonly(ctx.db_path)
            try:
                total_delta = conn.execute(
                    "SELECT COALESCE(SUM(net_cash_delta), 0) FROM cash_ledger"
                ).fetchone()[0]
                assert_eq(int(body["current_balance"]), int(total_delta), "cash-ledger current_balance khớp SQLite")
            finally:
                conn.close()
        assert_true(
            any(e.get("shift_id") is not None for e in items),
            "cash_ledger phải có các dòng đã gắn shift_id từ ca mở",
        )

    def tc_079() -> None:
        admin_tok = ctx.ensure_demo_tokens()["admin"]
        cashier_tok = ctx.ensure_demo_tokens()["cashier"]
        r_sum = ctx.client.request("GET", "/api/dashboard/sales-summary", token=admin_tok)
        assert_status(r_sum, 200, "GET /api/dashboard/sales-summary")
        r_ov_adm = ctx.client.request("GET", "/api/dashboard/overview", token=admin_tok)
        assert_status(r_ov_adm, 200, "GET /api/dashboard/overview (admin)")
        assert_eq(
            r_ov_adm.json_body["current_cash_balance"],
            r_sum.json_body["current_cash_balance"],
            "overview.current_cash_balance khớp sales-summary",
        )
        r_ov_cash = ctx.client.request("GET", "/api/dashboard/overview", token=cashier_tok)
        assert_status(r_ov_cash, 200, "GET /api/dashboard/overview (cashier)")
        assert_true(
            r_ov_cash.json_body["current_cash_balance"] is None,
            "cashier vẫn phải bị ẩn KPI current_cash_balance trên /overview",
        )

    def tc_080() -> None:
        if ctx.mode != "spawned" or ctx.backend is None:
            raise SkipTest("Chỉ chạy restart persistence ở chế độ spawned.")
        admin_tok = ctx.ensure_demo_tokens()["admin"]
        before_shifts = ctx.client.request("GET", "/api/shifts", token=admin_tok, query={"page": 1, "page_size": 100})
        assert_status(before_shifts, 200, "shifts before restart")
        total_before = before_shifts.json_body["total"]
        sample_id = before_shifts.json_body["items"][0]["id"]
        before_detail = ctx.client.request("GET", f"/api/shifts/{sample_id}", token=admin_tok)
        assert_status(before_detail, 200, "shift detail before restart")

        before_kds = ctx.client.request("GET", "/api/kds/queue", token=admin_tok, query={"status": "completed"})
        assert_status(before_kds, 200, "kds completed before restart")

        ctx.backend.restart()
        ctx.tokens.clear()
        admin_tok2 = ctx.ensure_demo_tokens()["admin"]

        after_shifts = ctx.client.request("GET", "/api/shifts", token=admin_tok2, query={"page": 1, "page_size": 100})
        assert_status(after_shifts, 200, "shifts after restart")
        assert_eq(after_shifts.json_body["total"], total_before, "Tổng số ca không đổi sau restart")

        after_detail = ctx.client.request("GET", f"/api/shifts/{sample_id}", token=admin_tok2)
        assert_status(after_detail, 200, "shift detail after restart")
        assert_eq(
            after_detail.json_body["denominations"],
            before_detail.json_body["denominations"],
            "denominations còn nguyên sau restart",
        )
        assert_eq(
            len(after_detail.json_body["cash_movements"]),
            len(before_detail.json_body["cash_movements"]),
            "cash_movements còn nguyên sau restart",
        )

        after_kds = ctx.client.request("GET", "/api/kds/queue", token=admin_tok2, query={"status": "completed"})
        assert_status(after_kds, 200, "kds completed after restart")
        assert_eq(len(after_kds.json_body), len(before_kds.json_body), "KDS completed còn nguyên sau restart")

    runner.run("TC-P2-075", group, "Raw SQLite schema & idx_shifts_single_open chặn 2 ca open", tc_075)
    runner.run("TC-P2-076", group, "PRAGMA foreign_keys = ON chặn FK rác trên shifts/movements", tc_076)
    runner.run("TC-P2-077", group, "Quét rò rỉ bí mật trên API KDS/Shifts/Audit", tc_077)
    runner.run("TC-P2-078", group, "Hồi quy Phase 1: cash-ledger chứa shift_id & khớp số dư", tc_078)
    runner.run("TC-P2-079", group, "Hồi quy Phase 0/1: overview & sales-summary chính xác", tc_079)
    runner.run("TC-P2-080", group, "Bền vững dữ liệu ca, mệnh giá & KDS sau backend restart", tc_080)
