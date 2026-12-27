"""TC-P4-011..016: Seed data verification, raw SQLite constraints, restart idempotency & SEED_DEMO_DATA=false."""

from __future__ import annotations

import secrets
import sqlite3
import tempfile
from pathlib import Path

from common import (
    SkipTest,
    TestContext,
    TestRunner,
    assert_eq,
    assert_status,
    assert_true,
    guard_not_dev_db,
    make_phase4_backend,
    open_sqlite_readonly,
    pick_free_port,
)

EXPECTED_PHASE4_TABLES = ["customers", "loyalty_transactions", "promotions"]
EXPECTED_SEED_CUSTOMERS = {
    "0909000001": ("Nguyễn Thảo Vy", "gold", 320, 620, 6_200_000, 42),
    "0909000002": ("Trần Hoàng Nam", "silver", 185, 285, 2_850_000, 21),
    "0909000003": ("Lê Minh Anh", "member", 65, 65, 650_000, 8),
    "0909000004": ("Phạm Gia Huy", "member", 15, 15, 150_000, 2),
}
EXPECTED_ORDER_NEW_COLS = {
    "customer_id",
    "promotion_id",
    "promotion_code_snapshot",
    "promotion_discount_amount",
    "points_redeemed",
    "points_discount_amount",
    "points_earned",
}
EXPECTED_SETTINGS_NEW_COLS = {
    "loyalty_earn_vnd_per_point": 10_000,
    "loyalty_redeem_vnd_per_point": 1_000,
    "loyalty_silver_threshold": 2_000_000,
    "loyalty_gold_threshold": 5_000_000,
}


def run(runner: TestRunner, ctx: TestContext) -> None:
    group = "Seed & Bootstrap"

    def tc_011() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        resp = ctx.client.request("GET", "/api/customers", token=tok)
        assert_status(resp, 200, "GET /api/customers")
        body = resp.json_body
        by_phone = {c["phone"]: c for c in body["items"]}
        assert_true(
            set(EXPECTED_SEED_CUSTOMERS.keys()).issubset(by_phone.keys()),
            f"Thiếu khách hàng seed mẫu: {set(EXPECTED_SEED_CUSTOMERS.keys()) - set(by_phone.keys())}",
        )
        for phone, (name, tier, pts, lifetime, spent, visits) in EXPECTED_SEED_CUSTOMERS.items():
            c = by_phone[phone]
            assert_eq(c["full_name"], name, f"{phone} sai full_name")
            assert_eq(c["tier"], tier, f"{phone} sai tier")
            assert_eq(c["points_balance"], pts, f"{phone} sai points_balance")
            assert_eq(c["lifetime_points"], lifetime, f"{phone} sai lifetime_points")
            assert_eq(c["total_spent"], spent, f"{phone} sai total_spent")
            assert_eq(c["visit_count"], visits, f"{phone} sai visit_count")
            assert_true(c["is_active"] is True, f"{phone} phải is_active=true")

            detail = ctx.client.request("GET", f"/api/customers/{c['id']}", token=tok)
            assert_status(detail, 200, f"GET /api/customers/{phone}")
            txs = detail.json_body.get("loyalty_transactions") or []
            assert_true(len(txs) >= 1, f"{phone} phải có loyalty_transactions khởi tạo")
            assert_eq(txs[-1]["tx_type"], "earn", f"{phone} tx khởi tạo phải là 'earn'")
            assert_eq(txs[-1]["points_delta"], pts, f"{phone} points_delta khởi tạo sai")

        summary = body["summary"]
        assert_true(summary["total_customers"] >= 4, "summary.total_customers phải >= 4")
        assert_true(summary["gold_count"] >= 1, "summary.gold_count phải >= 1")
        assert_true(summary["silver_count"] >= 1, "summary.silver_count phải >= 1")
        assert_true(summary["member_count"] >= 2, "summary.member_count phải >= 2")

    def tc_012() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        resp = ctx.client.request("GET", "/api/promotions", token=tok)
        assert_status(resp, 200, "GET /api/promotions")
        promos = resp.json_body

        voucher = next((p for p in promos if p.get("code") == "CHAOBAN15"), None)
        assert_true(voucher is not None, "Thiếu voucher seed CHAOBAN15")
        assert_eq(voucher["promo_type"], "voucher", "CHAOBAN15 phải là voucher")
        assert_eq(voucher["discount_type"], "percent", "CHAOBAN15 phải giảm theo percent")
        assert_eq(voucher["discount_value"], 15, "CHAOBAN15 giảm 15%")
        assert_eq(voucher["max_discount_amount"], 30_000, "CHAOBAN15 trần 30.000₫")
        assert_eq(voucher["min_order_amount"], 50_000, "CHAOBAN15 đơn tối thiểu 50.000₫")
        assert_true(voucher["is_active"] is True, "CHAOBAN15 phải đang bật")

        hh = next((p for p in promos if p.get("promo_type") == "happy_hour"), None)
        assert_true(hh is not None, "Thiếu khuyến mãi seed Happy Hour")
        assert_eq(hh["happy_hour_start"], "14:00", "Happy Hour seed start phải 14:00")
        assert_eq(hh["happy_hour_end"], "17:00", "Happy Hour seed end phải 17:00")
        assert_eq(hh["discount_value"], 15, "Happy Hour seed giảm 15%")
        assert_true(hh.get("code") is None, "Happy Hour không nên có voucher code")

        combo = next((p for p in promos if p.get("promo_type") == "combo"), None)
        assert_true(combo is not None, "Thiếu khuyến mãi seed Combo")
        assert_eq(combo["discount_type"], "fixed", "Combo seed giảm fixed")
        assert_eq(combo["discount_value"], 15_000, "Combo seed giảm 15.000₫")
        combo_skus = {ci.get("product_sku") for ci in combo.get("combo_items", [])}
        assert_true(
            {"CF02", "BK01"}.issubset(combo_skus),
            f"Combo seed phải gồm CF02 và BK01, thực tế {combo_skus}",
        )

    def tc_013() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        resp = ctx.client.request("GET", "/api/settings", token=tok)
        assert_status(resp, 200, "GET /api/settings")
        s = resp.json_body
        for k, expected in EXPECTED_SETTINGS_NEW_COLS.items():
            assert_eq(s.get(k), expected, f"store_settings.{k} default không đúng")

    def tc_014() -> None:
        if ctx.mode != "spawned" or ctx.db_path is None:
            raise SkipTest("Chỉ chạy kiểm tra raw SQLite constraints trong chế độ spawned")
        temp_copy = Path(tempfile.mkdtemp(prefix="cafe_p4_qa_copy_")) / "copy.db"
        guard_not_dev_db(temp_copy)
        src = open_sqlite_readonly(ctx.db_path)
        dst = sqlite3.connect(str(temp_copy))
        try:
            src.backup(dst)
        finally:
            src.close()
        try:
            dst.execute("PRAGMA foreign_keys = ON")
            tables = {
                r[0]
                for r in dst.execute("SELECT name FROM sqlite_master WHERE type='table'").fetchall()
            }
            for tbl in EXPECTED_PHASE4_TABLES:
                assert_true(tbl in tables, f"Thiếu bảng {tbl} trong SQLite")

            order_cols = {r[1] for r in dst.execute("PRAGMA table_info(orders)").fetchall()}
            assert_true(
                EXPECTED_ORDER_NEW_COLS.issubset(order_cols),
                f"orders thiếu cột Phase 4: {EXPECTED_ORDER_NEW_COLS - order_cols}",
            )
            settings_cols = {r[1] for r in dst.execute("PRAGMA table_info(store_settings)").fetchall()}
            assert_true(
                set(EXPECTED_SETTINGS_NEW_COLS.keys()).issubset(settings_cols),
                f"store_settings thiếu cột Phase 4: {set(EXPECTED_SETTINGS_NEW_COLS.keys()) - settings_cols}",
            )

            # UNIQUE customers.phone
            dup_phone = dst.execute("SELECT phone FROM customers LIMIT 1").fetchone()[0]
            raised_unique = False
            try:
                dst.execute(
                    "INSERT INTO customers (id, phone, full_name, created_at, updated_at) VALUES ('qa-dup-1', ?, 'Dup', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z')",
                    (dup_phone,),
                )
            except sqlite3.IntegrityError:
                raised_unique = True
            assert_true(raised_unique, "SQLite phải chặn trùng customers.phone (UNIQUE)")

            # CHECK customers.points_balance >= 0
            raised_neg = False
            try:
                dst.execute(
                    "INSERT INTO customers (id, phone, full_name, points_balance, created_at, updated_at) VALUES ('qa-neg-1', '0988888888', 'Neg', -1, '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z')"
                )
            except sqlite3.IntegrityError:
                raised_neg = True
            assert_true(raised_neg, "SQLite phải chặn customers.points_balance < 0 (CHECK)")

            # FK RESTRICT loyalty_transactions.customer_id -> customers.id
            cid_with_tx = dst.execute("SELECT customer_id FROM loyalty_transactions LIMIT 1").fetchone()[0]
            raised_fk = False
            try:
                dst.execute("DELETE FROM customers WHERE id = ?", (cid_with_tx,))
            except sqlite3.IntegrityError:
                raised_fk = True
            assert_true(raised_fk, "SQLite phải chặn xóa customer đã có loyalty_transactions (FK RESTRICT)")
        finally:
            dst.close()
            try:
                temp_copy.unlink()
                temp_copy.parent.rmdir()
            except OSError:
                pass

    def tc_015() -> None:
        if ctx.mode != "spawned" or ctx.backend is None or ctx.db_path is None:
            raise SkipTest("Chỉ chạy restart idempotency trong chế độ spawned")
        conn_before = open_sqlite_readonly(ctx.db_path)
        try:
            counts_before = {
                tbl: conn_before.execute(f"SELECT COUNT(*) FROM {tbl}").fetchone()[0]
                for tbl in EXPECTED_PHASE4_TABLES
            }
        finally:
            conn_before.close()

        ctx.backend.restart()
        ctx.tokens.clear()
        tok2 = ctx.ensure_demo_tokens()["admin"]
        assert_status(ctx.client.request("GET", "/api/customers", token=tok2), 200, "GET /api/customers sau restart")

        conn_after = open_sqlite_readonly(ctx.db_path)
        try:
            counts_after = {
                tbl: conn_after.execute(f"SELECT COUNT(*) FROM {tbl}").fetchone()[0]
                for tbl in EXPECTED_PHASE4_TABLES
            }
        finally:
            conn_after.close()
        assert_eq(counts_after, counts_before, "Restart không được nhân đôi/mất dữ liệu seed Phase 4")

    def tc_016() -> None:
        if ctx.mode != "spawned":
            raise SkipTest("Chỉ chạy SEED_DEMO_DATA=false trong chế độ spawned")
        port = pick_free_port(18089)
        no_seed_backend = make_phase4_backend(
            port=port,
            jwt_secret=f"qa-p4-noseed-{secrets.token_hex(12)}",
            binary_path=ctx.binary_path,
            seed_demo_data=False,
            startup_timeout=ctx.startup_timeout,
            keep_temp=ctx.keep_temp,
        )
        try:
            no_seed_backend.start()
            conn = open_sqlite_readonly(no_seed_backend.db_path)
            try:
                tables = {
                    row[0]
                    for row in conn.execute("SELECT name FROM sqlite_master WHERE type='table'").fetchall()
                }
                for tbl in EXPECTED_PHASE4_TABLES:
                    assert_true(tbl in tables, f"SEED_DEMO_DATA=false vẫn phải migrate bảng {tbl}")
                    cnt = conn.execute(f"SELECT COUNT(*) FROM {tbl}").fetchone()[0]
                    assert_eq(cnt, 0, f"SEED_DEMO_DATA=false không được seed bảng {tbl}")
                users_cnt = conn.execute("SELECT COUNT(*) FROM users").fetchone()[0]
                assert_eq(users_cnt, 0, "SEED_DEMO_DATA=false không được seed users")
            finally:
                conn.close()
        finally:
            no_seed_backend.cleanup()

    runner.run("TC-P4-011", group, "Seed 4 khách hàng mẫu (member/silver/gold) & tx khởi tạo", tc_011)
    runner.run("TC-P4-012", group, "Seed 3 khuyến mãi mẫu (CHAOBAN15, Happy Hour, Combo CF02+BK01)", tc_012)
    runner.run("TC-P4-013", group, "Default chính sách loyalty_* trên store_settings", tc_013)
    runner.run("TC-P4-014", group, "Raw SQLite: schema mở rộng, UNIQUE, CHECK >= 0 & FK RESTRICT", tc_014)
    runner.run("TC-P4-015", group, "Restart idempotent không nhân đôi seed Phase 4", tc_015)
    runner.run("TC-P4-016", group, "SEED_DEMO_DATA=false tạo đủ 3 bảng mới nhưng 0 dữ liệu seed", tc_016)
