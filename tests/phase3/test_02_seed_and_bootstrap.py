"""TC-P3-011..016: Seed data verification, restart idempotency & SEED_DEMO_DATA=false."""

from __future__ import annotations

import secrets

from common import (
    SkipTest,
    TestContext,
    TestRunner,
    assert_eq,
    assert_float_close,
    assert_status,
    assert_true,
    make_phase3_backend,
    open_sqlite_readonly,
    pick_free_port,
)

EXPECTED_SUPPLIER_CODES = {"NCC-001", "NCC-002", "NCC-003"}
EXPECTED_INGREDIENT_SKUS = {
    "NL-CAFE-ROBUSTA",
    "NL-CAFE-ARABICA",
    "NL-SUA-DAC",
    "NL-SUA-TUOI",
    "NL-TRA-DAO",
    "NL-SYRUP-DAO",
    "NL-MATCHA",
    "NL-CAM-SA",
    "NL-DA-VIEN",
    "NL-LY-NHUA",
    "NL-NAP-CAU",
    "NL-ONG-HUT",
}
EXPECTED_BOM_PRODUCT_SKUS = {"CF02", "CF03", "ES01", "ES04", "TR01", "MC01"}
EXPECTED_PHASE3_TABLES = [
    "suppliers",
    "ingredients",
    "supplier_ingredients",
    "recipes",
    "purchase_orders",
    "purchase_order_items",
    "supplier_payments",
    "inventory_transactions",
    "stocktakes",
    "stocktake_items",
]


def run(runner: TestRunner, ctx: TestContext) -> None:
    group = "Seed & Bootstrap"

    def tc_011() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        resp = ctx.client.request("GET", "/api/suppliers", token=tok)
        assert_status(resp, 200, "GET /api/suppliers")
        suppliers = resp.json_body
        by_code = {s["code"]: s for s in suppliers}
        assert_true(
            EXPECTED_SUPPLIER_CODES.issubset(by_code.keys()),
            f"Thiếu NCC seed mẫu: {EXPECTED_SUPPLIER_CODES - set(by_code.keys())}",
        )
        expected_terms = {"NCC-001": 15, "NCC-002": 7, "NCC-003": 30}
        for code, term in expected_terms.items():
            s = by_code[code]
            assert_eq(s["payment_term_days"], term, f"{code} sai payment_term_days")
            assert_true(bool(s["bank_bin"]), f"{code} thiếu bank_bin VietQR")
            assert_true(bool(s["bank_account_no"]), f"{code} thiếu bank_account_no VietQR")
            assert_true(
                bool(s["bank_account_name"]) and s["bank_account_name"] == s["bank_account_name"].upper(),
                f"{code} bank_account_name phải có và viết HOA: {s['bank_account_name']!r}",
            )
            assert_true(bool(s["is_active"]), f"{code} phải đang active")

    def tc_012() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        resp = ctx.client.request("GET", "/api/ingredients", token=tok)
        assert_status(resp, 200, "GET /api/ingredients")
        ings = resp.json_body
        by_sku = {i["sku"]: i for i in ings}
        assert_true(
            EXPECTED_INGREDIENT_SKUS.issubset(by_sku.keys()),
            f"Thiếu nguyên liệu seed mẫu: {EXPECTED_INGREDIENT_SKUS - set(by_sku.keys())}",
        )
        for sku in EXPECTED_INGREDIENT_SKUS:
            item = by_sku[sku]
            assert_true(item["conversion_factor"] > 0, f"{sku} conversion_factor phải > 0")
            assert_true(item["weighted_avg_cost"] > 0, f"{sku} weighted_avg_cost seed phải > 0")
            assert_true(item["current_stock"] > item["min_stock"], f"{sku} tồn đầu kỳ seed phải > min_stock")
            assert_true(item["is_low_stock"] is False, f"{sku} khởi đầu không nên low_stock")
            assert_true(item["is_negative_stock"] is False, f"{sku} khởi đầu không nên negative_stock")

    def tc_013() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        resp = ctx.client.request("GET", "/api/suppliers", token=tok)
        assert_status(resp, 200, "GET /api/suppliers")
        by_code = {s["code"]: s for s in resp.json_body}
        expected_counts = {"NCC-001": 2, "NCC-002": 7, "NCC-003": 3}
        total_links = 0
        for code, min_cnt in expected_counts.items():
            detail = ctx.client.request("GET", f"/api/suppliers/{by_code[code]['id']}", token=tok)
            assert_status(detail, 200, f"GET /api/suppliers/{code}")
            linked = detail.json_body.get("ingredients") or []
            assert_true(
                len(linked) >= min_cnt,
                f"{code} kỳ vọng >= {min_cnt} nguyên liệu liên kết, thực tế {len(linked)}",
            )
            total_links += len(linked)
            for row in linked:
                assert_true(row["last_unit_price"] > 0, f"{code}/{row['ingredient_sku']} thiếu giá")
        assert_true(total_links >= 12, f"Tổng liên kết supplier_ingredients phải >= 12 (got {total_links})")

    def tc_014() -> None:
        tok = ctx.ensure_demo_tokens()["cashier"]
        menu_resp = ctx.client.request("GET", "/api/menu/pos", token=tok)
        assert_status(menu_resp, 200, "GET /api/menu/pos")
        products = {p["sku"]: p for p in menu_resp.json_body.get("products", [])}
        assert_true(
            EXPECTED_BOM_PRODUCT_SKUS.issubset(products.keys()),
            f"Thiếu món chủ lực trong menu seed: {EXPECTED_BOM_PRODUCT_SKUS - set(products.keys())}",
        )
        for sku in EXPECTED_BOM_PRODUCT_SKUS:
            pid = products[sku]["id"]
            r_resp = ctx.client.request("GET", f"/api/products/{pid}/recipes", token=tok)
            assert_status(r_resp, 200, f"GET /api/products/{sku}/recipes")
            default_lines = r_resp.json_body["default_recipe"]["lines"]
            assert_true(len(default_lines) > 0, f"Món chủ lực {sku} phải có BOM mặc định")
            assert_true(
                r_resp.json_body["default_recipe"]["estimated_cogs"] > 0,
                f"Món chủ lực {sku} estimated_cogs phải > 0",
            )

        # Verify Espresso Double variant override (30g Arabica)
        es_resp = ctx.client.request("GET", f"/api/products/{products['ES01']['id']}/recipes", token=tok)
        assert_status(es_resp, 200, "GET /api/products/ES01/recipes")
        double_var = next(
            (v for v in es_resp.json_body["variant_recipes"] if v["variant_name"] == "Double"),
            None,
        )
        assert_true(double_var is not None, "ES01 phải có biến thể Double")
        assert_true(double_var["uses_fallback"] is False, "ES01 Double phải có công thức override riêng")
        arabica_line = next(
            (l for l in double_var["lines"] if l["ingredient_sku"] == "NL-CAFE-ARABICA"),
            None,
        )
        assert_true(arabica_line is not None, "ES01 Double phải chứa NL-CAFE-ARABICA")
        assert_float_close(arabica_line["quantity_required"], 30.0, 1e-6, "ES01 Double Arabica qty")

    def tc_015() -> None:
        if ctx.mode != "spawned" or ctx.backend is None or ctx.db_path is None:
            raise SkipTest("Chỉ chạy restart idempotency trong chế độ spawned")
        tok = ctx.ensure_demo_tokens()["admin"]
        sup_before = len(ctx.client.request("GET", "/api/suppliers", token=tok).json_body)
        ing_before = len(ctx.client.request("GET", "/api/ingredients", token=tok).json_body)
        conn_before = open_sqlite_readonly(ctx.db_path)
        try:
            si_before = conn_before.execute("SELECT COUNT(*) FROM supplier_ingredients").fetchone()[0]
            rec_before = conn_before.execute("SELECT COUNT(*) FROM recipes").fetchone()[0]
        finally:
            conn_before.close()

        ctx.backend.restart()
        ctx.demo_tokens.clear()
        tok2 = ctx.ensure_demo_tokens()["admin"]

        sup_after = len(ctx.client.request("GET", "/api/suppliers", token=tok2).json_body)
        ing_after = len(ctx.client.request("GET", "/api/ingredients", token=tok2).json_body)
        conn_after = open_sqlite_readonly(ctx.db_path)
        try:
            si_after = conn_after.execute("SELECT COUNT(*) FROM supplier_ingredients").fetchone()[0]
            rec_after = conn_after.execute("SELECT COUNT(*) FROM recipes").fetchone()[0]
        finally:
            conn_after.close()

        assert_eq(sup_after, sup_before, "Restart không được nhân đôi/mất suppliers")
        assert_eq(ing_after, ing_before, "Restart không được nhân đôi/mất ingredients")
        assert_eq(si_after, si_before, "Restart không được nhân đôi/mất supplier_ingredients")
        assert_eq(rec_after, rec_before, "Restart không được nhân đôi/mất recipes")

    def tc_016() -> None:
        if ctx.mode != "spawned":
            raise SkipTest("Chỉ chạy SEED_DEMO_DATA=false trong chế độ spawned")
        port = pick_free_port(18087)
        no_seed_backend = make_phase3_backend(
            port=port,
            jwt_secret=f"qa-p3-noseed-{secrets.token_hex(12)}",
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
                    for row in conn.execute(
                        "SELECT name FROM sqlite_master WHERE type='table'"
                    ).fetchall()
                }
                for tbl in EXPECTED_PHASE3_TABLES:
                    assert_true(tbl in tables, f"SEED_DEMO_DATA=false vẫn phải migrate bảng {tbl}")
                    cnt = conn.execute(f"SELECT COUNT(*) FROM {tbl}").fetchone()[0]
                    assert_eq(cnt, 0, f"SEED_DEMO_DATA=false không được seed bảng {tbl}")
                users_cnt = conn.execute("SELECT COUNT(*) FROM users").fetchone()[0]
                assert_eq(users_cnt, 0, "SEED_DEMO_DATA=false không được seed users")
            finally:
                conn.close()
        finally:
            no_seed_backend.cleanup()

    runner.run("TC-P3-011", group, "Seed 3 NCC mẫu (NCC-001..003) kèm thông tin VietQR", tc_011)
    runner.run("TC-P3-012", group, "Seed 12 nguyên liệu thiết yếu đúng quy đổi & WAC", tc_012)
    runner.run("TC-P3-013", group, "Seed liên kết bảng giá supplier_ingredients đủ 3 NCC", tc_013)
    runner.run("TC-P3-014", group, "Seed BOM 6 món chủ lực & override ES01 Double (30g Arabica)", tc_014)
    runner.run("TC-P3-015", group, "Restart idempotent không nhân đôi seed Phase 3", tc_015)
    runner.run("TC-P3-016", group, "SEED_DEMO_DATA=false tạo đủ 10 bảng nhưng 0 dữ liệu seed", tc_016)
