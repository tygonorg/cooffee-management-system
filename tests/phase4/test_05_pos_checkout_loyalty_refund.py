"""TC-P4-043..058: Atomic POS Checkout + Loyalty + Promotions + Concurrency + Refund Reversal."""

from __future__ import annotations

from concurrent.futures import ThreadPoolExecutor

from common import (
    TestContext,
    TestRunner,
    adjust_qa_points,
    assert_eq,
    assert_status,
    assert_true,
    compute_order_totals_with_crm,
    compute_promotion_discount,
    create_qa_category,
    create_qa_customer,
    create_qa_product,
    create_qa_promotion,
    get_store_settings,
    make_unique_phone,
    restore_store_settings,
    vn_now,
)


def _update_settings_override(ctx: TestContext, original: dict, **overrides: object) -> dict:
    tok = ctx.ensure_demo_tokens()["admin"]
    payload = {
        "store_name": original["store_name"],
        "address": original["address"],
        "phone": original["phone"],
        "bank_bin": original["bank_bin"],
        "bank_account_no": original["bank_account_no"],
        "bank_account_name": original["bank_account_name"],
        "vat_percent": original["vat_percent"],
        "receipt_paper_width": original["receipt_paper_width"],
        "receipt_footer": original["receipt_footer"],
        "timezone": original["timezone"],
        "loyalty_earn_vnd_per_point": original["loyalty_earn_vnd_per_point"],
        "loyalty_redeem_vnd_per_point": original["loyalty_redeem_vnd_per_point"],
        "loyalty_silver_threshold": original["loyalty_silver_threshold"],
        "loyalty_gold_threshold": original["loyalty_gold_threshold"],
        **overrides,
    }
    resp = ctx.client.request("PUT", "/api/settings", token=tok, json_body=payload)
    assert_status(resp, 200, f"override settings {overrides}")
    return resp.json_body


def run(runner: TestRunner, ctx: TestContext) -> None:
    group = "POS Checkout, Loyalty & Refund"
    tag = ctx.run_id[:5].upper()
    seed_base = (abs(hash(ctx.run_id)) % 7000000) + 1200000

    cat = None
    p100 = None
    p60 = None

    def ensure_qa_products() -> tuple[dict, dict]:
        nonlocal cat, p100, p60
        if cat is None:
            cat = create_qa_category(ctx, "poscrm")
        if p100 is None:
            p100 = create_qa_product(ctx, cat["id"], "P100", base_price=100_000)
        if p60 is None:
            p60 = create_qa_product(ctx, cat["id"], "P60", base_price=60_000)
        return p100, p60

    def tc_043() -> None:
        prod, _ = ensure_qa_products()
        settings = get_store_settings(ctx)
        _, vat, total = compute_order_totals_with_crm(100_000, vat_percent=int(settings["vat_percent"]))
        cashier_tok = ctx.ensure_demo_tokens()["cashier"]
        resp = ctx.client.request(
            "POST",
            "/api/orders",
            token=cashier_tok,
            json_body={
                "channel": "take_away",
                "items": [{"product_id": prod["id"], "quantity": 1}],
                "payments": [{"method": "cash", "amount": total, "cash_received": total}],
            },
        )
        assert_status(resp, 201, "Phase 0..3 backward-compat POS order")
        o = resp.json_body
        assert_eq(o["vat_amount"], vat, "vat_amount sai")
        assert_eq(o["total_amount"], total, "total_amount sai")
        assert_true(o["customer_id"] is None, "customer_id phải null")
        assert_true(o["promotion_id"] is None, "promotion_id phải null")
        assert_true(o["promotion_code_snapshot"] is None, "promotion_code_snapshot phải null")
        assert_eq(o["promotion_discount_amount"], 0, "promotion_discount_amount phải 0")
        assert_eq(o["points_redeemed"], 0, "points_redeemed phải 0")
        assert_eq(o["points_discount_amount"], 0, "points_discount_amount phải 0")
        assert_eq(o["points_earned"], 0, "points_earned phải 0")

    def tc_044() -> None:
        prod, _ = ensure_qa_products()
        orig = get_store_settings(ctx)
        try:
            _update_settings_override(
                ctx,
                orig,
                vat_percent=10,
                loyalty_earn_vnd_per_point=10_000,
                loyalty_redeem_vnd_per_point=1_000,
            )
            cust = create_qa_customer(ctx, make_unique_phone(seed_base + 1), f"POS Math QA {tag}")
            adjust_qa_points(ctx, cust["id"], 100, "Nạp điểm test checkout")
            voucher = create_qa_promotion(
                ctx,
                name=f"Combo Disc V {tag}",
                promo_type="voucher",
                discount_type="percent",
                discount_value=15,
                max_discount_amount=25_000,
                code=f"MTH{tag}",
            )
            subtotal = 200_000
            expected_promo = compute_promotion_discount(subtotal, "percent", 15, 25_000)  # 25_000
            expected_pts_disc = 10 * 1_000  # 10_000
            expected_manual, expected_vat, expected_total = compute_order_totals_with_crm(
                subtotal,
                discount_type="percent",
                discount_value=10,
                promotion_discount_amount=expected_promo,
                points_discount_amount=expected_pts_disc,
                vat_percent=10,
            )
            assert_eq(expected_manual, 20_000, "Sanity manual 20k")
            assert_eq(expected_promo, 25_000, "Sanity promo 25k")
            assert_eq(expected_vat, 14_500, "Sanity VAT 14.5k")
            assert_eq(expected_total, 159_500, "Sanity total 159.5k")
            expected_earned = expected_total // 10_000  # 15

            cashier_tok = ctx.ensure_demo_tokens()["cashier"]
            resp = ctx.client.request(
                "POST",
                "/api/orders",
                token=cashier_tok,
                json_body={
                    "channel": "take_away",
                    "customer_id": cust["id"],
                    "promotion_code": voucher["code"].lower(),
                    "discount_type": "percent",
                    "discount_value": 10,
                    "points_to_redeem": 10,
                    "items": [{"product_id": prod["id"], "quantity": 2}],
                    "payments": [{"method": "bank_transfer", "amount": expected_total}],
                },
            )
            assert_status(resp, 201, "checkout combined manual + voucher + points + VAT")
            o = resp.json_body
            assert_eq(o["subtotal"], subtotal, "subtotal sai")
            assert_eq(o["discount_amount"], expected_manual, "manual discount_amount tách bạch sai")
            assert_eq(o["promotion_discount_amount"], expected_promo, "promotion_discount_amount sai")
            assert_eq(o["promotion_code_snapshot"], voucher["code"], "promotion_code_snapshot sai")
            assert_eq(o["points_redeemed"], 10, "points_redeemed sai")
            assert_eq(o["points_discount_amount"], expected_pts_disc, "points_discount_amount sai")
            assert_eq(o["vat_amount"], expected_vat, "vat_amount sai")
            assert_eq(o["total_amount"], expected_total, "total_amount sai")
            assert_eq(o["points_earned"], expected_earned, "points_earned sai")

            c_after = ctx.client.request("GET", f"/api/customers/{cust['id']}", token=cashier_tok).json_body
            assert_eq(c_after["points_balance"], 100 - 10 + expected_earned, "points_balance sau checkout sai")
            assert_eq(c_after["lifetime_points"], 100 + expected_earned, "lifetime_points sau checkout sai")
            assert_eq(c_after["total_spent"], expected_total, "total_spent sau checkout sai")
            assert_eq(c_after["visit_count"], 1, "visit_count phải tăng lên 1")
            assert_true(bool(c_after["last_visit_at"]), "last_visit_at phải được ghi")

            p_after = ctx.client.request("GET", f"/api/promotions/{voucher['id']}", token=cashier_tok).json_body
            assert_eq(p_after["usage_count"], 1, "voucher usage_count phải tăng lên 1")
        finally:
            restore_store_settings(ctx, orig)

    def tc_045() -> None:
        prod, _ = ensure_qa_products()
        orig = get_store_settings(ctx)
        try:
            _update_settings_override(ctx, orig, vat_percent=10, loyalty_redeem_vnd_per_point=1_000)
            cust = create_qa_customer(ctx, make_unique_phone(seed_base + 2), f"Cap Total Disc {tag}")
            adjust_qa_points(ctx, cust["id"], 60, "Nạp điểm test cap")
            fixed_v = create_qa_promotion(
                ctx,
                name=f"Cap V {tag}",
                promo_type="voucher",
                discount_type="fixed",
                discount_value=40_000,
                code=f"CAP{tag}",
            )
            tok = ctx.ensure_demo_tokens()["cashier"]
            # subtotal=100k, manual=30k, promo=40k, points=50k -> sum=120k capped at 100k -> taxable=0, vat=0, total=0
            # Note: backend rejects payments[].amount <= 0, so zero-total orders are created open then paid with payments: []
            resp = ctx.client.request(
                "POST",
                "/api/orders",
                token=tok,
                json_body={
                    "channel": "take_away",
                    "customer_id": cust["id"],
                    "promotion_code": fixed_v["code"],
                    "discount_type": "fixed",
                    "discount_value": 30_000,
                    "points_to_redeem": 50,
                    "items": [{"product_id": prod["id"], "quantity": 1}],
                },
            )
            assert_status(resp, 201, "create zero-total open order capped at subtotal")
            o = resp.json_body
            assert_eq(o["discount_amount"], 30_000, "manual discount giữ nguyên")
            assert_eq(o["promotion_discount_amount"], 40_000, "promo discount giữ nguyên")
            assert_eq(o["points_discount_amount"], 50_000, "points discount giữ nguyên")
            assert_eq(o["vat_amount"], 0, "VAT phải 0 khi taxable=0")
            assert_eq(o["total_amount"], 0, "total_amount phải 0 khi giảm >= subtotal")
            assert_eq(o["points_earned"], 0, "total=0 thì không tích điểm")

            pay_zero = ctx.client.request(
                "POST",
                f"/api/orders/{o['id']}/pay",
                token=tok,
                json_body={"payments": []},
            )
            assert_status(pay_zero, 200, "pay zero-total order with empty payments")
            assert_eq(pay_zero.json_body["status"], "paid", "zero-total order phải chuyển paid")
            assert_eq(pay_zero.json_body["points_earned"], 0, "total=0 sau pay không tích điểm")
        finally:
            restore_store_settings(ctx, orig)

    def tc_046() -> None:
        p_a, p_b = ensure_qa_products()
        orig = get_store_settings(ctx)
        admin_tok = ctx.ensure_demo_tokens()["admin"]
        cashier_tok = ctx.ensure_demo_tokens()["cashier"]
        # Create Happy Hour covering current VN hour
        cur_hour = vn_now().hour
        hh_start = f"{(cur_hour - 1) % 24:02d}:00"
        hh_end = f"{(cur_hour + 1) % 24:02d}:00"
        hh = create_qa_promotion(
            ctx,
            name=f"HH Now QA {tag}",
            promo_type="happy_hour",
            discount_type="fixed",
            discount_value=15_000,
            happy_hour_start=hh_start,
            happy_hour_end=hh_end,
        )
        combo = create_qa_promotion(
            ctx,
            name=f"Combo Now QA {tag}",
            promo_type="combo",
            discount_type="fixed",
            discount_value=20_000,
            combo_items=[{"product_id": p_a["id"], "min_quantity": 1}, {"product_id": p_b["id"], "min_quantity": 1}],
        )
        try:
            _, _, tot_hh = compute_order_totals_with_crm(100_000, promotion_discount_amount=15_000, vat_percent=int(orig["vat_percent"]))
            r_hh = ctx.client.request(
                "POST",
                "/api/orders",
                token=cashier_tok,
                json_body={
                    "channel": "take_away",
                    "promotion_id": hh["id"],
                    "items": [{"product_id": p_a["id"], "quantity": 1}],
                    "payments": [{"method": "bank_transfer", "amount": tot_hh}],
                },
            )
            assert_status(r_hh, 201, "checkout with Happy Hour")
            assert_eq(r_hh.json_body["promotion_code_snapshot"], hh["name"], "Happy Hour snapshot phải lưu tên KM")
            assert_eq(r_hh.json_body["promotion_discount_amount"], 15_000, "Happy Hour discount sai")

            _, _, tot_cb = compute_order_totals_with_crm(160_000, promotion_discount_amount=20_000, vat_percent=int(orig["vat_percent"]))
            r_cb = ctx.client.request(
                "POST",
                "/api/orders",
                token=cashier_tok,
                json_body={
                    "channel": "take_away",
                    "promotion_id": combo["id"],
                    "items": [
                        {"product_id": p_a["id"], "quantity": 1},
                        {"product_id": p_b["id"], "quantity": 1},
                    ],
                    "payments": [{"method": "bank_transfer", "amount": tot_cb}],
                },
            )
            assert_status(r_cb, 201, "checkout with Combo")
            assert_eq(r_cb.json_body["promotion_code_snapshot"], combo["name"], "Combo snapshot phải lưu tên KM")
            assert_eq(r_cb.json_body["promotion_discount_amount"], 20_000, "Combo discount sai")
            assert_eq(ctx.client.request("GET", f"/api/promotions/{hh['id']}", token=admin_tok).json_body["usage_count"], 1, "HH usage_count=1")
            assert_eq(ctx.client.request("GET", f"/api/promotions/{combo['id']}", token=admin_tok).json_body["usage_count"], 1, "Combo usage_count=1")
        finally:
            for pid in (hh["id"], combo["id"]):
                ctx.client.request("PATCH", f"/api/promotions/{pid}", token=admin_tok, json_body={"is_active": False})

    def tc_047() -> None:
        prod, _ = ensure_qa_products()
        orig = get_store_settings(ctx)
        tok = ctx.ensure_demo_tokens()["cashier"]
        cust = create_qa_customer(ctx, make_unique_phone(seed_base + 3), f"Open Pay QA {tag}")
        adjust_qa_points(ctx, cust["id"], 20, "Nạp điểm open->pay")
        voucher = create_qa_promotion(
            ctx,
            name=f"OpenV {tag}",
            promo_type="voucher",
            discount_type="fixed",
            discount_value=10_000,
            code=f"OPN{tag}",
        )
        # Create open order (unpaid)
        open_resp = ctx.client.request(
            "POST",
            "/api/orders",
            token=tok,
            json_body={
                "channel": "take_away",
                "customer_id": cust["id"],
                "promotion_code": voucher["code"],
                "points_to_redeem": 5,
                "items": [{"product_id": prod["id"], "quantity": 1}],
            },
        )
        assert_status(open_resp, 201, "create open CRM order")
        oid = open_resp.json_body["id"]
        assert_eq(open_resp.json_body["status"], "open", "Phải ở trạng thái open")
        assert_eq(open_resp.json_body["points_earned"], 0, "Open order chưa tích điểm")
        assert_eq(ctx.client.request("GET", f"/api/customers/{cust['id']}", token=tok).json_body["points_balance"], 20, "Open order chưa trừ điểm")
        assert_eq(ctx.client.request("GET", f"/api/customers/{cust['id']}", token=tok).json_body["visit_count"], 0, "Open order chưa tăng visit_count")
        assert_eq(ctx.client.request("GET", f"/api/promotions/{voucher['id']}", token=tok).json_body["usage_count"], 0, "Open order chưa tăng usage_count")

        # Update open order: clear promotion, change points_to_redeem -> 8
        upd = ctx.client.request(
            "PUT",
            f"/api/orders/{oid}",
            token=tok,
            json_body={"clear_promotion": True, "points_to_redeem": 8},
        )
        assert_status(upd, 200, "PUT open order clear_promotion & update points")
        assert_true(upd.json_body["promotion_id"] is None, "clear_promotion phải bỏ promotion_id")
        assert_eq(upd.json_body["points_redeemed"], 8, "points_redeemed phải đổi sang 8")

        # Re-apply voucher and pay
        pts_disc = 8 * int(orig["loyalty_redeem_vnd_per_point"])
        _, _, pay_total = compute_order_totals_with_crm(
            100_000,
            promotion_discount_amount=10_000,
            points_discount_amount=pts_disc,
            vat_percent=int(orig["vat_percent"]),
        )
        pay_resp = ctx.client.request(
            "POST",
            f"/api/orders/{oid}/pay",
            token=tok,
            json_body={
                "promotion_code": voucher["code"],
                "payments": [{"method": "cash", "amount": pay_total, "cash_received": pay_total}],
            },
        )
        assert_status(pay_resp, 200, "POST /pay CRM order")
        po = pay_resp.json_body
        expected_earned = (
            pay_total // int(orig["loyalty_earn_vnd_per_point"])
            if int(orig["loyalty_earn_vnd_per_point"]) > 0
            else 0
        )
        assert_eq(po["status"], "paid", "Sau pay phải paid")
        assert_eq(po["points_earned"], expected_earned, "points_earned sau pay sai")
        c_after = ctx.client.request("GET", f"/api/customers/{cust['id']}", token=tok).json_body
        assert_eq(c_after["points_balance"], 20 - 8 + expected_earned, "points_balance sau pay sai")
        assert_eq(c_after["visit_count"], 1, "visit_count sau pay phải 1")
        assert_eq(ctx.client.request("GET", f"/api/promotions/{voucher['id']}", token=tok).json_body["usage_count"], 1, "usage_count sau pay phải 1")

    def tc_048() -> None:
        prod, _ = ensure_qa_products()
        tok = ctx.ensure_demo_tokens()["cashier"]
        cust = create_qa_customer(ctx, make_unique_phone(seed_base + 4), f"Bad Pts {tag}")
        adjust_qa_points(ctx, cust["id"], 10, "Nạp 10 điểm")

        bad_orders = [
            {"channel": "take_away", "points_to_redeem": 5, "items": [{"product_id": prod["id"], "quantity": 1}]},
            {"channel": "take_away", "customer_id": cust["id"], "points_to_redeem": -1, "items": [{"product_id": prod["id"], "quantity": 1}]},
            {"channel": "take_away", "customer_id": cust["id"], "points_to_redeem": 11, "items": [{"product_id": prod["id"], "quantity": 1}]},
            {"channel": "take_away", "customer_id": "00000000-0000-0000-0000-000000000000", "items": [{"product_id": prod["id"], "quantity": 1}]},
        ]
        for idx, body in enumerate(bad_orders):
            assert_status(ctx.client.request("POST", "/api/orders", token=tok, json_body=body), 400, f"bad loyalty order #{idx}")

    def tc_049() -> None:
        p_a, p_b = ensure_qa_products()
        tok = ctx.ensure_demo_tokens()["cashier"]
        voucher = create_qa_promotion(
            ctx,
            name=f"Min150 V {tag}",
            promo_type="voucher",
            discount_type="fixed",
            discount_value=15_000,
            min_order_amount=150_000,
            code=f"MIN{tag}",
        )
        combo = create_qa_promotion(
            ctx,
            name=f"NeedAB {tag}",
            promo_type="combo",
            discount_type="fixed",
            discount_value=10_000,
            combo_items=[{"product_id": p_a["id"], "min_quantity": 1}, {"product_id": p_b["id"], "min_quantity": 1}],
        )
        bad_orders = [
            # promotion_id and promotion_code mismatch
            {"channel": "take_away", "promotion_id": voucher["id"], "promotion_code": "CHAOBAN15", "items": [{"product_id": p_a["id"], "quantity": 2}]},
            # below min_order_amount
            {"channel": "take_away", "promotion_code": voucher["code"], "items": [{"product_id": p_a["id"], "quantity": 1}]},
            # unknown code
            {"channel": "take_away", "promotion_code": "NOPE9999", "items": [{"product_id": p_a["id"], "quantity": 1}]},
            # combo missing product B
            {"channel": "take_away", "promotion_id": combo["id"], "items": [{"product_id": p_a["id"], "quantity": 1}]},
        ]
        for idx, body in enumerate(bad_orders):
            assert_status(ctx.client.request("POST", "/api/orders", token=tok, json_body=body), 400, f"bad promo order #{idx}")

    def tc_050() -> None:
        prod, _ = ensure_qa_products()
        orig = get_store_settings(ctx)
        tok = ctx.ensure_demo_tokens()["cashier"]
        v = create_qa_promotion(
            ctx,
            name=f"SeqLim1 {tag}",
            promo_type="voucher",
            discount_type="fixed",
            discount_value=10_000,
            code=f"SEQ{tag}",
            usage_limit=1,
        )
        # Create an open order holding voucher BEFORE it is consumed
        open_r = ctx.client.request(
            "POST",
            "/api/orders",
            token=tok,
            json_body={"channel": "take_away", "promotion_code": v["code"], "items": [{"product_id": prod["id"], "quantity": 1}]},
        )
        assert_status(open_r, 201, "create open order referencing usage_limit=1 voucher")
        open_id = open_r.json_body["id"]

        _, _, tot = compute_order_totals_with_crm(100_000, promotion_discount_amount=10_000, vat_percent=int(orig["vat_percent"]))
        first_paid = ctx.client.request(
            "POST",
            "/api/orders",
            token=tok,
            json_body={
                "channel": "take_away",
                "promotion_code": v["code"],
                "items": [{"product_id": prod["id"], "quantity": 1}],
                "payments": [{"method": "bank_transfer", "amount": tot}],
            },
        )
        assert_status(first_paid, 201, "first order consumes sole voucher slot")

        second_paid = ctx.client.request(
            "POST",
            "/api/orders",
            token=tok,
            json_body={
                "channel": "take_away",
                "promotion_code": v["code"],
                "items": [{"product_id": prod["id"], "quantity": 1}],
                "payments": [{"method": "bank_transfer", "amount": tot}],
            },
        )
        assert_status(second_paid, 400, "second order must be rejected (usage_limit exhausted)")

        # Earlier open order trying to pay now MUST also fail 400!
        pay_open = ctx.client.request(
            "POST",
            f"/api/orders/{open_id}/pay",
            token=tok,
            json_body={"payments": [{"method": "bank_transfer", "amount": tot}]},
        )
        assert_status(pay_open, 400, "open order paying after voucher exhausted must fail 400")
        assert_eq(ctx.client.request("GET", f"/api/promotions/{v['id']}", token=tok).json_body["usage_count"], 1, "usage_count phải dừng ở 1")

    def tc_051() -> None:
        prod, _ = ensure_qa_products()
        orig = get_store_settings(ctx)
        tok = ctx.ensure_demo_tokens()["cashier"]
        v = create_qa_promotion(
            ctx,
            name=f"RaceLim1 {tag}",
            promo_type="voucher",
            discount_type="fixed",
            discount_value=20_000,
            code=f"RCE{tag}",
            usage_limit=1,
        )
        _, _, tot = compute_order_totals_with_crm(100_000, promotion_discount_amount=20_000, vat_percent=int(orig["vat_percent"]))

        def submit(_: int) -> int:
            resp = ctx.client.request(
                "POST",
                "/api/orders",
                token=tok,
                json_body={
                    "channel": "take_away",
                    "promotion_code": v["code"],
                    "items": [{"product_id": prod["id"], "quantity": 1}],
                    "payments": [{"method": "bank_transfer", "amount": tot}],
                },
            )
            return resp.status

        with ThreadPoolExecutor(max_workers=4) as ex:
            statuses = sorted(ex.map(submit, range(4)))
        assert_eq(statuses, [201, 400, 400, 400], f"Race 4 đơn tranh 1 lượt voucher phải đúng 1 thành công: {statuses}")
        p_after = ctx.client.request("GET", f"/api/promotions/{v['id']}", token=tok).json_body
        assert_eq(p_after["usage_count"], 1, "Sau race condition usage_count phải đúng 1")

    def tc_052() -> None:
        prod, _ = ensure_qa_products()
        orig = get_store_settings(ctx)
        tok = ctx.ensure_demo_tokens()["cashier"]
        cust = create_qa_customer(ctx, make_unique_phone(seed_base + 5), f"Race Pts {tag}")
        adjust_qa_points(ctx, cust["id"], 20, "Nạp 20 điểm test race")
        pts_disc = 20 * int(orig["loyalty_redeem_vnd_per_point"])
        _, _, tot = compute_order_totals_with_crm(100_000, points_discount_amount=pts_disc, vat_percent=int(orig["vat_percent"]))

        def submit(_: int) -> int:
            resp = ctx.client.request(
                "POST",
                "/api/orders",
                token=tok,
                json_body={
                    "channel": "take_away",
                    "customer_id": cust["id"],
                    "points_to_redeem": 20,
                    "items": [{"product_id": prod["id"], "quantity": 1}],
                    "payments": [{"method": "bank_transfer", "amount": tot}],
                },
            )
            return resp.status

        with ThreadPoolExecutor(max_workers=3) as ex:
            statuses = sorted(ex.map(submit, range(3)))
        assert_eq(statuses, [201, 400, 400], f"Race 3 đơn cùng đổi toàn bộ điểm phải đúng 1 thành công: {statuses}")
        c_after = ctx.client.request("GET", f"/api/customers/{cust['id']}", token=tok).json_body
        assert_true(c_after["points_balance"] >= 0, "points_balance không bao giờ được âm sau race")

    def tc_053() -> None:
        prod, _ = ensure_qa_products()
        orig = get_store_settings(ctx)
        tok = ctx.ensure_demo_tokens()["cashier"]
        try:
            _update_settings_override(
                ctx,
                orig,
                vat_percent=0,
                loyalty_earn_vnd_per_point=10_000,
                loyalty_redeem_vnd_per_point=1_000,
                loyalty_silver_threshold=200_000,
                loyalty_gold_threshold=400_000,
            )
            cust = create_qa_customer(ctx, make_unique_phone(seed_base + 6), f"Tier Upgrade {tag}")
            assert_eq(cust["tier"], "member", "Bắt đầu member")

            # Order 1: 100k -> member
            r1 = ctx.client.request(
                "POST",
                "/api/orders",
                token=tok,
                json_body={
                    "channel": "take_away",
                    "customer_id": cust["id"],
                    "items": [{"product_id": prod["id"], "quantity": 1}],
                    "payments": [{"method": "bank_transfer", "amount": 100_000}],
                },
            )
            assert_status(r1, 201, "order 100k")
            c1 = ctx.client.request("GET", f"/api/customers/{cust['id']}", token=tok).json_body
            assert_eq(c1["tier"], "member", "100k < 200k vẫn là member")
            assert_eq(c1["points_balance"], 10, "100k / 10k = 10 điểm")

            # Order 2: 100k -> total 200k -> silver
            r2 = ctx.client.request(
                "POST",
                "/api/orders",
                token=tok,
                json_body={
                    "channel": "take_away",
                    "customer_id": cust["id"],
                    "items": [{"product_id": prod["id"], "quantity": 1}],
                    "payments": [{"method": "bank_transfer", "amount": 100_000}],
                },
            )
            assert_status(r2, 201, "order 200k total")
            c2 = ctx.client.request("GET", f"/api/customers/{cust['id']}", token=tok).json_body
            assert_eq(c2["tier"], "silver", "Đạt đúng ngưỡng 200k phải lên silver")
            assert_eq(c2["visit_count"], 2, "visit_count phải 2")

            # Order 3: 200k -> total 400k -> gold
            r3 = ctx.client.request(
                "POST",
                "/api/orders",
                token=tok,
                json_body={
                    "channel": "take_away",
                    "customer_id": cust["id"],
                    "items": [{"product_id": prod["id"], "quantity": 2}],
                    "payments": [{"method": "bank_transfer", "amount": 200_000}],
                },
            )
            assert_status(r3, 201, "order 400k total")
            c3 = ctx.client.request("GET", f"/api/customers/{cust['id']}", token=tok).json_body
            assert_eq(c3["tier"], "gold", "Đạt đúng ngưỡng 400k phải lên gold")
            assert_eq(c3["total_spent"], 400_000, "total_spent phải 400k")
            assert_eq(c3["points_balance"], 40, "points_balance phải 40")
            assert_eq(c3["lifetime_points"], 40, "lifetime_points phải 40")
            assert_eq(c3["visit_count"], 3, "visit_count phải 3")
        finally:
            restore_store_settings(ctx, orig)

    def tc_054() -> None:
        p_a, p_b = ensure_qa_products()
        orig = get_store_settings(ctx)
        tok = ctx.ensure_demo_tokens()["cashier"]
        cust = create_qa_customer(ctx, make_unique_phone(seed_base + 7), f"Favorite Prod {tag}")

        # Paid order: 1x p_a + 3x p_b
        _, _, tot = compute_order_totals_with_crm(280_000, vat_percent=int(orig["vat_percent"]))
        r_paid = ctx.client.request(
            "POST",
            "/api/orders",
            token=tok,
            json_body={
                "channel": "take_away",
                "customer_id": cust["id"],
                "items": [
                    {"product_id": p_a["id"], "quantity": 1},
                    {"product_id": p_b["id"], "quantity": 3},
                ],
                "payments": [{"method": "bank_transfer", "amount": tot}],
            },
        )
        assert_status(r_paid, 201, "paid favorite order")

        # Open & cancelled orders with 5x p_a must NOT pollute favorite_products
        r_open = ctx.client.request(
            "POST",
            "/api/orders",
            token=tok,
            json_body={"channel": "take_away", "customer_id": cust["id"], "items": [{"product_id": p_a["id"], "quantity": 5}]},
        )
        assert_status(r_open, 201, "open order")
        r_cancel = ctx.client.request(
            "POST",
            "/api/orders",
            token=tok,
            json_body={"channel": "take_away", "customer_id": cust["id"], "items": [{"product_id": p_a["id"], "quantity": 5}]},
        )
        assert_status(r_cancel, 201, "cancel candidate")
        assert_status(
            ctx.client.request("POST", f"/api/orders/{r_cancel.json_body['id']}/cancel", token=tok, json_body={"reason": "Test"}),
            200,
            "cancel order",
        )

        detail = ctx.client.request("GET", f"/api/customers/{cust['id']}", token=tok).json_body
        assert_eq(len(detail["recent_orders"]), 3, "recent_orders phải gồm cả 3 đơn")
        favs = detail["favorite_products"]
        assert_eq(len(favs), 2, "favorite_products chỉ có 2 món từ đơn paid")
        assert_eq(favs[0]["product_id"], p_b["id"], "Món B (3 ly) phải đứng đầu favorite_products")
        assert_eq(favs[0]["total_quantity"], 3, "Số lượng món B phải 3")
        assert_eq(favs[1]["product_id"], p_a["id"], "Món A (1 ly) phải đứng thứ 2")
        assert_eq(favs[1]["total_quantity"], 1, "Số lượng món A phải 1 (loại trừ open/cancelled)")

    def tc_055() -> None:
        prod, _ = ensure_qa_products()
        orig = get_store_settings(ctx)
        admin_tok = ctx.ensure_demo_tokens()["admin"]
        v = create_qa_promotion(
            ctx,
            name=f"SoftDel {tag}",
            promo_type="voucher",
            discount_type="fixed",
            discount_value=10_000,
            code=f"SFT{tag}",
        )
        _, _, tot = compute_order_totals_with_crm(100_000, promotion_discount_amount=10_000, vat_percent=int(orig["vat_percent"]))
        ord_resp = ctx.client.request(
            "POST",
            "/api/orders",
            token=admin_tok,
            json_body={
                "channel": "take_away",
                "promotion_code": v["code"],
                "items": [{"product_id": prod["id"], "quantity": 1}],
                "payments": [{"method": "bank_transfer", "amount": tot}],
            },
        )
        assert_status(ord_resp, 201, "create order referencing SoftDel voucher")
        oid = ord_resp.json_body["id"]

        del_resp = ctx.client.request("DELETE", f"/api/promotions/{v['id']}", token=admin_tok)
        assert_status(del_resp, 200, "DELETE used promotion -> soft deactivate")
        assert_true(del_resp.json_body["deleted"] is False, "deleted phải false")
        assert_true(del_resp.json_body["deactivated"] is True, "deactivated phải true")
        assert_true(del_resp.json_body["promotion"]["is_active"] is False, "is_active phải false")

        ord_after = ctx.client.request("GET", f"/api/orders/{oid}", token=admin_tok).json_body
        assert_eq(ord_after["promotion_code_snapshot"], v["code"], "Đơn cũ phải giữ nguyên promotion_code_snapshot")

    def tc_056() -> None:
        prod, _ = ensure_qa_products()
        orig = get_store_settings(ctx)
        admin_tok = ctx.ensure_demo_tokens()["admin"]
        try:
            _update_settings_override(
                ctx,
                orig,
                vat_percent=0,
                loyalty_earn_vnd_per_point=10_000,
                loyalty_redeem_vnd_per_point=1_000,
                loyalty_silver_threshold=200_000,
                loyalty_gold_threshold=400_000,
            )
            cust = create_qa_customer(ctx, make_unique_phone(seed_base + 8), f"Refund Downgrade {tag}")
            adjust_qa_points(ctx, cust["id"], 30, "Điểm ban đầu refund test")

            # Order 1: 4x100k = 400k -> redeem 10 (-10k) -> total 390k -> earn 39 -> silver
            r1 = ctx.client.request(
                "POST",
                "/api/orders",
                token=admin_tok,
                json_body={
                    "channel": "take_away",
                    "customer_id": cust["id"],
                    "points_to_redeem": 10,
                    "items": [{"product_id": prod["id"], "quantity": 4}],
                    "payments": [{"method": "bank_transfer", "amount": 390_000}],
                },
            )
            assert_status(r1, 201, "refund test order 1")
            # Order 2: 1x100k -> total 490k -> gold!
            r2 = ctx.client.request(
                "POST",
                "/api/orders",
                token=admin_tok,
                json_body={
                    "channel": "take_away",
                    "customer_id": cust["id"],
                    "items": [{"product_id": prod["id"], "quantity": 1}],
                    "payments": [{"method": "bank_transfer", "amount": 100_000}],
                },
            )
            assert_status(r2, 201, "refund test order 2 -> gold")
            c_gold = ctx.client.request("GET", f"/api/customers/{cust['id']}", token=admin_tok).json_body
            assert_eq(c_gold["tier"], "gold", "Trước hoàn tiền phải gold")
            # Balance = 30 - 10 + 39 + 10 = 69
            assert_eq(c_gold["points_balance"], 69, "Balance trước hoàn tiền phải 69")

            # Refund order 1 (redeemed 10, earned 39, total 390k): restore +10, clawback -39 => 40; total_spent=100k => member
            ref = ctx.client.request(
                "POST",
                f"/api/orders/{r1.json_body['id']}/refund",
                token=admin_tok,
                json_body={"reason": "Khách đổi ý QA"},
            )
            assert_status(ref, 200, "refund order 1")
            c_after = ctx.client.request("GET", f"/api/customers/{cust['id']}", token=admin_tok).json_body
            assert_eq(c_after["points_balance"], 40, "Sau hoàn tiền balance phải 69 + 10 - 39 = 40")
            assert_eq(c_after["total_spent"], 100_000, "total_spent phải giảm còn 100k")
            assert_eq(c_after["tier"], "member", "Sau hoàn tiền phải tự hạ hạng gold -> member")

            tx_types = {t["tx_type"] for t in c_after["loyalty_transactions"]}
            assert_true("refund_restore" in tx_types, "Phải có tx refund_restore")
            assert_true("refund_clawback" in tx_types, "Phải có tx refund_clawback")
        finally:
            restore_store_settings(ctx, orig)

    def tc_057() -> None:
        prod, _ = ensure_qa_products()
        orig = get_store_settings(ctx)
        admin_tok = ctx.ensure_demo_tokens()["admin"]
        try:
            _update_settings_override(ctx, orig, vat_percent=0, loyalty_earn_vnd_per_point=10_000, loyalty_redeem_vnd_per_point=1_000)
            cust = create_qa_customer(ctx, make_unique_phone(seed_base + 9), f"Clawback Floor {tag}")
            # Earn 10 points from 100k order
            r_ord = ctx.client.request(
                "POST",
                "/api/orders",
                token=admin_tok,
                json_body={
                    "channel": "take_away",
                    "customer_id": cust["id"],
                    "items": [{"product_id": prod["id"], "quantity": 1}],
                    "payments": [{"method": "bank_transfer", "amount": 100_000}],
                },
            )
            assert_status(r_ord, 201, "earn 10 pts order")
            # Customer spends/adjusts 8 points so only 2 remain
            adjust_qa_points(ctx, cust["id"], -8, "Trừ trước khi refund")

            # Refund order: points_earned=10, remaining balance=2 => clawback MUST cap at 2 -> balance=0!
            ref = ctx.client.request(
                "POST",
                f"/api/orders/{r_ord.json_body['id']}/refund",
                token=admin_tok,
                json_body={"reason": "Test clawback floor"},
            )
            assert_status(ref, 200, "refund with partial remaining balance")
            detail = ctx.client.request("GET", f"/api/customers/{cust['id']}", token=admin_tok).json_body
            assert_eq(detail["points_balance"], 0, "Clawback không được làm âm points_balance")
            assert_eq(detail["total_spent"], 0, "total_spent clamp >= 0")
            claw_tx = next((t for t in detail["loyalty_transactions"] if t["tx_type"] == "refund_clawback"), None)
            assert_true(claw_tx is not None, "Phải có refund_clawback")
            assert_eq(claw_tx["points_delta"], -2, "points_delta thu hồi phải cap ở -2")
            assert_eq(claw_tx["balance_after"], 0, "balance_after phải 0")
        finally:
            restore_store_settings(ctx, orig)

    def tc_058() -> None:
        prod, _ = ensure_qa_products()
        orig = get_store_settings(ctx)
        tok = ctx.ensure_demo_tokens()["cashier"]
        try:
            _update_settings_override(
                ctx,
                orig,
                vat_percent=0,
                loyalty_earn_vnd_per_point=0,
                loyalty_redeem_vnd_per_point=0,
            )
            cust = create_qa_customer(ctx, make_unique_phone(seed_base + 10), f"Zero Rates {tag}")
            adjust_qa_points(ctx, cust["id"], 10, "Có điểm nhưng redeem_rate=0")
            deny_redeem = ctx.client.request(
                "POST",
                "/api/orders",
                token=tok,
                json_body={
                    "channel": "take_away",
                    "customer_id": cust["id"],
                    "points_to_redeem": 1,
                    "items": [{"product_id": prod["id"], "quantity": 1}],
                },
            )
            assert_status(deny_redeem, 400, "redeem_rate=0 phải chặn đổi điểm (400)")

            ok_no_earn = ctx.client.request(
                "POST",
                "/api/orders",
                token=tok,
                json_body={
                    "channel": "take_away",
                    "customer_id": cust["id"],
                    "items": [{"product_id": prod["id"], "quantity": 1}],
                    "payments": [{"method": "bank_transfer", "amount": 100_000}],
                },
            )
            assert_status(ok_no_earn, 201, "earn_rate=0 vẫn thanh toán bình thường")
            assert_eq(ok_no_earn.json_body["points_earned"], 0, "earn_rate=0 phải trả points_earned=0")
        finally:
            restore_store_settings(ctx, orig)

    runner.run("TC-P4-043", group, "Tương thích ngược POS kiểu Phase 0–3 (7 cột mặc định 0/null)", tc_043)
    runner.run("TC-P4-044", group, "Checkout kết hợp giảm tay + Voucher + Đổi điểm + VAT tách bạch", tc_044)
    runner.run("TC-P4-045", group, "Chặn trần total_discount = min(subtotal, ...) & total_amount=0", tc_045)
    runner.run("TC-P4-046", group, "Checkout Happy Hour & Combo (snapshot tên KM & usage_count)", tc_046)
    runner.run("TC-P4-047", group, "Đơn open chưa trừ/tích điểm; PUT sửa & /pay chốt nguyên tử", tc_047)
    runner.run("TC-P4-048", group, "Chặn đổi điểm không gắn khách / âm / vượt số dư / khách lạ", tc_048)
    runner.run("TC-P4-049", group, "Chặn mismatch promo id/code, dưới min_order, combo thiếu món", tc_049)
    runner.run("TC-P4-050", group, "Chặn vượt usage_limit tuần tự (kể cả đơn open chờ thanh toán)", tc_050)
    runner.run("TC-P4-051", group, "Concurrency: 4 đơn tranh 1 lượt cuối voucher ([201,400,400,400])", tc_051)
    runner.run("TC-P4-052", group, "Concurrency: 3 đơn cùng đổi toàn bộ điểm ([201,400,400])", tc_052)
    runner.run("TC-P4-053", group, "Tự động nâng hạng member → silver → gold & tính điểm/lượt ghé", tc_053)
    runner.run("TC-P4-054", group, "favorite_products chỉ tính đơn paid & sắp xếp số lượng giảm dần", tc_054)
    runner.run("TC-P4-055", group, "DELETE khuyến mãi đã gắn đơn → soft-deactivate, giữ snapshot", tc_055)
    runner.run("TC-P4-056", group, "refund_order hoàn điểm, thu hồi điểm & tự hạ hạng gold→member", tc_056)
    runner.run("TC-P4-057", group, "refund_order clawback cap không làm âm points_balance & spent>=0", tc_057)
    runner.run("TC-P4-058", group, "Chính sách loyalty redeem_rate=0 (chặn 400) & earn_rate=0", tc_058)
