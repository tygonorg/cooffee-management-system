"""TC-P4-030..042: Promotions CRUD (Voucher, Happy Hour, Combo), RBAC & /api/promotions/evaluate."""

from __future__ import annotations

from datetime import datetime, timedelta, timezone

from common import (
    TestContext,
    TestRunner,
    assert_eq,
    assert_error_json,
    assert_status,
    assert_true,
    build_order_item,
    create_qa_category,
    create_qa_product,
    create_qa_promotion,
    get_pos_menu,
    get_store_settings,
)


def run(runner: TestRunner, ctx: TestContext) -> None:
    group = "Promotions & Evaluate"
    tag = ctx.run_id[:5].upper()

    state = {
        "cat": None,
        "p_a": None,
        "p_b": None,
        "voucher": None,
        "hh_day": None,
        "hh_night": None,
        "combo": None,
    }

    def ensure_products() -> tuple[dict, dict]:
        if state["cat"] is None:
            state["cat"] = create_qa_category(ctx, "promo")
        if state["p_a"] is None:
            state["p_a"] = create_qa_product(ctx, state["cat"]["id"], "PA", base_price=50_000)
        if state["p_b"] is None:
            state["p_b"] = create_qa_product(ctx, state["cat"]["id"], "PB", base_price=40_000)
        return state["p_a"], state["p_b"]

    def tc_030() -> None:
        admin_tok = ctx.ensure_demo_tokens()["admin"]
        cashier_tok = ctx.ensure_demo_tokens()["cashier"]
        barista_tok = ctx.ensure_demo_tokens()["barista"]
        sample_id = ctx.client.request("GET", "/api/promotions", token=admin_tok).json_body[0]["id"]

        # Unauth -> 401 on all
        for method, path, body in (
            ("GET", "/api/promotions", None),
            ("GET", f"/api/promotions/{sample_id}", None),
            ("POST", "/api/promotions", {"name": "Unauth", "promo_type": "voucher", "discount_type": "fixed", "discount_value": 1000, "code": "UA1"}),
            ("PUT", f"/api/promotions/{sample_id}", {"name": "Unauth"}),
            ("DELETE", f"/api/promotions/{sample_id}", None),
            ("POST", "/api/promotions/evaluate", {"items": [], "subtotal": 100_000}),
        ):
            assert_status(ctx.client.request(method, path, json_body=body), 401, f"unauth {method} {path}")

        # Both barista & cashier can read list/detail
        for role, tok in (("barista", barista_tok), ("cashier", cashier_tok)):
            assert_status(ctx.client.request("GET", "/api/promotions", token=tok), 200, f"{role} GET list")
            assert_status(ctx.client.request("GET", f"/api/promotions/{sample_id}", token=tok), 200, f"{role} GET detail")
            # Neither can mutate
            assert_status(
                ctx.client.request(
                    "POST",
                    "/api/promotions",
                    token=tok,
                    json_body={"name": "Deny", "promo_type": "voucher", "discount_type": "fixed", "discount_value": 1000, "code": f"DN{role[:2]}"},
                ),
                403,
                f"{role} POST promo",
            )
            assert_status(
                ctx.client.request("PATCH", f"/api/promotions/{sample_id}", token=tok, json_body={"is_active": False}),
                403,
                f"{role} PATCH promo",
            )
            assert_status(
                ctx.client.request("DELETE", f"/api/promotions/{sample_id}", token=tok),
                403,
                f"{role} DELETE promo",
            )

        # Evaluate: cashier allowed (200), barista forbidden (403)
        assert_status(
            ctx.client.request("POST", "/api/promotions/evaluate", token=cashier_tok, json_body={"items": [], "subtotal": 100_000}),
            200,
            "cashier POST /api/promotions/evaluate",
        )
        assert_status(
            ctx.client.request("POST", "/api/promotions/evaluate", token=barista_tok, json_body={"items": [], "subtotal": 100_000}),
            403,
            "barista POST /api/promotions/evaluate",
        )

    def tc_031() -> None:
        v = create_qa_promotion(
            ctx,
            name=f"Voucher QA {tag}",
            promo_type="voucher",
            discount_type="percent",
            discount_value=20,
            code=f" qa {tag.lower()} 20 ",
            max_discount_amount=30_000,
            min_order_amount=100_000,
            role="manager",
        )
        assert_eq(v["code"], f"QA{tag}20", "Mã voucher phải tự UPPERCASE và bỏ khoảng trắng")
        assert_eq(v["usage_count"], 0, "usage_count khởi tạo phải là 0")
        state["voucher"] = v

        # Duplicate code (different case/spaces) -> 409
        mgr_tok = ctx.ensure_demo_tokens()["manager"]
        dup = ctx.client.request(
            "POST",
            "/api/promotions",
            token=mgr_tok,
            json_body={
                "name": "Voucher trùng mã",
                "promo_type": "voucher",
                "discount_type": "fixed",
                "discount_value": 10_000,
                "code": f"qa{tag.lower()} 20",
            },
        )
        assert_status(dup, 409, "Trùng mã voucher phải trả 409")
        assert_error_json(dup, "duplicate voucher code")

        # Unknown ID -> 404
        assert_status(
            ctx.client.request("GET", "/api/promotions/00000000-0000-0000-0000-000000000000", token=mgr_tok),
            404,
            "GET promotion lạ phải trả 404",
        )

    def tc_032() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        # Bad HH:MM formats & start == end
        for bad in (
            {"happy_hour_start": "25:00", "happy_hour_end": "17:00"},
            {"happy_hour_start": "9:00", "happy_hour_end": "12:00"},
            {"happy_hour_start": "14:60", "happy_hour_end": "17:00"},
            {"happy_hour_start": "14:00", "happy_hour_end": "14:00"},
            {"happy_hour_start": "14:00"},
        ):
            payload = {
                "name": "Bad HH",
                "promo_type": "happy_hour",
                "discount_type": "percent",
                "discount_value": 10,
                **bad,
            }
            assert_status(ctx.client.request("POST", "/api/promotions", token=tok, json_body=payload), 400, f"bad HH {bad}")

        hh_day = create_qa_promotion(
            ctx,
            name=f"Happy Hour QA Ngày {tag}",
            promo_type="happy_hour",
            discount_type="percent",
            discount_value=10,
            code="SHOULD_BE_STRIPPED",
            happy_hour_start="14:00",
            happy_hour_end="17:00",
        )
        assert_true(hh_day.get("code") is None, "Happy Hour phải bỏ code")
        state["hh_day"] = hh_day

        hh_night = create_qa_promotion(
            ctx,
            name=f"Happy Hour QA Đêm {tag}",
            promo_type="happy_hour",
            discount_type="fixed",
            discount_value=12_000,
            happy_hour_start="22:00",
            happy_hour_end="02:00",
        )
        state["hh_night"] = hh_night

    def tc_033() -> None:
        p_a, p_b = ensure_products()
        tok = ctx.ensure_demo_tokens()["admin"]
        # Empty combo_items -> 400
        assert_status(
            ctx.client.request(
                "POST",
                "/api/promotions",
                token=tok,
                json_body={"name": "Empty combo", "promo_type": "combo", "discount_type": "fixed", "discount_value": 10_000, "combo_items": []},
            ),
            400,
            "combo rỗng phải trả 400",
        )
        # Non-existent product -> 400
        assert_status(
            ctx.client.request(
                "POST",
                "/api/promotions",
                token=tok,
                json_body={
                    "name": "Ghost combo",
                    "promo_type": "combo",
                    "discount_type": "fixed",
                    "discount_value": 10_000,
                    "combo_items": [{"product_id": "00000000-0000-0000-0000-000000000000", "min_quantity": 1}],
                },
            ),
            400,
            "combo sản phẩm không tồn tại phải trả 400",
        )
        # min_quantity <= 0 -> 400
        assert_status(
            ctx.client.request(
                "POST",
                "/api/promotions",
                token=tok,
                json_body={
                    "name": "Zero qty combo",
                    "promo_type": "combo",
                    "discount_type": "fixed",
                    "discount_value": 10_000,
                    "combo_items": [{"product_id": p_a["id"], "min_quantity": 0}],
                },
            ),
            400,
            "combo min_quantity=0 phải trả 400",
        )

        combo = create_qa_promotion(
            ctx,
            name=f"Combo QA {tag}",
            promo_type="combo",
            discount_type="fixed",
            discount_value=25_000,
            code="STRIPPED",
            combo_items=[
                {"product_id": p_a["id"], "min_quantity": 2},
                {"product_id": p_b["id"], "min_quantity": 1},
            ],
        )
        assert_true(combo.get("code") is None, "Combo phải bỏ code")
        skus = {ci["product_sku"] for ci in combo["combo_items"]}
        assert_eq(skus, {p_a["sku"], p_b["sku"]}, "Combo view phải enrich đủ product_sku")
        state["combo"] = combo

    def tc_034() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        now = datetime.now(timezone.utc)
        bad_cases = [
            {"name": "Bad type", "promo_type": "flash_sale", "discount_type": "fixed", "discount_value": 5_000},
            {"name": "Bad disc type", "promo_type": "voucher", "code": "BT1", "discount_type": "bogo", "discount_value": 5_000},
            {"name": "Zero val", "promo_type": "voucher", "code": "BT2", "discount_type": "fixed", "discount_value": 0},
            {"name": "Pct > 100", "promo_type": "voucher", "code": "BT3", "discount_type": "percent", "discount_value": 101},
            {"name": "Neg cap", "promo_type": "voucher", "code": "BT4", "discount_type": "percent", "discount_value": 10, "max_discount_amount": -1},
            {"name": "Neg min", "promo_type": "voucher", "code": "BT5", "discount_type": "fixed", "discount_value": 5_000, "min_order_amount": -1},
            {"name": "Zero limit", "promo_type": "voucher", "code": "BT6", "discount_type": "fixed", "discount_value": 5_000, "usage_limit": 0},
            {
                "name": "End < Start",
                "promo_type": "voucher",
                "code": "BT7",
                "discount_type": "fixed",
                "discount_value": 5_000,
                "start_at": (now + timedelta(days=2)).isoformat(),
                "end_at": (now + timedelta(days=1)).isoformat(),
            },
            {"name": "Voucher no code", "promo_type": "voucher", "discount_type": "fixed", "discount_value": 5_000},
        ]
        for idx, body in enumerate(bad_cases):
            resp = ctx.client.request("POST", "/api/promotions", token=tok, json_body=body)
            assert_status(resp, 400, f"bad promo case #{idx} ({body['name']})")

    def tc_035() -> None:
        tok = ctx.ensure_demo_tokens()["cashier"]
        only_combo = ctx.client.request("GET", "/api/promotions", token=tok, query={"promo_type": "combo"})
        assert_status(only_combo, 200, "filter promo_type=combo")
        assert_true(all(p["promo_type"] == "combo" for p in only_combo.json_body), "Lọc promo_type=combo sai")

        search_vn = ctx.client.request("GET", "/api/promotions", token=tok, query={"search": "chào bạn mới"})
        assert_status(search_vn, 200, "search Vietnamese promo")
        assert_true(
            any(p.get("code") == "CHAOBAN15" for p in search_vn.json_body),
            "Tìm tiếng Việt phải khớp 'Giảm 15% Chào Bạn Mới'",
        )

        search_code = ctx.client.request("GET", "/api/promotions", token=tok, query={"search": f"qa{tag.lower()}20"})
        assert_status(search_code, 200, "search voucher code lowercase")
        assert_true(
            any(p["id"] == state["voucher"]["id"] for p in search_code.json_body),
            "Tìm theo code chữ thường phải khớp",
        )

        assert_status(
            ctx.client.request("GET", "/api/promotions", token=tok, query={"active_only": "invalid"}),
            400,
            "active_only sai phải trả 400",
        )

    def tc_036() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        v_id = state["voucher"]["id"]
        upd = ctx.client.request(
            "PATCH",
            f"/api/promotions/{v_id}",
            token=tok,
            json_body={
                "is_active": False,
                "usage_limit": 5,
                "description": "Đã cập nhật bởi QA",
            },
        )
        assert_status(upd, 200, "PATCH promotion")
        assert_true(upd.json_body["is_active"] is False, "is_active phải false")
        assert_eq(upd.json_body["usage_limit"], 5, "usage_limit phải 5")

        # active_only=true hides it
        act = ctx.client.request("GET", "/api/promotions", token=tok, query={"active_only": "true"}).json_body
        assert_true(all(p["id"] != v_id for p in act), "active_only=true phải ẩn promo đã tắt")

        # Re-enable and clear optional fields
        upd2 = ctx.client.request(
            "PUT",
            f"/api/promotions/{v_id}",
            token=tok,
            json_body={
                "is_active": True,
                "clear_usage_limit": True,
                "clear_max_discount": True,
            },
        )
        assert_status(upd2, 200, "PUT clear optional fields")
        assert_true(upd2.json_body["is_active"] is True, "is_active phải true")
        assert_true(upd2.json_body["usage_limit"] is None, "clear_usage_limit phải set null")
        assert_true(upd2.json_body["max_discount_amount"] is None, "clear_max_discount phải set null")

        # Restore max_discount_amount=30_000 for tc_038
        upd3 = ctx.client.request(
            "PATCH",
            f"/api/promotions/{v_id}",
            token=tok,
            json_body={"max_discount_amount": 30_000},
        )
        assert_status(upd3, 200, "restore max_discount_amount")

        # Updating voucher code to collide with CHAOBAN15 -> 409
        collide = ctx.client.request(
            "PATCH",
            f"/api/promotions/{v_id}",
            token=tok,
            json_body={"code": "chaoban15"},
        )
        assert_status(collide, 409, "Đổi code trùng CHAOBAN15 phải trả 409")

    def tc_037() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        temp = create_qa_promotion(
            ctx,
            name=f"Temp Delete {tag}",
            promo_type="voucher",
            discount_type="fixed",
            discount_value=5_000,
            code=f"DEL{tag}",
        )
        d_resp = ctx.client.request("DELETE", f"/api/promotions/{temp['id']}", token=tok)
        assert_status(d_resp, 200, "DELETE unused promo")
        assert_true(d_resp.json_body["deleted"] is True, "Promo chưa gắn đơn phải deleted=true")
        assert_true(d_resp.json_body["deactivated"] is False, "deactivated phải false")
        assert_true(d_resp.json_body["promotion"] is None, "promotion phải null khi xóa cứng")
        assert_status(ctx.client.request("GET", f"/api/promotions/{temp['id']}", token=tok), 404, "GET sau xóa cứng phải 404")

    def tc_038() -> None:
        tok = ctx.ensure_demo_tokens()["cashier"]
        v = state["voucher"]
        code_lower = v["code"].lower()

        # Eligible and capped at max_discount_amount (20% of 200_000 = 40_000 -> capped 30_000)
        ok_resp = ctx.client.request(
            "POST",
            "/api/promotions/evaluate",
            token=tok,
            json_body={"items": [], "subtotal": 200_000, "code": f" {code_lower} ", "now_hhmm": "10:00"},
        )
        assert_status(ok_resp, 200, "evaluate eligible voucher")
        assert_true(ok_resp.json_body["code_error"] is None, "code_error phải null khi hợp lệ")
        matched = next((e for e in ok_resp.json_body["eligible"] if e["promotion"]["id"] == v["id"]), None)
        assert_true(matched is not None, "Voucher QA phải nằm trong eligible")
        assert_eq(matched["discount_amount"], 30_000, "20% của 200k phải bị trần max_discount_amount=30k")

        # Below min_order_amount (99_999 < 100_000)
        low_resp = ctx.client.request(
            "POST",
            "/api/promotions/evaluate",
            token=tok,
            json_body={"items": [], "subtotal": 99_999, "code": v["code"], "now_hhmm": "10:00"},
        )
        assert_status(low_resp, 200, "evaluate below min_order_amount")
        assert_true(bool(low_resp.json_body["code_error"]), "Dưới min_order_amount phải trả code_error")
        assert_true(
            all(e["promotion"]["id"] != v["id"] for e in low_resp.json_body["eligible"]),
            "Không được đưa voucher không đủ đơn tối thiểu vào eligible",
        )

        # Non-existent code
        ghost = ctx.client.request(
            "POST",
            "/api/promotions/evaluate",
            token=tok,
            json_body={"items": [], "subtotal": 200_000, "code": "KHONGTONTAI999", "now_hhmm": "10:00"},
        )
        assert_status(ghost, 200, "evaluate missing code")
        assert_true(bool(ghost.json_body["code_error"]), "Mã không tồn tại phải trả code_error")

        # Inactive voucher
        admin_tok = ctx.ensure_demo_tokens()["admin"]
        off = create_qa_promotion(
            ctx,
            name=f"Inactive V {tag}",
            promo_type="voucher",
            discount_type="fixed",
            discount_value=10_000,
            code=f"OFF{tag}",
            is_active=False,
        )
        off_eval = ctx.client.request(
            "POST",
            "/api/promotions/evaluate",
            token=tok,
            json_body={"items": [], "subtotal": 200_000, "code": off["code"], "now_hhmm": "10:00"},
        )
        assert_status(off_eval, 200, "evaluate inactive voucher")
        assert_true(bool(off_eval.json_body["code_error"]), "Voucher tạm ngưng phải trả code_error")
        assert_status(ctx.client.request("DELETE", f"/api/promotions/{off['id']}", token=admin_tok), 200, "cleanup inactive")

    def tc_039() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        now = datetime.now(timezone.utc)
        future_v = create_qa_promotion(
            ctx,
            name=f"Future V {tag}",
            promo_type="voucher",
            discount_type="fixed",
            discount_value=10_000,
            code=f"FUT{tag}",
            start_at=(now + timedelta(days=1)).isoformat(),
        )
        expired_v = create_qa_promotion(
            ctx,
            name=f"Expired V {tag}",
            promo_type="voucher",
            discount_type="fixed",
            discount_value=10_000,
            code=f"EXP{tag}",
            end_at=(now - timedelta(days=1)).isoformat(),
        )
        limited_v = create_qa_promotion(
            ctx,
            name=f"Limit1 Eval {tag}",
            promo_type="voucher",
            discount_type="fixed",
            discount_value=10_000,
            code=f"LIM{tag}",
            usage_limit=1,
        )
        for p in (future_v, expired_v):
            r = ctx.client.request(
                "POST",
                "/api/promotions/evaluate",
                token=tok,
                json_body={"items": [], "subtotal": 200_000, "code": p["code"], "now_hhmm": "10:00"},
            )
            assert_status(r, 200, f"evaluate {p['code']}")
            assert_true(bool(r.json_body["code_error"]), f"{p['code']} phải bị từ chối bằng code_error")

        # Consume limited_v once via paid order, then evaluate must reject it
        menu = get_pos_menu(ctx)
        settings = get_store_settings(ctx)
        prod = menu["products"][0]
        item, unit_p = build_order_item(menu, prod, qty=2)
        subtotal = unit_p * 2
        taxable = max(0, subtotal - 10_000)
        vat = (taxable * int(settings["vat_percent"]) + 50) // 100
        total = taxable + vat
        ord_resp = ctx.client.request(
            "POST",
            "/api/orders",
            token=tok,
            json_body={
                "channel": "take_away",
                "promotion_code": limited_v["code"],
                "items": [item],
                "payments": [{"method": "bank_transfer", "amount": total}],
            },
        )
        assert_status(ord_resp, 201, "consume limited_v once")
        r_lim = ctx.client.request(
            "POST",
            "/api/promotions/evaluate",
            token=tok,
            json_body={"items": [], "subtotal": 200_000, "code": limited_v["code"], "now_hhmm": "10:00"},
        )
        assert_status(r_lim, 200, "evaluate exhausted voucher")
        assert_true(bool(r_lim.json_body["code_error"]), "Voucher hết usage_limit phải trả code_error")

        for pid in (future_v["id"], expired_v["id"]):
            assert_status(ctx.client.request("DELETE", f"/api/promotions/{pid}", token=tok), 200, "cleanup temp voucher")

    def tc_040() -> None:
        tok = ctx.ensure_demo_tokens()["cashier"]
        hh_id = state["hh_day"]["id"]
        cases = [("13:59", False), ("14:00", True), ("16:59", True), ("17:00", False)]
        for hhmm, expect_in in cases:
            r = ctx.client.request(
                "POST",
                "/api/promotions/evaluate",
                token=tok,
                json_body={"items": [], "subtotal": 100_000, "now_hhmm": hhmm},
            )
            assert_status(r, 200, f"evaluate HH {hhmm}")
            assert_eq(r.json_body["evaluated_hhmm"], hhmm, "evaluated_hhmm phải khớp")
            found = next((e for e in r.json_body["eligible"] if e["promotion"]["id"] == hh_id), None)
            assert_eq(found is not None, expect_in, f"Happy Hour [14:00, 17:00) tại {hhmm} sai")
            if found:
                assert_eq(found["discount_amount"], 10_000, "10% của 100k phải 10k")

    def tc_041() -> None:
        tok = ctx.ensure_demo_tokens()["cashier"]
        hh_id = state["hh_night"]["id"]
        cases = [("21:59", False), ("22:00", True), ("00:30", True), ("01:59", True), ("02:00", False)]
        for hhmm, expect_in in cases:
            r = ctx.client.request(
                "POST",
                "/api/promotions/evaluate",
                token=tok,
                json_body={"items": [], "subtotal": 100_000, "now_hhmm": hhmm},
            )
            assert_status(r, 200, f"evaluate overnight HH {hhmm}")
            found = next((e for e in r.json_body["eligible"] if e["promotion"]["id"] == hh_id), None)
            assert_eq(found is not None, expect_in, f"Happy Hour qua đêm [22:00, 02:00) tại {hhmm} sai")

    def tc_042() -> None:
        tok = ctx.ensure_demo_tokens()["cashier"]
        p_a, p_b = ensure_products()
        combo_id = state["combo"]["id"]

        # Enough items (2x p_a + 1x p_b) + voucher -> check descending discount_amount sort
        ok = ctx.client.request(
            "POST",
            "/api/promotions/evaluate",
            token=tok,
            json_body={
                "items": [
                    {"product_id": p_a["id"], "quantity": 2},
                    {"product_id": p_b["id"], "quantity": 1},
                ],
                "subtotal": 140_000,
                "code": state["voucher"]["code"],
                "now_hhmm": "15:00",
            },
        )
        assert_status(ok, 200, "evaluate eligible combo")
        eligible = ok.json_body["eligible"]
        matched = next((e for e in eligible if e["promotion"]["id"] == combo_id), None)
        assert_true(matched is not None, "Đủ số lượng món phải áp được Combo")
        assert_eq(matched["discount_amount"], 25_000, "Combo fixed discount phải 25k")
        discounts = [e["discount_amount"] for e in eligible]
        assert_eq(discounts, sorted(discounts, reverse=True), "eligible phải sắp xếp giảm dần theo discount_amount")

        # Short quantity (1x p_a + 1x p_b)
        short_qty = ctx.client.request(
            "POST",
            "/api/promotions/evaluate",
            token=tok,
            json_body={
                "items": [
                    {"product_id": p_a["id"], "quantity": 1},
                    {"product_id": p_b["id"], "quantity": 1},
                ],
                "subtotal": 90_000,
                "now_hhmm": "10:00",
            },
        )
        assert_status(short_qty, 200, "evaluate short qty combo")
        assert_true(
            all(e["promotion"]["id"] != combo_id for e in short_qty.json_body["eligible"]),
            "Thiếu số lượng min_quantity=2 phải loại Combo",
        )

        # Missing one required product (only p_a)
        missing_prod = ctx.client.request(
            "POST",
            "/api/promotions/evaluate",
            token=tok,
            json_body={"items": [{"product_id": p_a["id"], "quantity": 2}], "subtotal": 100_000, "now_hhmm": "10:00"},
        )
        assert_status(missing_prod, 200, "evaluate missing product combo")
        assert_true(
            all(e["promotion"]["id"] != combo_id for e in missing_prod.json_body["eligible"]),
            "Thiếu món B phải loại Combo",
        )

        # Deactivate QA happy hours & combo so subsequent tests see clean defaults
        admin_tok = ctx.ensure_demo_tokens()["admin"]
        for pid in (state["hh_day"]["id"], state["hh_night"]["id"], state["combo"]["id"]):
            assert_status(
                ctx.client.request("PATCH", f"/api/promotions/{pid}", token=admin_tok, json_body={"is_active": False}),
                200,
                "deactivate QA promo after evaluate tests",
            )

    runner.run("TC-P4-030", group, "RBAC /api/promotions*: unauth 401, barista/cashier", tc_030)
    runner.run("TC-P4-031", group, "CRUD Voucher: chuẩn hóa UPPERCASE, trùng code 409 & 404", tc_031)
    runner.run("TC-P4-032", group, "CRUD Happy Hour: validate HH:MM, chặn start==end, bỏ code", tc_032)
    runner.run("TC-P4-033", group, "CRUD Combo: validate món/SL/tồn tại & enrich SKU", tc_033)
    runner.run("TC-P4-034", group, "Validation chung Promotions (type/value/percent/cap/limit/dates)", tc_034)
    runner.run("TC-P4-035", group, "Lọc promo_type/active_only, tìm Unicode & bool validation", tc_035)
    runner.run("TC-P4-036", group, "Cập nhật bật/tắt, xóa optional fields & trùng code 409", tc_036)
    runner.run("TC-P4-037", group, "DELETE khuyến mãi chưa gắn đơn → xóa cứng", tc_037)
    runner.run("TC-P4-038", group, "Evaluate Voucher: đúng mã, trần giảm, min_order & code_error", tc_038)
    runner.run("TC-P4-039", group, "Evaluate Voucher: start_at/end_at & hết usage_limit", tc_039)
    runner.run("TC-P4-040", group, "Evaluate Happy Hour biên nửa mở [14:00, 17:00)", tc_040)
    runner.run("TC-P4-041", group, "Evaluate Happy Hour qua đêm [22:00, 02:00)", tc_041)
    runner.run("TC-P4-042", group, "Evaluate Combo đủ/thiếu món, thiếu SL & sắp xếp giảm dần", tc_042)
