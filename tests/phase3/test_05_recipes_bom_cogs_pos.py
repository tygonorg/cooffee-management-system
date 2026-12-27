"""TC-P3-043..056: Recipes (BOM), Auto-Deduct, COGS Snapshot immutability, Negative Stock & Refund."""

from __future__ import annotations

from concurrent.futures import ThreadPoolExecutor

from common import (
    TestContext,
    TestRunner,
    assert_eq,
    assert_float_close,
    assert_status,
    assert_true,
    build_order_item,
    compute_expected_wac,
    compute_total_with_vat,
    create_qa_category,
    create_qa_ingredient,
    create_qa_product,
    create_qa_supplier,
    get_ingredient_by_id,
    get_ingredient_transactions,
    get_pos_menu,
    get_store_vat_percent,
)


def run(runner: TestRunner, ctx: TestContext) -> None:
    group = "BOM, COGS Snapshot & POS"
    state: dict = {}

    def _get_vat() -> int:
        if "vat" not in state:
            state["vat"] = get_store_vat_percent(ctx)
        return state["vat"]

    def _pay_order_directly(product_id: str, qty: int, *, variant_id: str | None = None, unit_price: int, role: str = "cashier") -> dict:
        tok = ctx.ensure_demo_tokens()[role]
        total = compute_total_with_vat(unit_price * qty, _get_vat())
        item: dict = {"product_id": product_id, "quantity": qty}
        if variant_id:
            item["variant_id"] = variant_id
        r = ctx.client.request(
            "POST",
            "/api/orders",
            token=tok,
            json_body={
                "channel": "take_away",
                "items": [item],
                "payments": [{"method": "cash", "amount": total, "cash_received": total}],
            },
        )
        assert_status(r, 201, "POST /api/orders direct pay")
        return r.json_body

    def tc_043() -> None:
        toks = ctx.ensure_demo_tokens()
        menu = get_pos_menu(ctx)
        sample_pid = menu["products"][0]["id"]
        state["menu"] = menu

        # Unauth -> 401
        assert_status(
            ctx.client.request("GET", f"/api/products/{sample_pid}/recipes"),
            401,
            "unauth GET /api/products/{id}/recipes",
        )
        assert_status(
            ctx.client.request("PUT", f"/api/products/{sample_pid}/recipes", json_body={"lines": []}),
            401,
            "unauth PUT /api/products/{id}/recipes",
        )
        assert_status(
            ctx.client.request("GET", "/api/recipes/cost-analysis"),
            401,
            "unauth GET /api/recipes/cost-analysis",
        )

        # cashier & barista CAN read product recipes (200), but CANNOT update or read cost-analysis (403)
        for role in ("cashier", "barista"):
            assert_status(
                ctx.client.request("GET", f"/api/products/{sample_pid}/recipes", token=toks[role]),
                200,
                f"{role} GET /api/products/{{id}}/recipes",
            )
            assert_status(
                ctx.client.request(
                    "PUT",
                    f"/api/products/{sample_pid}/recipes",
                    token=toks[role],
                    json_body={"variant_id": None, "lines": []},
                ),
                403,
                f"{role} PUT /api/products/{{id}}/recipes",
            )
            assert_status(
                ctx.client.request("GET", "/api/recipes/cost-analysis", token=toks[role]),
                403,
                f"{role} GET /api/recipes/cost-analysis",
            )

    def tc_044() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        products = {p["sku"]: p for p in state["menu"]["products"]}
        es01 = products["ES01"]
        r = ctx.client.request("GET", f"/api/products/{es01['id']}/recipes", token=tok)
        assert_status(r, 200, "GET /api/products/ES01/recipes")
        body = r.json_body
        assert_eq(body["threshold_percent"], 35.0, "threshold_percent phải là 35.0")
        variants = {v["variant_name"]: v for v in body["variant_recipes"]}
        if "Double" in variants:
            assert_true(variants["Double"]["uses_fallback"] is False, "ES01 Double dùng override riêng")
        fallback_vars = [v for name, v in variants.items() if name != "Double"]
        for fv in fallback_vars:
            assert_true(fv["uses_fallback"] is True, f"Biến thể {fv['variant_name']} phải uses_fallback=True")

        nf = ctx.client.request("GET", "/api/products/00000000-0000-0000-0000-000000000000/recipes", token=tok)
        assert_status(nf, 404, "GET recipes unknown product")

    def tc_045() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        cat = create_qa_category(ctx, "BOM")
        prod = create_qa_product(
            ctx,
            cat["id"],
            "BOM1",
            name="Cà phê BOM QA",
            base_price=100_000,
            variants=[
                {"name": "Size M", "price_adjustment": 0, "is_default": True, "sort_order": 1},
                {"name": "Size L", "price_adjustment": 20_000, "is_default": False, "sort_order": 2},
            ],
        )
        prod_nobom = create_qa_product(ctx, cat["id"], "NBOM", name="Món không BOM QA", base_price=50_000)
        ing = create_qa_ingredient(
            ctx,
            "bom-main",
            name="Bột kiểm thử BOM",
            base_unit="g",
            purchase_unit="kg",
            conversion_factor=1000.0,
            current_stock=2000.0,
            min_stock=100.0,
            weighted_avg_cost=100.0,
            last_purchase_price=100_000,
        )
        state["cat"] = cat
        state["prod"] = prod
        state["prod_nobom"] = prod_nobom
        state["ing"] = ing

        # Exact boundary: 350g * 100 = 35,000 -> 35.0% -> warning MUST be False
        r_35 = ctx.client.request(
            "PUT",
            f"/api/products/{prod['id']}/recipes",
            token=tok,
            json_body={"variant_id": None, "lines": [{"ingredient_id": ing["id"], "quantity_required": 350.0}]},
        )
        assert_status(r_35, 200, "PUT default BOM at 35.0%")
        dr = r_35.json_body["default_recipe"]
        assert_eq(dr["estimated_cogs"], 35_000, "estimated_cogs tại 35.0%")
        assert_eq(dr["gross_profit"], 65_000, "gross_profit tại 35.0%")
        assert_float_close(dr["food_cost_percent"], 35.0, 1e-6, "food_cost_percent == 35.0")
        assert_true(dr["high_cost_warning"] is False, "35.0% không được bật high_cost_warning")

        # 351g * 100 = 35,100 -> 35.1% -> warning MUST be True
        r_warn = ctx.client.request(
            "PUT",
            f"/api/products/{prod['id']}/recipes",
            token=tok,
            json_body={"variant_id": None, "lines": [{"ingredient_id": ing["id"], "quantity_required": 351.0}]},
        )
        assert_status(r_warn, 200, "PUT default BOM at 35.1%")
        dr_w = r_warn.json_body["default_recipe"]
        assert_eq(dr_w["estimated_cogs"], 35_100, "estimated_cogs tại 35.1%")
        assert_float_close(dr_w["food_cost_percent"], 35.1, 1e-6, "food_cost_percent == 35.1")
        assert_true(dr_w["high_cost_warning"] is True, "35.1% phải bật high_cost_warning=True")

        # Set reasonable default BOM (20g = 2,000 VND) and Size L override (45g = 4,500 VND)
        size_l = next(v for v in prod["variants"] if v["name"] == "Size L")
        state["size_l"] = size_l
        state["size_m"] = next(v for v in prod["variants"] if v["name"] == "Size M")

        assert_status(
            ctx.client.request(
                "PUT",
                f"/api/products/{prod['id']}/recipes",
                token=tok,
                json_body={"variant_id": None, "lines": [{"ingredient_id": ing["id"], "quantity_required": 20.0}]},
            ),
            200,
            "PUT default BOM 20g",
        )
        ov = ctx.client.request(
            "PUT",
            f"/api/products/{prod['id']}/recipes",
            token=tok,
            json_body={
                "variant_id": size_l["id"],
                "lines": [{"ingredient_id": ing["id"], "quantity_required": 45.0, "notes": "Size lớn"}],
            },
        )
        assert_status(ov, 200, "PUT Size L override BOM 45g")
        l_group = next(v for v in ov.json_body["variant_recipes"] if v["variant_id"] == size_l["id"])
        assert_true(l_group["uses_fallback"] is False, "Size L phải có override riêng")
        assert_eq(l_group["estimated_cogs"], 4_500, "Size L COGS = 45 * 100")

    def tc_046() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        pid = state["prod"]["id"]
        ing_id = state["ing"]["id"]
        bad_bodies = [
            {
                "variant_id": None,
                "lines": [
                    {"ingredient_id": ing_id, "quantity_required": 10.0},
                    {"ingredient_id": ing_id, "quantity_required": 5.0},
                ],
            },
            {"variant_id": None, "lines": [{"ingredient_id": ing_id, "quantity_required": 0.0}]},
            {"variant_id": None, "lines": [{"ingredient_id": ing_id, "quantity_required": -2.0}]},
            {"variant_id": "foreign-variant-id", "lines": [{"ingredient_id": ing_id, "quantity_required": 5.0}]},
            {"variant_id": None, "lines": [{"ingredient_id": "missing-ing-id", "quantity_required": 5.0}]},
        ]
        for body in bad_bodies:
            r = ctx.client.request("PUT", f"/api/products/{pid}/recipes", token=tok, json_body=body)
            assert_status(r, 400, f"PUT recipes invalid {body}")

    def tc_047() -> None:
        prod = state["prod"]
        ing = state["ing"]
        before = get_ingredient_by_id(ctx, ing["id"])["current_stock"]
        # Sell 3 cups of default Size M (20g * 3 = 60g) -> snapshot = 2,000 VND/cup
        order = _pay_order_directly(prod["id"], 3, variant_id=state["size_m"]["id"], unit_price=100_000)
        state["order_direct"] = order
        assert_eq(order["items"][0]["unit_cost_snapshot"], 2_000, "unit_cost_snapshot == 2,000")

        after = get_ingredient_by_id(ctx, ing["id"])["current_stock"]
        assert_float_close(after, before - 60.0, 1e-6, "Phải trừ đúng 60g (20g * 3)")

        txs = get_ingredient_transactions(ctx, ingredient_id=ing["id"], tx_type="sale_deduct")
        tx = next((t for t in txs if t["reference_id"] == order["id"]), None)
        assert_true(tx is not None, "Phải ghi inventory_transactions sale_deduct")
        assert_eq(tx["reference_type"], "order", "reference_type phải là order")
        assert_float_close(tx["quantity_delta"], -60.0, 1e-6, "sale_deduct delta == -60")

    def tc_048() -> None:
        tok = ctx.ensure_demo_tokens()["cashier"]
        prod = state["prod"]
        ing_id = state["ing"]["id"]
        before = get_ingredient_by_id(ctx, ing_id)["current_stock"]

        # Create OPEN draft order -> MUST NOT deduct stock yet & unit_cost_snapshot == 0
        draft = ctx.client.request(
            "POST",
            "/api/orders",
            token=tok,
            json_body={
                "channel": "take_away",
                "items": [{"product_id": prod["id"], "variant_id": state["size_m"]["id"], "quantity": 2}],
            },
        )
        assert_status(draft, 201, "create open draft order")
        d = draft.json_body
        assert_eq(d["status"], "open", "status phải là open")
        assert_eq(d["items"][0]["unit_cost_snapshot"], 0, "Đơn nháp chưa thanh toán phải giữ unit_cost_snapshot=0")
        assert_float_close(
            get_ingredient_by_id(ctx, ing_id)["current_stock"],
            before,
            1e-6,
            "Đơn nháp chưa thanh toán không được trừ kho",
        )

        # Now pay -> deducts 40g and snapshots 2,000 VND
        total = compute_total_with_vat(200_000, _get_vat())
        paid = ctx.client.request(
            "POST",
            f"/api/orders/{d['id']}/pay",
            token=tok,
            json_body={"payments": [{"method": "cash", "amount": total, "cash_received": total}]},
        )
        assert_status(paid, 200, "pay open order with BOM")
        assert_eq(paid.json_body["items"][0]["unit_cost_snapshot"], 2_000, "Sau /pay phải chốt unit_cost_snapshot=2,000")
        assert_float_close(
            get_ingredient_by_id(ctx, ing_id)["current_stock"],
            before - 40.0,
            1e-6,
            "Sau /pay phải trừ đúng 40g",
        )
        state["order_paid_for_refund_false"] = paid.json_body

    def tc_049() -> None:
        prod = state["prod"]
        ing_id = state["ing"]["id"]
        before = get_ingredient_by_id(ctx, ing_id)["current_stock"]

        # Sell 2 cups of Size L (override = 45g * 2 = 90g, snapshot = 4,500 VND/cup)
        order_l = _pay_order_directly(prod["id"], 2, variant_id=state["size_l"]["id"], unit_price=120_000)
        assert_eq(order_l["items"][0]["unit_cost_snapshot"], 4_500, "Size L snapshot == 4,500")
        assert_float_close(
            get_ingredient_by_id(ctx, ing_id)["current_stock"],
            before - 90.0,
            1e-6,
            "Size L phải trừ 90g theo override BOM",
        )

        # Also test seeded ES01 Double override (30g Arabica)
        tok = ctx.ensure_demo_tokens()["admin"]
        arabica = next(
            i for i in ctx.client.request("GET", "/api/ingredients", token=tok).json_body
            if i["sku"] == "NL-CAFE-ARABICA"
        )
        arabica_before = arabica["current_stock"]
        es01 = next(p for p in state["menu"]["products"] if p["sku"] == "ES01")
        if any(v["name"] == "Double" for v in es01.get("variants", [])):
            item, unit_p = build_order_item(state["menu"], es01, qty=1, variant_name="Double")
            total = compute_total_with_vat(unit_p, _get_vat())
            r_es = ctx.client.request(
                "POST",
                "/api/orders",
                token=ctx.ensure_demo_tokens()["cashier"],
                json_body={
                    "channel": "take_away",
                    "items": [item],
                    "payments": [{"method": "cash", "amount": total, "cash_received": total}],
                },
            )
            assert_status(r_es, 201, "sell ES01 Double")
            arabica_after = get_ingredient_by_id(ctx, arabica["id"])["current_stock"]
            assert_float_close(arabica_after, arabica_before - 30.0, 1e-6, "ES01 Double phải trừ 30g Arabica")

    def tc_050() -> None:
        prod_nb = state["prod_nobom"]
        order = _pay_order_directly(prod_nb["id"], 1, unit_price=50_000)
        assert_eq(order["items"][0]["unit_cost_snapshot"], 0, "Món không BOM phải giữ unit_cost_snapshot=0")
        txs = get_ingredient_transactions(ctx, tx_type="sale_deduct")
        assert_true(
            all(t["reference_id"] != order["id"] for t in txs),
            "Món không BOM không được sinh transaction sale_deduct",
        )

    def tc_051() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        sup = create_qa_supplier(ctx, "snap-sup", name="NCC Test Snapshot")
        ing_s = create_qa_ingredient(
            ctx,
            "snap-ing",
            name="Cà phê Snapshot QA",
            base_unit="g",
            purchase_unit="kg",
            conversion_factor=1000.0,
            current_stock=200.0,
            min_stock=50.0,
            weighted_avg_cost=500.0,
            last_purchase_price=500_000,
        )
        prod_s = create_qa_product(ctx, state["cat"]["id"], "SNAP", name="Món Snapshot QA", base_price=80_000)
        assert_status(
            ctx.client.request(
                "PUT",
                f"/api/products/{prod_s['id']}/recipes",
                token=tok,
                json_body={"variant_id": None, "lines": [{"ingredient_id": ing_s["id"], "quantity_required": 20.0}]},
            ),
            200,
            "set BOM for snapshot test",
        )
        # Sell 2 cups at old WAC (500 VND/g -> 10,000 VND/cup); remaining stock = 160g
        old_order = _pay_order_directly(prod_s["id"], 2, unit_price=80_000)
        assert_eq(old_order["items"][0]["unit_cost_snapshot"], 10_000, "old_order snapshot = 10,000")

        # Receive PO with DOUBLE price (1,000,000 VND/kg = 1,000 VND/g)
        po = ctx.client.request(
            "POST",
            "/api/purchase-orders",
            token=tok,
            json_body={
                "supplier_id": sup["id"],
                "items": [{"ingredient_id": ing_s["id"], "quantity_in_purchase_unit": 1.0, "unit_price": 1_000_000}],
            },
        )
        assert_status(po, 201, "create double-price PO")
        assert_status(
            ctx.client.request("POST", f"/api/purchase-orders/{po.json_body['id']}/receive", token=tok, json_body={}),
            200,
            "receive double-price PO",
        )
        expected_new_wac = compute_expected_wac(160.0, 500.0, 1000.0, 1000.0)
        expected_new_cogs = round(20.0 * expected_new_wac)

        ing_after = get_ingredient_by_id(ctx, ing_s["id"])
        assert_float_close(ing_after["weighted_avg_cost"], expected_new_wac, 1e-4, "WAC mới tăng sau PO giá gấp đôi")

        # Old order snapshot MUST stay IMMUTABLE at 10,000 VND!
        reloaded_old = ctx.client.request("GET", f"/api/orders/{old_order['id']}", token=tok).json_body
        assert_eq(
            reloaded_old["items"][0]["unit_cost_snapshot"],
            10_000,
            "Đơn cũ unit_cost_snapshot TUYỆT ĐỐI không được đổi sau khi nhập giá mới",
        )

        # Recipe estimate & new order MUST reflect the new WAC
        rec_after = ctx.client.request("GET", f"/api/products/{prod_s['id']}/recipes", token=tok).json_body
        assert_eq(rec_after["default_recipe"]["estimated_cogs"], expected_new_cogs, "Dự toán BOM phải dùng WAC mới")
        new_order = _pay_order_directly(prod_s["id"], 1, unit_price=80_000)
        assert_eq(new_order["items"][0]["unit_cost_snapshot"], expected_new_cogs, "Đơn mới phải snapshot WAC mới")

    def tc_052() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        ing_n = create_qa_ingredient(
            ctx,
            "neg-sale",
            name="Nguyên liệu cho phép tồn âm QA",
            base_unit="g",
            purchase_unit="kg",
            conversion_factor=1000.0,
            current_stock=15.0,
            min_stock=10.0,
            weighted_avg_cost=400.0,
        )
        prod_n = create_qa_product(ctx, state["cat"]["id"], "NEGS", name="Món Bán Tồn Âm QA", base_price=60_000)
        assert_status(
            ctx.client.request(
                "PUT",
                f"/api/products/{prod_n['id']}/recipes",
                token=tok,
                json_body={"variant_id": None, "lines": [{"ingredient_id": ing_n["id"], "quantity_required": 20.0}]},
            ),
            200,
            "set BOM for negative stock test",
        )
        # Need 40g, only 15g in stock -> MUST succeed (201) and stock becomes -25g
        order_n = _pay_order_directly(prod_n["id"], 2, unit_price=60_000)
        assert_eq(order_n["status"], "paid", "Bán vượt tồn kho vẫn phải thanh toán thành công")
        assert_eq(order_n["items"][0]["unit_cost_snapshot"], 8_000, "snapshot vẫn tính đúng 20*400=8,000")

        ing_after = get_ingredient_by_id(ctx, ing_n["id"])
        assert_float_close(ing_after["current_stock"], -25.0, 1e-6, "Tồn kho phải âm đúng -25g")
        assert_true(ing_after["is_negative_stock"] is True, "is_negative_stock phải True")
        assert_true(ing_after["is_low_stock"] is True, "is_low_stock phải True")

        alerts = ctx.client.request("GET", "/api/inventory/alerts", token=tok).json_body
        assert_true(
            any(i["id"] == ing_n["id"] for i in alerts["low_stock_items"]),
            "Nguyên liệu tồn âm phải xuất hiện trong /api/inventory/alerts",
        )
        assert_true(alerts["negative_stock_count"] >= 1, "negative_stock_count phải >= 1")
        state["neg_order"] = order_n
        state["neg_ing"] = ing_n

    def tc_053() -> None:
        mgr_tok = ctx.ensure_demo_tokens()["manager"]
        order = state["order_paid_for_refund_false"]
        ing_id = state["ing"]["id"]
        before = get_ingredient_by_id(ctx, ing_id)["current_stock"]

        # Default (omit restore_inventory -> false)
        r = ctx.client.request(
            "POST",
            f"/api/orders/{order['id']}/refund",
            token=mgr_tok,
            json_body={"reason": "Khách đổi ý sau khi pha xong"},
        )
        assert_status(r, 200, "refund with default restore_inventory=false")
        assert_float_close(
            get_ingredient_by_id(ctx, ing_id)["current_stock"],
            before,
            1e-6,
            "restore_inventory=false không được hoàn tồn kho",
        )
        restores = get_ingredient_transactions(ctx, ingredient_id=ing_id, tx_type="refund_restore")
        assert_true(
            all(t["reference_id"] != order["id"] for t in restores),
            "restore_inventory=false không được sinh transaction refund_restore",
        )

    def tc_054() -> None:
        mgr_tok = ctx.ensure_demo_tokens()["manager"]
        order = state["order_direct"]  # 3 cups * 20g = 60g deducted
        ing_id = state["ing"]["id"]
        before = get_ingredient_by_id(ctx, ing_id)["current_stock"]

        r = ctx.client.request(
            "POST",
            f"/api/orders/{order['id']}/refund",
            token=mgr_tok,
            json_body={"reason": "Hủy đơn trước khi pha", "restore_inventory": True},
        )
        assert_status(r, 200, "refund with restore_inventory=true")
        assert_float_close(
            get_ingredient_by_id(ctx, ing_id)["current_stock"],
            before + 60.0,
            1e-6,
            "restore_inventory=true phải hoàn đúng +60g",
        )
        restores = get_ingredient_transactions(ctx, ingredient_id=ing_id, tx_type="refund_restore")
        tx = next((t for t in restores if t["reference_id"] == order["id"]), None)
        assert_true(tx is not None, "Phải ghi transaction refund_restore")
        assert_float_close(tx["quantity_delta"], 60.0, 1e-6, "refund_restore delta == +60")
        state["refund_restore_order_id"] = order["id"]

    def tc_055() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        r = ctx.client.request("GET", "/api/recipes/cost-analysis", token=tok)
        assert_status(r, 200, "GET /api/recipes/cost-analysis")
        body = r.json_body
        assert_eq(body["threshold_percent"], 35.0, "threshold_percent == 35.0")
        assert_eq(body["total_products"], len(body["items"]), "total_products phải khớp số item")
        assert_true(body["products_with_recipe"] >= 6, "Ít nhất 6 món seed + QA có BOM")

        tva = body["theoretical_vs_actual"]
        assert_true(tva["total_sales_revenue"] > 0, "total_sales_revenue phải > 0")
        assert_true(tva["total_snapshot_cogs"] > 0, "total_snapshot_cogs phải > 0")
        assert_eq(
            tva["actual_total_cost"],
            tva["total_snapshot_cogs"] + tva["total_waste_cost"] + tva["total_stocktake_variance_cost"],
            "actual_total_cost công thức phải khớp",
        )
        assert_eq(
            tva["variance_amount"],
            tva["actual_total_cost"] - tva["total_snapshot_cogs"],
            "variance_amount công thức phải khớp",
        )
        assert_eq(
            tva["gross_profit_snapshot"],
            tva["total_sales_revenue"] - tva["total_snapshot_cogs"],
            "gross_profit_snapshot công thức phải khớp",
        )

    def tc_056() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        ing_c = create_qa_ingredient(
            ctx,
            "conc-pos",
            name="Nguyên liệu POS song song",
            current_stock=500.0,
            min_stock=50.0,
            weighted_avg_cost=100.0,
        )
        prod_c = create_qa_product(ctx, state["cat"]["id"], "CONC", name="Món POS Song Song", base_price=50_000)
        assert_status(
            ctx.client.request(
                "PUT",
                f"/api/products/{prod_c['id']}/recipes",
                token=tok,
                json_body={"variant_id": None, "lines": [{"ingredient_id": ing_c["id"], "quantity_required": 25.0}]},
            ),
            200,
            "set BOM for concurrent POS sales",
        )
        cashier_tok = ctx.ensure_demo_tokens()["cashier"]
        total = compute_total_with_vat(50_000, _get_vat())

        def _sell(_: int) -> int:
            resp = ctx.client.request(
                "POST",
                "/api/orders",
                token=cashier_tok,
                json_body={
                    "channel": "take_away",
                    "items": [{"product_id": prod_c["id"], "quantity": 1}],
                    "payments": [{"method": "cash", "amount": total, "cash_received": total}],
                },
            )
            return resp.status

        with ThreadPoolExecutor(max_workers=4) as pool:
            statuses = list(pool.map(_sell, range(4)))
        assert_eq(statuses, [201, 201, 201, 201], f"4 đơn POS song song phải đều 201: {statuses}")
        assert_float_close(
            get_ingredient_by_id(ctx, ing_c["id"])["current_stock"],
            400.0,
            1e-6,
            "Tồn kho sau 4 đơn song song phải = 500 - 4*25 = 400",
        )
        deducts = get_ingredient_transactions(ctx, ingredient_id=ing_c["id"], tx_type="sale_deduct")
        assert_eq(len(deducts), 4, "Phải có đúng 4 dòng sale_deduct")
        assert_float_close(sum(t["quantity_delta"] for t in deducts), -100.0, 1e-6, "Tổng sale_deduct == -100")

    runner.run("TC-P3-043", group, "RBAC Recipes: cashier/barista đọc được, PUT & cost-analysis bị 403", tc_043)
    runner.run("TC-P3-044", group, "GET /api/products/{id}/recipes fallback & override ES01 Double", tc_044)
    runner.run("TC-P3-045", group, "PUT BOM & ranh giới high_cost_warning (35.0% False vs 35.1% True)", tc_045)
    runner.run("TC-P3-046", group, "Validation PUT recipes (trùng NL, SL<=0, variant/NL lạ)", tc_046)
    runner.run("TC-P3-047", group, "Bán thanh toán ngay trừ kho, ghi sale_deduct & unit_cost_snapshot", tc_047)
    runner.run("TC-P3-048", group, "Đơn nháp open giữ snapshot=0 & chưa trừ kho đến khi /pay", tc_048)
    runner.run("TC-P3-049", group, "Bán biến thể override trừ đúng định lượng Size (QA + ES01 Double)", tc_049)
    runner.run("TC-P3-050", group, "Món chưa gắn BOM giữ snapshot=0 & không trừ kho", tc_050)
    runner.run("TC-P3-051", group, "Nhập PO giá gấp đôi KHÔNG làm đổi unit_cost_snapshot đơn cũ", tc_051)
    runner.run("TC-P3-052", group, "Bán vượt tồn (tồn âm) vẫn 201 & xuất hiện trong alerts", tc_052)
    runner.run("TC-P3-053", group, "Hoàn tiền mặc định restore_inventory=false không hoàn kho", tc_053)
    runner.run("TC-P3-054", group, "Hoàn tiền restore_inventory=true hoàn kho kèm refund_restore", tc_054)
    runner.run("TC-P3-055", group, "GET /api/recipes/cost-analysis & đối soát theoretical_vs_actual", tc_055)
    runner.run("TC-P3-056", group, "Concurrency 4 đơn POS song song cùng 1 nguyên liệu không mất trừ kho", tc_056)
