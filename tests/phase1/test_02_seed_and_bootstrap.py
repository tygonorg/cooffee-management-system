"""TC-P1-007..013: Phase 1 bootstrapping, demo seed, restart idempotency, SEED_DEMO_DATA=false."""

from __future__ import annotations

import json
import sqlite3

from common import (
    HttpClient,
    SkipTest,
    TestContext,
    TestRunner,
    assert_eq,
    assert_status,
    assert_true,
    make_phase1_backend,
    open_sqlite_readonly,
    pick_free_port,
)

EXPECTED_TABLES = {
    "categories",
    "products",
    "product_variants",
    "modifier_groups",
    "modifier_options",
    "product_modifier_groups",
    "zones",
    "cafe_tables",
    "orders",
    "order_items",
    "order_item_modifiers",
    "payments",
    "cash_ledger",
}


def _require_spawned(ctx: TestContext) -> None:
    if ctx.mode != "spawned" or ctx.db_path is None or ctx.backend is None:
        raise SkipTest("Chỉ chạy ở chế độ Spawned SQLite cô lập")


def _table_counts(db_path) -> dict[str, int]:
    with open_sqlite_readonly(db_path) as conn:
        return {
            tbl: int(conn.execute(f"SELECT COUNT(*) FROM {tbl}").fetchone()[0])
            for tbl in (
                "users",
                "store_settings",
                "categories",
                "products",
                "product_variants",
                "modifier_groups",
                "modifier_options",
                "product_modifier_groups",
                "zones",
                "cafe_tables",
            )
        }


def run(runner: TestRunner, ctx: TestContext) -> None:
    group = "Seed & Bootstrap"

    def tc_007() -> None:
        _require_spawned(ctx)
        with open_sqlite_readonly(ctx.db_path) as conn:
            tables = {
                row[0]
                for row in conn.execute("SELECT name FROM sqlite_master WHERE type='table'").fetchall()
            }
            missing = EXPECTED_TABLES - tables
            assert_true(not missing, f"Thiếu bảng Phase 1 trong SQLite: {sorted(missing)}")
            migrations = [
                str(r[0])
                for r in conn.execute("SELECT version FROM _sqlx_migrations ORDER BY version ASC").fetchall()
            ]
            assert_true(len(migrations) >= 3, f"Cần ≥ 3 migrations, thấy {migrations}")
            assert_eq(migrations[:3], ["20260101000001", "20261227000001", "20261227000002"])

    def tc_008() -> None:
        _require_spawned(ctx)
        tok = ctx.ensure_demo_tokens()["cashier"]
        resp = ctx.client.request("GET", "/api/menu/pos", token=tok)
        assert_status(resp, 200, "GET /api/menu/pos")
        menu = resp.json_body
        assert_eq(len(menu["categories"]), 5, "Seed phải có đúng 5 danh mục")
        assert_eq(len(menu["products"]), 15, "Seed phải có đúng 15 món")
        assert_eq(len(menu["modifier_groups"]), 3, "Seed phải có đúng 3 nhóm modifier")

        group_names = {g["name"] for g in menu["modifier_groups"]}
        assert_eq(group_names, {"Mức đường", "Mức đá", "Topping"})

        esp = next((p for p in menu["products"] if p["sku"] == "ES01"), None)
        assert_true(esp is not None, "Thiếu món Espresso (ES01)")
        assert_eq({v["name"] for v in esp["variants"]}, {"Single", "Double"})

        cf02 = next((p for p in menu["products"] if p["sku"] == "CF02"), None)
        assert_true(cf02 is not None, "Thiếu món Cà phê sữa đá (CF02)")
        assert_eq({v["name"] for v in cf02["variants"]}, {"Size S", "Size M", "Size L"})

    def tc_009() -> None:
        _require_spawned(ctx)
        tok = ctx.ensure_demo_tokens()["cashier"]
        z_resp = ctx.client.request("GET", "/api/zones", token=tok)
        assert_status(z_resp, 200, "GET /api/zones")
        zones = z_resp.json_body
        assert_eq(len(zones), 3, "Seed phải có đúng 3 khu vực")
        assert_eq({z["name"] for z in zones}, {"Tầng 1", "Tầng 2", "Sân vườn"})

        t_resp = ctx.client.request("GET", "/api/tables", token=tok)
        assert_status(t_resp, 200, "GET /api/tables")
        tables = t_resp.json_body
        assert_eq(len(tables), 12, "Seed phải có đúng 12 bàn")
        for t in tables:
            assert_eq(t["status"], "available", f"Bàn {t['name']} mới seed phải available")
            assert_eq(t["is_active"], True, f"Bàn {t['name']} mới seed phải active")

    def tc_010() -> None:
        _require_spawned(ctx)
        with open_sqlite_readonly(ctx.db_path) as conn:
            rows = conn.execute(
                "SELECT details_json FROM audit_logs WHERE action = 'system.seed'"
            ).fetchall()
            assert_eq(len(rows), 1, "Phải có đúng 1 audit log system.seed")
            details = json.loads(rows[0][0])
            assert_eq(details.get("seeded_menu"), True)
            assert_eq(details.get("seeded_tables"), True)

    def tc_011() -> None:
        _require_spawned(ctx)
        with open_sqlite_readonly(ctx.db_path) as conn:
            oi_cols = {
                r[1]: r for r in conn.execute("PRAGMA table_info(order_items)").fetchall()
            }
            assert_true("unit_cost_snapshot" in oi_cols, "Thiếu cột unit_cost_snapshot")
            assert_true("kitchen_status" in oi_cols, "Thiếu cột kitchen_status")
            pay_cols = {r[1]: r for r in conn.execute("PRAGMA table_info(payments)").fetchall()}
            assert_true("shift_id" in pay_cols and pay_cols["shift_id"][3] == 0, "payments.shift_id phải nullable")
            cl_cols = {r[1]: r for r in conn.execute("PRAGMA table_info(cash_ledger)").fetchall()}
            assert_true("shift_id" in cl_cols and cl_cols["shift_id"][3] == 0, "cash_ledger.shift_id phải nullable")

            # Verify FK enforcement rejects dangling product category_id
            conn_rw = sqlite3.connect(str(ctx.db_path))
            try:
                conn_rw.execute("PRAGMA foreign_keys = ON")
                raised = False
                try:
                    conn_rw.execute(
                        "INSERT INTO products (id, category_id, sku, name, base_price, status, sort_order, created_at, updated_at) "
                        "VALUES ('fk-test', 'missing-cat', 'FKTEST', 'Test', 1000, 'available', 0, '2026-12-27T00:00:00Z', '2026-12-27T00:00:00Z')"
                    )
                except sqlite3.IntegrityError:
                    raised = True
                assert_true(raised, "PRAGMA foreign_keys=ON phải chặn insert product thiếu category hợp lệ")
            finally:
                conn_rw.rollback()
                conn_rw.close()

    def tc_012() -> None:
        _require_spawned(ctx)
        before = _table_counts(ctx.db_path)
        with open_sqlite_readonly(ctx.db_path) as conn:
            seed_logs_before = int(
                conn.execute("SELECT COUNT(*) FROM audit_logs WHERE action = 'system.seed'").fetchone()[0]
            )
        ctx.backend.restart()
        ctx.tokens.clear()
        after = _table_counts(ctx.db_path)
        with open_sqlite_readonly(ctx.db_path) as conn:
            seed_logs_after = int(
                conn.execute("SELECT COUNT(*) FROM audit_logs WHERE action = 'system.seed'").fetchone()[0]
            )
        assert_eq(after, before, "Restart server làm thay đổi số lượng bản ghi seed")
        assert_eq(seed_logs_after, seed_logs_before, "Restart server ghi thêm audit system.seed")

    def tc_013() -> None:
        _require_spawned(ctx)
        port = pick_free_port(18091)
        aux = make_phase1_backend(
            port=port,
            jwt_secret=f"qa-p1-noseed-{ctx.run_id}",
            binary_path=ctx.binary_path,
            seed_demo_data=False,
            startup_timeout=ctx.startup_timeout,
            keep_temp=ctx.keep_temp,
            db_name="noseed.db",
        )
        try:
            aux.start()
            client = HttpClient(aux.base_url)
            health = client.request("GET", "/api/health")
            assert_status(health, 200, "noseed GET /api/health")
            counts = _table_counts(aux.db_path)
            for tbl, cnt in counts.items():
                assert_eq(cnt, 0, f"SEED_DEMO_DATA=false nhưng bảng {tbl} không rỗng")
        finally:
            aux.cleanup()

    runner.run("TC-P1-007", group, "Auto-migration ghi nhận 3 migrations & đủ 13 bảng Phase 1", tc_007)
    runner.run("TC-P1-008", group, "Seed menu mẫu tiếng Việt (5 danh mục, 15 món, variants, 3 modifier)", tc_008)
    runner.run("TC-P1-009", group, "Seed khu vực & bàn mẫu (3 khu vực, 12 bàn available)", tc_009)
    runner.run("TC-P1-010", group, "Audit log system.seed ghi nhận seeded_menu & seeded_tables", tc_010)
    runner.run("TC-P1-011", group, "Cột chờ Phase 2/3 & thực thi FK PRAGMA foreign_keys=ON", tc_011)
    runner.run("TC-P1-012", group, "Idempotent seed khi khởi động lại server (không nhân đôi)", tc_012)
    runner.run("TC-P1-013", group, "SEED_DEMO_DATA=false trên DB trống không seed dữ liệu mẫu", tc_013)
