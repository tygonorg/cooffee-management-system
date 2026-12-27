"""TC-P3-057..068: Ingredients CRUD, Waste (waste_out), Stocktakes (KK-YYYYMMDD-01), Alerts & SQLite integrity."""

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
    assert_float_close,
    assert_status,
    assert_true,
    create_qa_ingredient,
    create_qa_supplier,
    get_ingredient_by_id,
    get_ingredient_transactions,
    guard_not_dev_db,
    open_sqlite_readonly,
    parse_stocktake_seq,
    vn_date_offset_str,
    vn_stocktake_prefix,
)


def run(runner: TestRunner, ctx: TestContext) -> None:
    group = "Ingredients, Waste, Stocktake & Alerts"
    state: dict = {}

    def tc_057() -> None:
        toks = ctx.ensure_demo_tokens()
        # Public-to-authenticated reads
        for role in ("cashier", "barista", "manager", "admin"):
            assert_status(ctx.client.request("GET", "/api/ingredients", token=toks[role]), 200, f"{role} GET /ingredients")
            assert_status(ctx.client.request("GET", "/api/inventory/alerts", token=toks[role]), 200, f"{role} GET /alerts")
        # Unauth -> 401
        for method, path, body in (
            ("GET", "/api/ingredients", None),
            ("GET", "/api/inventory/alerts", None),
            ("POST", "/api/ingredients", {}),
            ("POST", "/api/inventory/waste", {}),
            ("GET", "/api/inventory/transactions", None),
            ("GET", "/api/stocktakes", None),
            ("POST", "/api/stocktakes", {}),
        ):
            assert_status(ctx.client.request(method, path, json_body=body), 401, f"unauth {method} {path}")

        # Management-only endpoints -> 403 for cashier & barista
        restricted = [
            ("POST", "/api/ingredients", {"sku": "X", "name": "X", "base_unit": "g", "purchase_unit": "kg", "conversion_factor": 1000}),
            ("PUT", "/api/ingredients/unknown-id", {"name": "Y"}),
            ("PATCH", "/api/ingredients/unknown-id", {"name": "Y"}),
            ("POST", "/api/inventory/waste", {"ingredient_id": "x", "quantity": 1, "reason": "r"}),
            ("GET", "/api/inventory/transactions", None),
            ("GET", "/api/stocktakes", None),
            ("POST", "/api/stocktakes", {"items": []}),
            ("GET", "/api/stocktakes/unknown-id", None),
        ]
        for method, path, body in restricted:
            for role in ("cashier", "barista"):
                assert_status(
                    ctx.client.request(method, path, token=toks[role], json_body=body),
                    403,
                    f"{role} {method} {path}",
                )

    def tc_058() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        sku_raw = f"  nl-crud-{ctx.run_id[:5].lower()}  "
        c = ctx.client.request(
            "POST",
            "/api/ingredients",
            token=tok,
            json_body={
                "sku": sku_raw,
                "name": "Sữa hạnh nhân kiểm thử QA",
                "category": "Sữa",
                "base_unit": "ml",
                "purchase_unit": "hộp",
                "conversion_factor": 1000.0,
                "current_stock": 2500.0,
                "min_stock": 500.0,
                "weighted_avg_cost": 0.0,
                "last_purchase_price": 80_000,  # auto-derives WAC = 80.0 VND/ml
                "is_active": True,
            },
        )
        assert_status(c, 201, "POST /api/ingredients auto WAC")
        ing = c.json_body
        state["ing_crud"] = ing
        assert_eq(ing["sku"], sku_raw.strip().upper(), "SKU phải UPPERCASE & trim")
        assert_float_close(ing["weighted_avg_cost"], 80.0, 1e-4, "Auto WAC = 80,000 / 1,000")
        assert_float_close(ing["stock_in_purchase_unit"], 2.5, 1e-3, "stock_in_purchase_unit == 2.5")
        assert_eq(ing["stock_value"], 200_000, "stock_value == 2500 * 80")

        # Duplicate SKU (case-insensitive) -> 409
        dup = ctx.client.request(
            "POST",
            "/api/ingredients",
            token=tok,
            json_body={
                "sku": ing["sku"].lower(),
                "name": "Trùng SKU",
                "base_unit": "ml",
                "purchase_unit": "hộp",
                "conversion_factor": 1000.0,
            },
        )
        assert_status(dup, 409, "duplicate ingredient SKU")

        # Update via PATCH
        upd = ctx.client.request(
            "PATCH",
            f"/api/ingredients/{ing['id']}",
            token=tok,
            json_body={"min_stock": 600.0, "category": "Sữa hạt"},
        )
        assert_status(upd, 200, "PATCH /api/ingredients/{id}")
        assert_float_close(upd.json_body["min_stock"], 600.0, 1e-6, "min_stock updated")
        assert_eq(upd.json_body["category"], "Sữa hạt", "category updated")

        # Unknown ID -> 404
        assert_status(
            ctx.client.request("GET", "/api/ingredients/00000000-0000-0000-0000-000000000000", token=tok),
            404,
            "GET unknown ingredient",
        )

    def tc_059() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        bad_payloads = [
            {"sku": "   ", "name": "A", "base_unit": "g", "purchase_unit": "kg", "conversion_factor": 1000},
            {"sku": "BAD-2", "name": "A", "base_unit": "g", "purchase_unit": "kg", "conversion_factor": 0},
            {"sku": "BAD-3", "name": "A", "base_unit": "g", "purchase_unit": "kg", "conversion_factor": -5},
            {"sku": "BAD-4", "name": "A", "base_unit": "g", "purchase_unit": "kg", "conversion_factor": 10, "min_stock": -1},
            {"sku": "BAD-5", "name": "A", "base_unit": "g", "purchase_unit": "kg", "conversion_factor": 10, "weighted_avg_cost": -1},
            {"sku": "BAD-6", "name": "A", "base_unit": "g", "purchase_unit": "kg", "conversion_factor": 10, "last_purchase_price": -1},
        ]
        for body in bad_payloads:
            r = ctx.client.request("POST", "/api/ingredients", token=tok, json_body=body)
            assert_status(r, 400, f"POST /api/ingredients invalid {body}")

    def tc_060() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        ing_low = create_qa_ingredient(
            ctx,
            "low-filter",
            name="Trà xanh sắp hết QA",
            category="Trà",
            current_stock=50.0,
            min_stock=100.0,
            weighted_avg_cost=200.0,
        )
        ing_inactive = create_qa_ingredient(
            ctx,
            "inact-filter",
            name="Nguyên liệu ngưng dùng QA",
            current_stock=0.0,
            min_stock=50.0,
            is_active=False,
        )
        state["ing_low"] = ing_low
        state["ing_inactive"] = ing_inactive

        # Vietnamese case-insensitive search
        r_search = ctx.client.request("GET", "/api/ingredients", token=tok, query={"search": "hạnh nhân"})
        assert_status(r_search, 200, "GET /api/ingredients?search=hạnh nhân")
        assert_true(
            any(i["id"] == state["ing_crud"]["id"] for i in r_search.json_body),
            "Tìm 'hạnh nhân' phải ra Sữa hạnh nhân kiểm thử QA",
        )

        # Category filter
        r_cat = ctx.client.request("GET", "/api/ingredients", token=tok, query={"category": "sữa hạt"})
        assert_status(r_cat, 200, "GET /api/ingredients?category=sữa hạt")
        assert_true(
            any(i["id"] == state["ing_crud"]["id"] for i in r_cat.json_body),
            "Lọc category không phân biệt hoa thường",
        )

        # low_stock_only=true
        r_low = ctx.client.request("GET", "/api/ingredients", token=tok, query={"low_stock_only": "true"})
        assert_status(r_low, 200, "GET /api/ingredients?low_stock_only=true")
        assert_true(all(i["is_low_stock"] for i in r_low.json_body), "low_stock_only chỉ trả item <= min_stock")
        assert_true(any(i["id"] == ing_low["id"] for i in r_low.json_body), "Phải chứa ing_low")

        # include_inactive=false
        r_act = ctx.client.request("GET", "/api/ingredients", token=tok, query={"include_inactive": "false"})
        assert_status(r_act, 200, "GET /api/ingredients?include_inactive=false")
        assert_true(all(i["id"] != ing_inactive["id"] for i in r_act.json_body), "Không được chứa NL inactive")

    def tc_061() -> None:
        mgr_tok = ctx.ensure_demo_tokens()["manager"]
        ing_id = state["ing_crud"]["id"]  # stock=2500ml, wac=80 VND/ml
        r = ctx.client.request(
            "POST",
            "/api/inventory/waste",
            token=mgr_tok,
            json_body={
                "ingredient_id": ing_id,
                "quantity": 125.0,
                "waste_type": "Hết hạn",
                "reason": "Hộp sữa mở nắp quá hạn",
            },
        )
        assert_status(r, 201, "POST /api/inventory/waste")
        tx = r.json_body["transaction"]
        ing_after = r.json_body["ingredient"]
        assert_eq(tx["tx_type"], "waste_out", "tx_type phải là waste_out")
        assert_eq(tx["reference_type"], "waste", "reference_type phải là waste")
        assert_float_close(tx["quantity_delta"], -125.0, 1e-6, "waste quantity_delta == -125")
        assert_eq(tx["total_cost"], 10_000, "waste total_cost == round(125 * 80) == 10,000")
        assert_float_close(ing_after["current_stock"], 2375.0, 1e-6, "stock sau waste == 2375")

    def tc_062() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        ing_id = state["ing_crud"]["id"]
        bad_cases = [
            ({"ingredient_id": ing_id, "quantity": 0, "reason": "Hỏng"}, 400),
            ({"ingredient_id": ing_id, "quantity": -10, "reason": "Hỏng"}, 400),
            ({"ingredient_id": ing_id, "quantity": 10, "reason": "   "}, 400),
            ({"ingredient_id": "00000000-0000-0000-0000-000000000000", "quantity": 10, "reason": "Hỏng"}, 404),
        ]
        for body, expected_status in bad_cases:
            r = ctx.client.request("POST", "/api/inventory/waste", token=tok, json_body=body)
            assert_status(r, expected_status, f"waste invalid {body}")

    def tc_063() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        # 3 ingredients: shortage (-100 * 80 = -8,000), surplus (+50 * 200 = +10,000), exact match (0)
        ing_short = state["ing_crud"]  # 2375ml @ 80
        ing_surp = state["ing_low"]    # 50g @ 200
        ing_exact = create_qa_ingredient(
            ctx,
            "st-exact",
            name="NL kiểm kho khớp QA",
            current_stock=300.0,
            min_stock=50.0,
            weighted_avg_cost=100.0,
        )

        r1 = ctx.client.request(
            "POST",
            "/api/stocktakes",
            token=tok,
            json_body={
                "note": "Kiểm kho định kỳ QA 1",
                "items": [
                    {"ingredient_id": ing_short["id"], "actual_stock": 2275.0, "note": "Hụt 100ml"},
                    {"ingredient_id": ing_surp["id"], "actual_stock": 100.0, "note": "Dư 50g"},
                    {"ingredient_id": ing_exact["id"], "actual_stock": 300.0, "note": "Khớp"},
                ],
            },
        )
        assert_status(r1, 201, "POST /api/stocktakes #1")
        st1 = r1.json_body
        state["stocktake1"] = st1
        prefix = vn_stocktake_prefix()
        assert_true(st1["stocktake_code"].startswith(prefix), f"stocktake_code phải bắt đầu {prefix}")
        seq1 = parse_stocktake_seq(st1["stocktake_code"])
        assert_eq(st1["status"], "completed", "stocktake status == completed")
        assert_eq(st1["total_variance_value"], 2_000, "total_variance_value == -8000 + 10000 + 0 = +2,000")

        by_iid = {i["ingredient_id"]: i for i in st1["items"]}
        assert_float_close(by_iid[ing_short["id"]]["variance_qty"], -100.0, 1e-6, "shortage qty")
        assert_eq(by_iid[ing_short["id"]]["variance_value"], -8_000, "shortage value")
        assert_float_close(by_iid[ing_surp["id"]]["variance_qty"], 50.0, 1e-6, "surplus qty")
        assert_eq(by_iid[ing_surp["id"]]["variance_value"], 10_000, "surplus value")

        # Verify current_stock updated to actual_stock
        assert_float_close(get_ingredient_by_id(ctx, ing_short["id"])["current_stock"], 2275.0, 1e-6, "stock short updated")
        assert_float_close(get_ingredient_by_id(ctx, ing_surp["id"])["current_stock"], 100.0, 1e-6, "stock surp updated")

        # Exact-match ingredient must NOT emit a 0-delta stocktake_adjust transaction
        exact_txs = get_ingredient_transactions(ctx, ingredient_id=ing_exact["id"], tx_type="stocktake_adjust")
        assert_eq(len(exact_txs), 0, "Chênh lệch 0 không được ghi bút toán stocktake_adjust")

        # Second stocktake increments sequence +1
        r2 = ctx.client.request(
            "POST",
            "/api/stocktakes",
            token=tok,
            json_body={
                "note": "Kiểm kho QA 2",
                "items": [{"ingredient_id": ing_exact["id"], "actual_stock": 295.0, "note": "Hụt 5g"}],
            },
        )
        assert_status(r2, 201, "POST /api/stocktakes #2")
        assert_eq(parse_stocktake_seq(r2.json_body["stocktake_code"]), seq1 + 1, "Mã kiểm kho tăng tuần tự +1")

    def tc_064() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        ing_id = state["ing_crud"]["id"]
        for bad in (
            {"items": []},
            {"items": [{"ingredient_id": ing_id, "actual_stock": -1.0}]},
            {"items": [{"ingredient_id": "unknown-ing", "actual_stock": 10.0}]},
        ):
            r = ctx.client.request("POST", "/api/stocktakes", token=tok, json_body=bad)
            assert_status(r, 400, f"stocktake invalid {bad}")

        lst = ctx.client.request("GET", "/api/stocktakes", token=tok)
        assert_status(lst, 200, "GET /api/stocktakes")
        assert_true(any(x["id"] == state["stocktake1"]["id"] for x in lst.json_body), "list chứa stocktake1")

        det = ctx.client.request("GET", f"/api/stocktakes/{state['stocktake1']['id']}", token=tok)
        assert_status(det, 200, "GET /api/stocktakes/{id}")
        assert_eq(len(det.json_body["items"]), 3, "detail chứa 3 dòng")

        assert_status(
            ctx.client.request("GET", "/api/stocktakes/00000000-0000-0000-0000-000000000000", token=tok),
            404,
            "GET unknown stocktake",
        )

    def tc_065() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        sup = create_qa_supplier(ctx, "exp-sup", name="NCC Test Hạn dùng")
        ing = create_qa_ingredient(ctx, "exp-ing", name="Sữa tươi hạn dùng QA", current_stock=0.0, min_stock=50.0)

        tag_in = f"EXP-IN14-{ctx.run_id[:4]}"
        tag_exact = f"EXP-EQ14-{ctx.run_id[:4]}"
        tag_out = f"EXP-OUT15-{ctx.run_id[:4]}"
        tag_draft = f"EXP-DRF-{ctx.run_id[:4]}"

        po_rec = ctx.client.request(
            "POST",
            "/api/purchase-orders",
            token=tok,
            json_body={
                "supplier_id": sup["id"],
                "items": [
                    {"ingredient_id": ing["id"], "quantity_in_purchase_unit": 1, "unit_price": 10_000, "batch_number": tag_in, "expiry_date": vn_date_offset_str(3)},
                    {"ingredient_id": ing["id"], "quantity_in_purchase_unit": 1, "unit_price": 10_000, "batch_number": tag_exact, "expiry_date": vn_date_offset_str(14)},
                    {"ingredient_id": ing["id"], "quantity_in_purchase_unit": 1, "unit_price": 10_000, "batch_number": tag_out, "expiry_date": vn_date_offset_str(15)},
                ],
            },
        )
        assert_status(po_rec, 201, "create PO for expiry alerts")
        assert_status(
            ctx.client.request("POST", f"/api/purchase-orders/{po_rec.json_body['id']}/receive", token=tok, json_body={}),
            200,
            "receive PO for expiry alerts",
        )
        # Draft PO batch expiring tomorrow must NOT appear in alerts
        assert_status(
            ctx.client.request(
                "POST",
                "/api/purchase-orders",
                token=tok,
                json_body={
                    "supplier_id": sup["id"],
                    "items": [{"ingredient_id": ing["id"], "quantity_in_purchase_unit": 1, "unit_price": 10_000, "batch_number": tag_draft, "expiry_date": vn_date_offset_str(1)}],
                },
            ),
            201,
            "create draft PO with near-expiry batch",
        )

        alerts = ctx.client.request("GET", "/api/inventory/alerts", token=tok).json_body
        batches = {b["batch_number"]: b for b in alerts["expiring_batches"]}
        assert_true(tag_in in batches, "Lô còn 3 ngày phải hiện cảnh báo")
        assert_true(tag_exact in batches, "Lô đúng 14 ngày phải hiện cảnh báo")
        assert_true(tag_out not in batches, "Lô còn 15 ngày không được hiện cảnh báo")
        assert_true(tag_draft not in batches, "Lô của PO draft không được hiện cảnh báo")
        assert_eq(alerts["expiring_count"], len(alerts["expiring_batches"]), "expiring_count khớp length")
        assert_eq(alerts["low_stock_count"], len(alerts["low_stock_items"]), "low_stock_count khớp length")
        assert_true(
            all(i["id"] != state["ing_inactive"]["id"] for i in alerts["low_stock_items"]),
            "Alerts không được chứa nguyên liệu inactive",
        )

    def tc_066() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        r = ctx.client.request(
            "GET",
            "/api/inventory/transactions",
            token=tok,
            query={"tx_type": "waste_out", "page": 0, "page_size": 999},
        )
        assert_status(r, 200, "GET /api/inventory/transactions clamp")
        assert_eq(r.json_body["page"], 1, "page=0 clamp về 1")
        assert_eq(r.json_body["page_size"], 200, "page_size=999 clamp về 200")
        assert_true(all(t["tx_type"] == "waste_out" for t in r.json_body["items"]), "Lọc tx_type=waste_out")

        assert_status(
            ctx.client.request("GET", "/api/inventory/transactions", token=tok, query={"tx_type": "invalid_tx"}),
            400,
            "invalid tx_type filter",
        )
        assert_status(
            ctx.client.request("GET", "/api/inventory/transactions", token=tok, query={"from_date": "27/12/2026"}),
            400,
            "invalid from_date filter",
        )

    def tc_067() -> None:
        if ctx.mode != "spawned" or ctx.db_path is None:
            raise SkipTest("Chỉ kiểm tra raw SQLite constraints trong chế độ spawned")
        copy_dir = Path(tempfile.mkdtemp(prefix="cafe_p3_qa_copy_"))
        copy_path = copy_dir / "copy.db"
        guard_not_dev_db(copy_path)
        try:
            src = open_sqlite_readonly(ctx.db_path)
            dst = sqlite3.connect(str(copy_path))
            try:
                src.backup(dst)
            finally:
                src.close()
                dst.close()

            conn = sqlite3.connect(str(copy_path))
            try:
                conn.execute("PRAGMA foreign_keys = ON")
                # 1. Default recipe partial unique index (variant_id IS NULL)
                row_def = conn.execute(
                    "SELECT product_id, ingredient_id FROM recipes WHERE variant_id IS NULL LIMIT 1"
                ).fetchone()
                assert_true(row_def is not None, "Phải có recipe mặc định để test unique index")
                raised_def = False
                try:
                    conn.execute(
                        "INSERT INTO recipes (id, product_id, variant_id, ingredient_id, quantity_required, notes, created_at, updated_at) "
                        "VALUES ('dup-def', ?, NULL, ?, 1.0, '', '2026-12-27T00:00:00Z', '2026-12-27T00:00:00Z')",
                        (row_def[0], row_def[1]),
                    )
                except sqlite3.IntegrityError:
                    raised_def = True
                assert_true(raised_def, "idx_recipes_prod_default_ing phải chặn trùng khi variant_id IS NULL")

                # 2. Variant recipe partial unique index (variant_id IS NOT NULL)
                row_var = conn.execute(
                    "SELECT product_id, variant_id, ingredient_id FROM recipes WHERE variant_id IS NOT NULL LIMIT 1"
                ).fetchone()
                assert_true(row_var is not None, "Phải có recipe variant override để test unique index")
                raised_var = False
                try:
                    conn.execute(
                        "INSERT INTO recipes (id, product_id, variant_id, ingredient_id, quantity_required, notes, created_at, updated_at) "
                        "VALUES ('dup-var', ?, ?, ?, 1.0, '', '2026-12-27T00:00:00Z', '2026-12-27T00:00:00Z')",
                        (row_var[0], row_var[1], row_var[2]),
                    )
                except sqlite3.IntegrityError:
                    raised_var = True
                assert_true(raised_var, "idx_recipes_prod_var_ing phải chặn trùng khi variant_id IS NOT NULL")

                # 3. FK RESTRICT: cannot delete ingredient referenced by recipes
                raised_fk = False
                try:
                    conn.execute("DELETE FROM ingredients WHERE id = ?", (row_def[1],))
                except sqlite3.IntegrityError:
                    raised_fk = True
                assert_true(raised_fk, "FK RESTRICT phải chặn xóa ingredient đang nằm trong recipes")
            finally:
                conn.close()
        finally:
            shutil.rmtree(copy_dir, ignore_errors=True)

    def tc_068() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        analysis = ctx.client.request("GET", "/api/recipes/cost-analysis", token=tok)
        assert_status(analysis, 200, "GET /api/recipes/cost-analysis after waste & stocktake")
        tva = analysis.json_body["theoretical_vs_actual"]
        assert_true(tva["total_waste_cost"] >= 10_000, "total_waste_cost phải phản ánh >= 10,000 từ waste QA")

        # Sum total_variance_value across all stocktakes and verify sign convention (-sum)
        sts = ctx.client.request("GET", "/api/stocktakes", token=tok).json_body
        sum_var = sum(int(s["total_variance_value"]) for s in sts)
        assert_eq(
            tva["total_stocktake_variance_cost"],
            -sum_var,
            "total_stocktake_variance_cost phải bằng -SUM(stocktakes.total_variance_value)",
        )

    runner.run("TC-P3-057", group, "RBAC /api/ingredients*, waste, transactions, alerts, stocktakes", tc_057)
    runner.run("TC-P3-058", group, "CRUD nguyên liệu, auto-WAC, trùng SKU 409 & ID lạ 404", tc_058)
    runner.run("TC-P3-059", group, "Validation nguyên liệu (trống, hệ số <= 0, giá/tồn tối thiểu âm)", tc_059)
    runner.run("TC-P3-060", group, "Tìm nguyên liệu tiếng Việt, lọc category/low_stock/inactive", tc_060)
    runner.run("TC-P3-061", group, "Xuất hủy POST /api/inventory/waste & tính đúng total_cost", tc_061)
    runner.run("TC-P3-062", group, "Validation xuất hủy (SL<=0, lý do rỗng, NL lạ 404)", tc_062)
    runner.run("TC-P3-063", group, "Kiểm kho KK-YYYYMMDD-01 tuần tự, chênh lệch thiếu/dư/khớp 0", tc_063)
    runner.run("TC-P3-064", group, "Validation, danh sách & chi tiết kiểm kho (ID lạ 404)", tc_064)
    runner.run("TC-P3-065", group, "Cảnh báo lô hết hạn đúng biên 14 ngày vs 15 ngày & loại trừ draft", tc_065)
    runner.run("TC-P3-066", group, "Lọc/clamp phân trang GET /api/inventory/transactions & validation", tc_066)
    runner.run("TC-P3-067", group, "Raw SQLite kiểm chứng 2 partial unique index recipes & FK RESTRICT", tc_067)
    runner.run("TC-P3-068", group, "Đối soát dấu chênh lệch kiểm kho & waste trong cost-analysis", tc_068)
