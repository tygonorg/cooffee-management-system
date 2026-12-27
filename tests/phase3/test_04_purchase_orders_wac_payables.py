"""TC-P3-027..042: Purchase Orders, WAC Engine (old_stock > 0 & <= 0) & Supplier Payables."""

from __future__ import annotations

from concurrent.futures import ThreadPoolExecutor

from common import (
    TestContext,
    TestRunner,
    assert_eq,
    assert_float_close,
    assert_status,
    assert_true,
    compute_expected_wac,
    create_qa_ingredient,
    create_qa_supplier,
    get_ingredient_by_id,
    get_ingredient_transactions,
    parse_po_seq,
    vn_date_offset_str,
    vn_po_prefix,
)


def run(runner: TestRunner, ctx: TestContext) -> None:
    group = "PO, WAC & Payables"
    state: dict = {}

    def tc_027() -> None:
        toks = ctx.ensure_demo_tokens()
        endpoints = [
            ("GET", "/api/purchase-orders", None),
            ("POST", "/api/purchase-orders", {"supplier_id": "x", "items": []}),
            ("GET", "/api/purchase-orders/unknown-id", None),
            ("POST", "/api/purchase-orders/unknown-id/receive", {}),
            ("POST", "/api/purchase-orders/unknown-id/cancel", {}),
            (
                "POST",
                "/api/purchase-orders/unknown-id/payments",
                {"amount": 1000, "payment_method": "cash", "fund_source": "main_cash"},
            ),
        ]
        for method, path, body in endpoints:
            unauth = ctx.client.request(method, path, json_body=body)
            assert_status(unauth, 401, f"unauth {method} {path}")
            for role in ("cashier", "barista"):
                r = ctx.client.request(method, path, token=toks[role], json_body=body)
                assert_status(r, 403, f"{role} {method} {path}")

    def tc_028() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        sup = create_qa_supplier(ctx, "po-main", name="NCC Công nợ QA", payment_term_days=10)
        ing = create_qa_ingredient(
            ctx,
            "po-wac",
            name="Cà phê WAC Kiểm thử",
            base_unit="g",
            purchase_unit="kg",
            conversion_factor=1000.0,
            current_stock=0.0,
            min_stock=200.0,
            weighted_avg_cost=0.0,
            last_purchase_price=0,
        )
        state["sup"] = sup
        state["ing"] = ing

        r1 = ctx.client.request(
            "POST",
            "/api/purchase-orders",
            token=tok,
            json_body={
                "supplier_id": sup["id"],
                "discount_amount": 10_000,
                "vat_amount": 5_000,
                "notes": "Phiếu nhập kiểm thử số 1",
                "items": [
                    {
                        "ingredient_id": ing["id"],
                        "quantity_in_purchase_unit": 2.0,
                        "unit_price": 200_000,
                        "batch_number": f"LOT-{ctx.run_id[:4]}-1",
                        "expiry_date": vn_date_offset_str(30),
                    }
                ],
            },
        )
        assert_status(r1, 201, "create PO 1")
        po1 = r1.json_body
        state["po1"] = po1
        prefix = vn_po_prefix()
        assert_true(po1["po_number"].startswith(prefix), f"PO phải bắt đầu bằng {prefix}: {po1['po_number']}")
        seq1 = parse_po_seq(po1["po_number"])
        assert_eq(po1["status"], "draft", "PO mới phải là draft")
        assert_eq(po1["payment_status"], "unpaid", "PO mới phải là unpaid")
        assert_eq(po1["subtotal"], 400_000, "subtotal PO1")
        assert_eq(po1["discount_amount"], 10_000, "discount PO1")
        assert_eq(po1["vat_amount"], 5_000, "vat PO1")
        assert_eq(po1["total_amount"], 395_000, "total_amount PO1")
        assert_eq(po1["remaining_amount"], 395_000, "remaining_amount PO1")
        assert_float_close(po1["items"][0]["base_quantity"], 2000.0, 1e-6, "base_quantity PO1")

        # Second PO must get sequential number seq1 + 1
        r2 = ctx.client.request(
            "POST",
            "/api/purchase-orders",
            token=tok,
            json_body={
                "supplier_id": sup["id"],
                "notes": "Phiếu nháp để hủy",
                "items": [
                    {
                        "ingredient_id": ing["id"],
                        "quantity_in_purchase_unit": 1.0,
                        "unit_price": 180_000,
                    }
                ],
            },
        )
        assert_status(r2, 201, "create PO 2")
        po2 = r2.json_body
        state["po_draft_cancel"] = po2
        assert_true(po2["po_number"].startswith(prefix), f"PO2 phải bắt đầu bằng {prefix}")
        assert_eq(parse_po_seq(po2["po_number"]), seq1 + 1, "Mã PO phải tăng tuần tự +1")

    def tc_029() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        sup_id = state["sup"]["id"]
        ing_id = state["ing"]["id"]
        bad_payloads = [
            {"supplier_id": sup_id, "items": []},
            {
                "supplier_id": sup_id,
                "discount_amount": -1,
                "items": [{"ingredient_id": ing_id, "quantity_in_purchase_unit": 1, "unit_price": 1000}],
            },
            {
                "supplier_id": sup_id,
                "vat_amount": -1,
                "items": [{"ingredient_id": ing_id, "quantity_in_purchase_unit": 1, "unit_price": 1000}],
            },
            {
                "supplier_id": sup_id,
                "discount_amount": 5000,
                "items": [{"ingredient_id": ing_id, "quantity_in_purchase_unit": 1, "unit_price": 1000}],
            },
            {
                "supplier_id": sup_id,
                "items": [{"ingredient_id": ing_id, "quantity_in_purchase_unit": 0, "unit_price": 1000}],
            },
            {
                "supplier_id": sup_id,
                "items": [{"ingredient_id": ing_id, "quantity_in_purchase_unit": 1, "unit_price": -500}],
            },
            {
                "supplier_id": "missing-sup",
                "items": [{"ingredient_id": ing_id, "quantity_in_purchase_unit": 1, "unit_price": 1000}],
            },
            {
                "supplier_id": sup_id,
                "items": [{"ingredient_id": "missing-ing", "quantity_in_purchase_unit": 1, "unit_price": 1000}],
            },
            {
                "supplier_id": sup_id,
                "due_date": "31-12-2026",
                "items": [{"ingredient_id": ing_id, "quantity_in_purchase_unit": 1, "unit_price": 1000}],
            },
            {
                "supplier_id": sup_id,
                "items": [
                    {
                        "ingredient_id": ing_id,
                        "quantity_in_purchase_unit": 1,
                        "unit_price": 1000,
                        "expiry_date": "not-a-date",
                    }
                ],
            },
        ]
        for body in bad_payloads:
            r = ctx.client.request("POST", "/api/purchase-orders", token=tok, json_body=body)
            assert_status(r, 400, f"POST /api/purchase-orders invalid {body}")

    def tc_030() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        pid = state["po_draft_cancel"]["id"]
        c = ctx.client.request(
            "POST",
            f"/api/purchase-orders/{pid}/cancel",
            token=tok,
            json_body={"reason": "Đặt nhầm số lượng"},
        )
        assert_status(c, 200, "cancel draft PO")
        assert_eq(c.json_body["status"], "cancelled", "Trạng thái sau hủy phải là cancelled")
        assert_true("Đặt nhầm số lượng" in c.json_body["notes"], "Ghi chú phải lưu lý do hủy")

        # Cancel again -> 400
        c2 = ctx.client.request("POST", f"/api/purchase-orders/{pid}/cancel", token=tok, json_body={})
        assert_status(c2, 400, "cancel already-cancelled PO")

        # Unknown PO -> 404
        nf = ctx.client.request(
            "POST",
            "/api/purchase-orders/00000000-0000-0000-0000-000000000000/cancel",
            token=tok,
            json_body={},
        )
        assert_status(nf, 404, "cancel unknown PO")

    def tc_031() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        po1 = state["po1"]
        ing_id = state["ing"]["id"]
        sup_id = state["sup"]["id"]

        # Receive PO1 when old_stock == 0 -> WAC resets to incoming_cost_per_base (200 VND/g)
        rec = ctx.client.request(
            "POST",
            f"/api/purchase-orders/{po1['id']}/receive",
            token=tok,
            json_body={},
        )
        assert_status(rec, 200, "receive PO1 (old_stock == 0)")
        po1_after = rec.json_body
        state["po1"] = po1_after
        assert_eq(po1_after["status"], "received", "PO1 phải chuyển sang received")
        assert_eq(po1_after["payment_status"], "unpaid", "Không initial_payment -> unpaid")
        assert_eq(po1_after["due_date"], vn_date_offset_str(10), "due_date phải = today + payment_term_days (10)")
        assert_true(bool(po1_after["received_at"]), "received_at phải được set")

        ing_after = get_ingredient_by_id(ctx, ing_id)
        assert_float_close(ing_after["current_stock"], 2000.0, 1e-6, "Tồn sau PO1")
        assert_float_close(ing_after["weighted_avg_cost"], 200.0, 1e-4, "WAC khi old_stock==0")
        assert_eq(ing_after["last_purchase_price"], 200_000, "last_purchase_price sau PO1")

        # Verify supplier_ingredients updated
        sup_detail = ctx.client.request("GET", f"/api/suppliers/{sup_id}", token=tok).json_body
        si_row = next((x for x in sup_detail["ingredients"] if x["ingredient_id"] == ing_id), None)
        assert_true(si_row is not None, "Receive PO phải tự thêm/cập nhật supplier_ingredients")
        assert_eq(si_row["last_unit_price"], 200_000, "supplier_ingredients.last_unit_price sau PO1")

        # Verify purchase_in transaction
        txs = get_ingredient_transactions(ctx, ingredient_id=ing_id, tx_type="purchase_in")
        po1_tx = next((t for t in txs if t["reference_id"] == po1["id"]), None)
        assert_true(po1_tx is not None, "Phải có inventory_transactions purchase_in cho PO1")
        assert_float_close(po1_tx["quantity_delta"], 2000.0, 1e-6, "purchase_in delta")
        assert_float_close(po1_tx["stock_after"], 2000.0, 1e-6, "purchase_in stock_after")
        assert_eq(po1_tx["total_cost"], 400_000, "purchase_in total_cost")

    def tc_032() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        sup_id = state["sup"]["id"]
        ing_id = state["ing"]["id"]
        # Current state: stock = 2000g, wac = 200 VND/g
        # Receive 1.5 kg (= 1500g) at 315,000 VND/kg -> line_total = 472,500 -> incoming = 315 VND/g
        # Expected WAC = (2000*200 + 1500*315) / 3500 = 872500 / 3500 = 249.2857
        expected_wac = compute_expected_wac(2000.0, 200.0, 1500.0, 315.0)
        c = ctx.client.request(
            "POST",
            "/api/purchase-orders",
            token=tok,
            json_body={
                "supplier_id": sup_id,
                "items": [
                    {
                        "ingredient_id": ing_id,
                        "quantity_in_purchase_unit": 1.5,
                        "unit_price": 315_000,
                    }
                ],
            },
        )
        assert_status(c, 201, "create PO WAC branch (a)")
        po_wac2 = c.json_body
        rec = ctx.client.request(
            "POST",
            f"/api/purchase-orders/{po_wac2['id']}/receive",
            token=tok,
            json_body={},
        )
        assert_status(rec, 200, "receive PO WAC branch (a)")
        state["po_wac2"] = rec.json_body

        ing_after = get_ingredient_by_id(ctx, ing_id)
        assert_float_close(ing_after["current_stock"], 3500.0, 1e-6, "Tồn sau PO2")
        assert_float_close(ing_after["weighted_avg_cost"], expected_wac, 1e-4, "WAC nhánh old_stock > 0")
        assert_eq(ing_after["last_purchase_price"], 315_000, "last_purchase_price sau PO2")

        sup_detail = ctx.client.request("GET", f"/api/suppliers/{sup_id}", token=tok).json_body
        si_row = next(x for x in sup_detail["ingredients"] if x["ingredient_id"] == ing_id)
        assert_eq(si_row["last_unit_price"], 315_000, "supplier_ingredients cập nhật giá mới")

    def tc_033() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        sup_id = state["sup"]["id"]
        # Create dedicated ingredient with negative stock (-120g) and stale WAC 500 VND/g
        ing_neg = create_qa_ingredient(
            ctx,
            "neg-wac",
            name="Bột ca cao tồn âm QA",
            base_unit="g",
            purchase_unit="kg",
            conversion_factor=1000.0,
            current_stock=-120.0,
            min_stock=100.0,
            weighted_avg_cost=500.0,
            last_purchase_price=500_000,
        )
        c = ctx.client.request(
            "POST",
            "/api/purchase-orders",
            token=tok,
            json_body={
                "supplier_id": sup_id,
                "items": [
                    {
                        "ingredient_id": ing_neg["id"],
                        "quantity_in_purchase_unit": 1.0,
                        "unit_price": 280_000,
                    }
                ],
            },
        )
        assert_status(c, 201, "create PO for negative stock ingredient")
        po_neg = c.json_body
        rec = ctx.client.request(
            "POST",
            f"/api/purchase-orders/{po_neg['id']}/receive",
            token=tok,
            json_body={"initial_payment": {"amount": 280_000, "payment_method": "bank_transfer", "fund_source": "bank_account"}},
        )
        assert_status(rec, 200, "receive PO for negative stock ingredient")
        assert_eq(rec.json_body["payment_status"], "paid", "initial_payment đủ -> paid")

        ing_after = get_ingredient_by_id(ctx, ing_neg["id"])
        assert_float_close(ing_after["current_stock"], 880.0, 1e-6, "Tồn = -120 + 1000 = 880")
        assert_float_close(ing_after["weighted_avg_cost"], 280.0, 1e-4, "WAC khi old_stock < 0 phải reset về 280")

    def tc_034() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        sup = create_qa_supplier(ctx, "pay-sup", name="NCC Thanh toán từng phần", payment_term_days=7)
        ing = create_qa_ingredient(
            ctx,
            "pay-ing",
            name="Syrup kiểm thử công nợ",
            base_unit="ml",
            purchase_unit="chai",
            conversion_factor=750.0,
            current_stock=0.0,
            min_stock=500.0,
        )
        state["pay_sup"] = sup
        state["pay_ing"] = ing

        c = ctx.client.request(
            "POST",
            "/api/purchase-orders",
            token=tok,
            json_body={
                "supplier_id": sup["id"],
                "due_date": vn_date_offset_str(-2),  # Past due date for overdue test
                "items": [
                    {
                        "ingredient_id": ing["id"],
                        "quantity_in_purchase_unit": 2.0,
                        "unit_price": 150_000,
                    }
                ],
            },
        )
        assert_status(c, 201, "create PO with initial_payment")
        po = c.json_body

        rec = ctx.client.request(
            "POST",
            f"/api/purchase-orders/{po['id']}/receive",
            token=tok,
            json_body={
                "initial_payment": {
                    "amount": 100_000,
                    "payment_method": "cash",
                    "fund_source": "main_cash",
                    "reference_code": "INIT-01",
                    "note": "Đặt cọc khi nhận hàng",
                }
            },
        )
        assert_status(rec, 200, "receive PO with partial initial_payment")
        d = rec.json_body
        state["pay_po"] = d
        assert_eq(d["status"], "received", "status phải là received")
        assert_eq(d["payment_status"], "partial", "100k/300k -> partial")
        assert_eq(d["paid_amount"], 100_000, "paid_amount == 100k")
        assert_eq(d["remaining_amount"], 200_000, "remaining_amount == 200k")
        assert_true(d["is_overdue"] is True, "PO có due_date quá hạn & chưa trả hết -> is_overdue=True")
        assert_eq(len(d["payments"]), 1, "Phải có 1 dòng supplier_payments")
        assert_eq(d["payments"][0]["fund_source"], "main_cash", "fund_source phải khớp")

    def tc_035() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        sup_id = state["pay_sup"]["id"]
        ing_id = state["pay_ing"]["id"]
        stock_before = get_ingredient_by_id(ctx, ing_id)["current_stock"]

        c = ctx.client.request(
            "POST",
            "/api/purchase-orders",
            token=tok,
            json_body={
                "supplier_id": sup_id,
                "items": [{"ingredient_id": ing_id, "quantity_in_purchase_unit": 1.0, "unit_price": 100_000}],
            },
        )
        assert_status(c, 201, "create PO for invalid initial_payment")
        pid = c.json_body["id"]

        bad_inits = [
            {"initial_payment": {"amount": 100_001, "payment_method": "cash", "fund_source": "main_cash"}},
            {"initial_payment": {"amount": -5000, "payment_method": "cash", "fund_source": "main_cash"}},
            {"initial_payment": {"amount": 10_000, "payment_method": "crypto", "fund_source": "main_cash"}},
            {"initial_payment": {"amount": 10_000, "payment_method": "cash", "fund_source": "pocket"}},
        ]
        for body in bad_inits:
            r = ctx.client.request("POST", f"/api/purchase-orders/{pid}/receive", token=tok, json_body=body)
            assert_status(r, 400, f"receive invalid initial_payment {body}")

        # Must remain draft & stock untouched
        reloaded = ctx.client.request("GET", f"/api/purchase-orders/{pid}", token=tok).json_body
        assert_eq(reloaded["status"], "draft", "Receive thất bại phải giữ PO ở draft")
        assert_float_close(
            get_ingredient_by_id(ctx, ing_id)["current_stock"],
            stock_before,
            1e-6,
            "Receive thất bại không được cộng kho",
        )
        state["draft_for_pay_block"] = reloaded

    def tc_036() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        received_id = state["pay_po"]["id"]
        draft_id = state["draft_for_pay_block"]["id"]
        cancelled_id = state["po_draft_cancel"]["id"]

        # Double receive -> 400
        r_dup = ctx.client.request("POST", f"/api/purchase-orders/{received_id}/receive", token=tok, json_body={})
        assert_status(r_dup, 400, "receive already-received PO")

        # Cancel received -> 400
        c_rec = ctx.client.request("POST", f"/api/purchase-orders/{received_id}/cancel", token=tok, json_body={})
        assert_status(c_rec, 400, "cancel received PO")

        # Pay draft -> 400
        p_draft = ctx.client.request(
            "POST",
            f"/api/purchase-orders/{draft_id}/payments",
            token=tok,
            json_body={"amount": 10_000, "payment_method": "cash", "fund_source": "main_cash"},
        )
        assert_status(p_draft, 400, "pay draft PO")

        # Pay cancelled -> 400
        p_cancel = ctx.client.request(
            "POST",
            f"/api/purchase-orders/{cancelled_id}/payments",
            token=tok,
            json_body={"amount": 10_000, "payment_method": "cash", "fund_source": "main_cash"},
        )
        assert_status(p_cancel, 400, "pay cancelled PO")

    def tc_037() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        pid = state["pay_po"]["id"]
        # Overdue PO currently has total=300k, paid=100k, remaining=200k
        p1 = ctx.client.request(
            "POST",
            f"/api/purchase-orders/{pid}/payments",
            token=tok,
            json_body={
                "amount": 80_000,
                "payment_method": "cash",
                "fund_source": "cash_drawer",
                "note": "Trả đợt 2",
            },
        )
        assert_status(p1, 200, "payment 2 (partial)")
        assert_eq(p1.json_body["paid_amount"], 180_000, "paid_amount sau đợt 2")
        assert_eq(p1.json_body["remaining_amount"], 120_000, "remaining_amount sau đợt 2")
        assert_eq(p1.json_body["payment_status"], "partial", "180k/300k vẫn partial")

        # Capture payables summary BEFORE paying off PO1/PO2 completely
        state["expected_pay_po_rem"] = 120_000
        state["expected_po1_rem"] = state["po1"]["total_amount"]
        state["expected_po_wac2_rem"] = state["po_wac2"]["total_amount"]

        # Verify summary while pay_po is still partial & overdue
        ps = ctx.client.request("GET", "/api/suppliers/payables-summary", token=tok)
        assert_status(ps, 200, "GET /api/suppliers/payables-summary")
        state["payables_snapshot_before_payoff"] = ps.json_body

        # Now pay remaining 120k -> paid
        p2 = ctx.client.request(
            "POST",
            f"/api/purchase-orders/{pid}/payments",
            token=tok,
            json_body={
                "amount": 120_000,
                "payment_method": "bank_transfer",
                "fund_source": "bank_account",
                "reference_code": "FT-P3-DONE",
                "note": "Tất toán công nợ",
            },
        )
        assert_status(p2, 200, "payment 3 (full payoff)")
        assert_eq(p2.json_body["paid_amount"], 300_000, "paid_amount sau tất toán")
        assert_eq(p2.json_body["remaining_amount"], 0, "remaining_amount sau tất toán")
        assert_eq(p2.json_body["payment_status"], "paid", "300k/300k -> paid")
        assert_eq(p2.json_body["is_overdue"], False, "Đã trả đủ không còn overdue")
        assert_eq(len(p2.json_body["payments"]), 3, "Phải có 3 dòng lịch sử thanh toán")

    def tc_038() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        paid_pid = state["pay_po"]["id"]
        unpaid_pid = state["po1"]["id"]
        rem = state["po1"]["total_amount"]

        bad_cases = [
            (unpaid_pid, {"amount": 0, "payment_method": "cash", "fund_source": "main_cash"}),
            (unpaid_pid, {"amount": -1000, "payment_method": "cash", "fund_source": "main_cash"}),
            (unpaid_pid, {"amount": rem + 1, "payment_method": "cash", "fund_source": "main_cash"}),
            (unpaid_pid, {"amount": 1000, "payment_method": "bitcoin", "fund_source": "main_cash"}),
            (unpaid_pid, {"amount": 1000, "payment_method": "cash", "fund_source": "piggy_bank"}),
            (paid_pid, {"amount": 1000, "payment_method": "cash", "fund_source": "main_cash"}),
        ]
        for pid, body in bad_cases:
            r = ctx.client.request("POST", f"/api/purchase-orders/{pid}/payments", token=tok, json_body=body)
            assert_status(r, 400, f"invalid supplier payment {body} on {pid}")

    def tc_039() -> None:
        ps = state["payables_snapshot_before_payoff"]
        exp_pay_rem = state["expected_pay_po_rem"]
        exp_sup_rem = state["expected_po1_rem"] + state["expected_po_wac2_rem"]
        assert_eq(
            ps["total_outstanding"],
            exp_pay_rem + exp_sup_rem,
            "total_outstanding phải khớp tổng các PO chưa tất toán",
        )
        assert_eq(ps["total_overdue"], exp_pay_rem, "total_overdue phải khớp PO quá hạn")
        assert_eq(ps["total_unpaid_po_count"], 3, "Phải có đúng 3 PO chưa trả đủ")
        assert_eq(ps["total_overdue_po_count"], 1, "Phải có đúng 1 PO quá hạn")

        by_sid = {s["supplier_id"]: s for s in ps["suppliers"]}
        pay_sup_row = by_sid[state["pay_sup"]["id"]]
        assert_eq(pay_sup_row["outstanding_balance"], exp_pay_rem, "pay_sup outstanding")
        assert_eq(pay_sup_row["overdue_amount"], exp_pay_rem, "pay_sup overdue_amount")
        assert_eq(pay_sup_row["earliest_due_date"], vn_date_offset_str(-2), "pay_sup earliest_due_date")

        main_sup_row = by_sid[state["sup"]["id"]]
        assert_eq(main_sup_row["outstanding_balance"], exp_sup_rem, "main_sup outstanding")
        assert_eq(main_sup_row["overdue_amount"], 0, "main_sup không có PO quá hạn")

    def tc_040() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        # Filter by status, supplier, search & pagination clamp
        r_cancelled = ctx.client.request(
            "GET",
            "/api/purchase-orders",
            token=tok,
            query={"status": "cancelled", "page": 0, "page_size": 500},
        )
        assert_status(r_cancelled, 200, "GET /api/purchase-orders?status=cancelled")
        assert_eq(r_cancelled.json_body["page"], 1, "page=0 phải clamp về 1")
        assert_eq(r_cancelled.json_body["page_size"], 100, "page_size=500 phải clamp về 100")
        assert_true(
            any(x["id"] == state["po_draft_cancel"]["id"] for x in r_cancelled.json_body["items"]),
            "Lọc status=cancelled phải chứa PO đã hủy",
        )

        r_search = ctx.client.request(
            "GET",
            "/api/purchase-orders",
            token=tok,
            query={"search": "công nợ qa"},
        )
        assert_status(r_search, 200, "GET /api/purchase-orders Vietnamese search")
        assert_true(len(r_search.json_body["items"]) >= 2, "Tìm tên NCC tiếng Việt phải ra >= 2 PO")

        bad_status = ctx.client.request(
            "GET",
            "/api/purchase-orders",
            token=tok,
            query={"status": "shipping"},
        )
        assert_status(bad_status, 400, "PO invalid status filter")

        bad_pay = ctx.client.request(
            "GET",
            "/api/purchase-orders",
            token=tok,
            query={"payment_status": "overdue"},
        )
        assert_status(bad_pay, 400, "PO invalid payment_status filter")

    def tc_041() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        sup_id = state["sup"]["id"]
        ing_id = state["ing"]["id"]
        c = ctx.client.request(
            "POST",
            "/api/purchase-orders",
            token=tok,
            json_body={
                "supplier_id": sup_id,
                "notes": "Hàng mẫu tặng miễn phí",
                "items": [{"ingredient_id": ing_id, "quantity_in_purchase_unit": 0.1, "unit_price": 0}],
            },
        )
        assert_status(c, 201, "create zero-amount PO")
        rec = ctx.client.request("POST", f"/api/purchase-orders/{c.json_body['id']}/receive", token=tok, json_body={})
        assert_status(rec, 200, "receive zero-amount PO")
        assert_eq(rec.json_body["total_amount"], 0, "total_amount == 0")
        assert_eq(rec.json_body["payment_status"], "paid", "PO 0đ tự động payment_status=paid")

    def tc_042() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        sup_id = state["sup"]["id"]
        ing_conc = create_qa_ingredient(
            ctx,
            "po-race",
            name="Nguyên liệu race PO",
            conversion_factor=100.0,
            current_stock=0.0,
        )
        c = ctx.client.request(
            "POST",
            "/api/purchase-orders",
            token=tok,
            json_body={
                "supplier_id": sup_id,
                "items": [{"ingredient_id": ing_conc["id"], "quantity_in_purchase_unit": 1.0, "unit_price": 10_000}],
            },
        )
        assert_status(c, 201, "create PO for concurrent receive")
        pid = c.json_body["id"]

        def _receive(_: int) -> int:
            return ctx.client.request("POST", f"/api/purchase-orders/{pid}/receive", token=tok, json_body={}).status

        with ThreadPoolExecutor(max_workers=2) as pool:
            statuses = sorted(pool.map(_receive, [1, 2]))
        assert_eq(statuses, [200, 400], f"2 receive song song phải trả đúng [200, 400], thực tế {statuses}")
        assert_float_close(
            get_ingredient_by_id(ctx, ing_conc["id"])["current_stock"],
            100.0,
            1e-6,
            "Không được double-count tồn kho khi receive song song",
        )

    runner.run("TC-P3-027", group, "RBAC /api/purchase-orders*: unauth 401 & cashier/barista 403", tc_027)
    runner.run("TC-P3-028", group, "Tạo PO draft (PN-YYYYMMDD-0001 tuần tự), quy đổi & tính tiền", tc_028)
    runner.run("TC-P3-029", group, "Validation tạo PO (rỗng, âm, chiết khấu vượt, sai ngày)", tc_029)
    runner.run("TC-P3-030", group, "Hủy PO draft thành cancelled, chặn hủy lại & ID lạ 404", tc_030)
    runner.run("TC-P3-031", group, "Receive PO nhánh WAC old_stock==0, purchase_in, due_date & bảng giá", tc_031)
    runner.run("TC-P3-032", group, "Receive PO nhánh WAC old_stock>0 tính chuẩn 4 chữ số thập phân", tc_032)
    runner.run("TC-P3-033", group, "Receive PO nhánh WAC old_stock<0 reset về giá nhập mới", tc_033)
    runner.run("TC-P3-034", group, "Receive PO kèm initial_payment tạo partial & đánh dấu overdue", tc_034)
    runner.run("TC-P3-035", group, "Receive PO initial_payment lỗi rollback nguyên tử (giữ draft)", tc_035)
    runner.run("TC-P3-036", group, "Chặn receive lại, chặn hủy received, chặn trả PO draft/cancelled", tc_036)
    runner.run("TC-P3-037", group, "Thanh toán NCC từng phần (unpaid → partial → paid)", tc_037)
    runner.run("TC-P3-038", group, "Validation thanh toán NCC (vượt nợ, <=0, sai method/fund, đã paid)", tc_038)
    runner.run("TC-P3-039", group, "Đối soát chính xác /api/suppliers/payables-summary & quá hạn", tc_039)
    runner.run("TC-P3-040", group, "Lọc/tìm tiếng Việt/phân trang clamp GET /api/purchase-orders", tc_040)
    runner.run("TC-P3-041", group, "PO giá trị 0đ (hàng tặng) tự động payment_status=paid", tc_041)
    runner.run("TC-P3-042", group, "Receive song song 1 PO trả đúng [200, 400], không nhân đôi tồn", tc_042)
