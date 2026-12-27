"""TC-P5-017..029: Multi-fund cashbook RBAC, transfers, manual tx, Unicode search & POS/Shift/Supplier auto-sync."""

from __future__ import annotations

from common import (
    TestContext,
    TestRunner,
    assert_eq,
    assert_status,
    assert_true,
    create_qa_category,
    create_qa_ingredient,
    create_qa_product,
    create_qa_supplier,
    get_fund_accounts_map,
    http_get_raw,
    vn_today_str,
)


def _close_shift_if_open(ctx: TestContext) -> None:
    csh_tok = ctx.ensure_demo_tokens()["cashier"]
    cur = ctx.client.request("GET", "/api/shifts/current", token=csh_tok)
    if cur.status == 200 and cur.json_body.get("active_shift"):
        ctx.client.request(
            "POST",
            "/api/shifts/current/close",
            token=csh_tok,
            json_body={
                "actual_cash": 0,
                "cash_dropped_to_safe": 0,
                "next_shift_float": 0,
                "closing_note": "QA5 cleanup pre-shift",
            },
        )


def run(runner: TestRunner, ctx: TestContext) -> None:
    group = "Sổ quỹ & Auto-Sync"
    tag = ctx.run_id[:5].upper()

    shared_cat = {}
    shared_prod = {}

    def _ensure_prod() -> dict:
        if not shared_prod:
            cat = create_qa_category(ctx, "FundSync")
            shared_cat.update(cat)
            prod = create_qa_product(ctx, cat["id"], "SYNC", name=f"Món Sync QA5 {tag}", base_price=40_000)
            shared_prod.update(prod)
        return shared_prod

    def tc_017() -> None:
        endpoints = [
            ("GET", "/api/finance/fund-accounts", None),
            ("POST", "/api/finance/fund-accounts/transfer", {"from_account_id": "x", "to_account_id": "y", "amount": 1000}),
            ("GET", "/api/finance/transactions", None),
            ("POST", "/api/finance/transactions/manual", {"fund_account_id": "x", "tx_type": "manual_in", "amount": 1000, "note": "n"}),
            ("GET", "/api/finance/expense-categories", None),
            ("POST", "/api/finance/expense-categories", {"code": "RBAC1", "name": "RBAC", "cost_type": "fixed"}),
            ("GET", "/api/finance/expenses", None),
            ("POST", "/api/finance/expenses", {"category_id": "x", "title": "t", "amount": 1000, "expense_date": vn_today_str()}),
            ("PUT", "/api/finance/expenses/fake-id", {"title": "u"}),
            ("DELETE", "/api/finance/expenses/fake-id", None),
            ("GET", "/api/finance/pnl", None),
        ]
        for method, path, body in endpoints:
            assert_status(
                ctx.client.request(method, path, json_body=body),
                401,
                f"unauth {method} {path}",
            )
            for role in ("cashier", "barista"):
                tok = ctx.ensure_demo_tokens()[role]
                assert_status(
                    ctx.client.request(method, path, token=tok, json_body=body),
                    403,
                    f"{role} {method} {path} phải 403",
                )

    def tc_018() -> None:
        paths = [
            "/api/reports/menu-engineering",
            "/api/reports/hourly-sales",
            "/api/reports/staff-performance",
            "/api/reports/export.csv?report=pnl",
        ]
        for path in paths:
            st_un, _, _ = http_get_raw(ctx.client, path)
            assert_eq(st_un, 401, f"unauth GET {path}")
            for role in ("cashier", "barista"):
                tok = ctx.ensure_demo_tokens()[role]
                st_r, _, _ = http_get_raw(ctx.client, path, token=tok)
                assert_eq(st_r, 403, f"{role} GET {path} phải 403")

    def tc_019() -> None:
        mgr_tok = ctx.ensure_demo_tokens()["manager"]
        for path in (
            "/api/finance/fund-accounts",
            "/api/finance/transactions",
            "/api/finance/expense-categories",
            "/api/finance/expenses",
            "/api/finance/pnl",
            "/api/reports/menu-engineering",
            "/api/reports/hourly-sales",
            "/api/reports/staff-performance",
        ):
            assert_status(ctx.client.request("GET", path, token=mgr_tok), 200, f"manager GET {path}")
        st_csv, _, _ = http_get_raw(ctx.client, "/api/reports/export.csv?report=pnl", token=mgr_tok)
        assert_eq(st_csv, 200, "manager GET export.csv?report=pnl")

    def tc_020() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        funds = get_fund_accounts_map(ctx)
        drawer = funds["CASH_DRAWER"]
        main_cash = funds["MAIN_CASH"]

        # Self-transfer
        assert_status(
            ctx.client.request(
                "POST",
                "/api/finance/fund-accounts/transfer",
                token=tok,
                json_body={"from_account_id": drawer["id"], "to_account_id": drawer["id"], "amount": 50_000},
            ),
            400,
            "tự chuyển sang cùng quỹ phải 400",
        )
        # amount <= 0
        for bad_amt in (0, -50_000):
            assert_status(
                ctx.client.request(
                    "POST",
                    "/api/finance/fund-accounts/transfer",
                    token=tok,
                    json_body={"from_account_id": drawer["id"], "to_account_id": main_cash["id"], "amount": bad_amt},
                ),
                400,
                f"amount={bad_amt} phải 400",
            )
        # Empty IDs
        assert_status(
            ctx.client.request(
                "POST",
                "/api/finance/fund-accounts/transfer",
                token=tok,
                json_body={"from_account_id": "", "to_account_id": main_cash["id"], "amount": 10_000},
            ),
            400,
            "empty from_account_id phải 400",
        )
        # Overdraft
        assert_status(
            ctx.client.request(
                "POST",
                "/api/finance/fund-accounts/transfer",
                token=tok,
                json_body={
                    "from_account_id": drawer["id"],
                    "to_account_id": main_cash["id"],
                    "amount": drawer["current_balance"] + 1,
                },
            ),
            400,
            "vượt số dư quỹ nguồn phải 400",
        )
        # Unknown account -> 404
        assert_status(
            ctx.client.request(
                "POST",
                "/api/finance/fund-accounts/transfer",
                token=tok,
                json_body={"from_account_id": "missing-id", "to_account_id": main_cash["id"], "amount": 10_000},
            ),
            404,
            "quỹ không tồn tại phải 404",
        )

    def tc_021() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        before = get_fund_accounts_map(ctx)
        total_before = sum(f["current_balance"] for f in before.values())
        amt = 1_000_000
        resp = ctx.client.request(
            "POST",
            "/api/finance/fund-accounts/transfer",
            token=tok,
            json_body={
                "from_account_id": before["MAIN_CASH"]["id"],
                "to_account_id": before["BANK_ACCOUNT"]["id"],
                "amount": amt,
                "note": f"Nộp tiền mặt vào ngân hàng {tag}",
            },
        )
        assert_status(resp, 201, "chuyển quỹ nội bộ hợp lệ")
        body = resp.json_body
        t_out = body["transfer_out"]
        t_in = body["transfer_in"]
        assert_eq(t_out["tx_type"], "transfer_out", "transfer_out.tx_type")
        assert_eq(t_in["tx_type"], "transfer_in", "transfer_in.tx_type")
        assert_eq(t_out["category"], "fund_transfer", "transfer_out.category")
        assert_eq(t_in["category"], "fund_transfer", "transfer_in.category")
        assert_eq(t_out["reference_id"], t_in["reference_id"], "cặp chuyển quỹ phải chung reference_id")
        assert_eq(t_out["balance_after"], before["MAIN_CASH"]["current_balance"] - amt, "balance_after quỹ nguồn")
        assert_eq(t_in["balance_after"], before["BANK_ACCOUNT"]["current_balance"] + amt, "balance_after quỹ đích")

        after = get_fund_accounts_map(ctx)
        assert_eq(after["MAIN_CASH"]["current_balance"], before["MAIN_CASH"]["current_balance"] - amt, "MAIN_CASH giảm")
        assert_eq(after["BANK_ACCOUNT"]["current_balance"], before["BANK_ACCOUNT"]["current_balance"] + amt, "BANK_ACCOUNT tăng")
        assert_eq(sum(f["current_balance"] for f in after.values()), total_before, "Tổng tiền toàn hệ thống không đổi")

    def tc_022() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        before = get_fund_accounts_map(ctx)
        mc_id = before["MAIN_CASH"]["id"]
        mc_bal = before["MAIN_CASH"]["current_balance"]

        # Validations
        for payload, desc in (
            ({"fund_account_id": mc_id, "tx_type": "invalid", "amount": 1000, "note": "x"}, "tx_type sai"),
            ({"fund_account_id": mc_id, "tx_type": "manual_in", "amount": 0, "note": "x"}, "amount=0"),
            ({"fund_account_id": mc_id, "tx_type": "manual_in", "amount": -100, "note": "x"}, "amount âm"),
            ({"fund_account_id": mc_id, "tx_type": "manual_in", "amount": 1000, "note": "   "}, "note trống"),
            ({"fund_account_id": mc_id, "tx_type": "manual_out", "amount": mc_bal + 100, "note": "vượt"}, "chi vượt số dư"),
        ):
            assert_status(
                ctx.client.request("POST", "/api/finance/transactions/manual", token=tok, json_body=payload),
                400,
                f"manual tx validation: {desc}",
            )

        r_in = ctx.client.request(
            "POST",
            "/api/finance/transactions/manual",
            token=tok,
            json_body={
                "fund_account_id": mc_id,
                "tx_type": "manual_in",
                "amount": 500_000,
                "note": f"Bổ sung vốn tiền lẻ đặc biệt {tag}",
            },
        )
        assert_status(r_in, 201, "manual_in")
        assert_eq(r_in.json_body["tx_type"], "inflow", "manual_in map -> inflow")
        assert_eq(r_in.json_body["category"], "manual_in", "category manual_in")
        assert_eq(r_in.json_body["balance_after"], mc_bal + 500_000, "balance_after manual_in")

        r_out = ctx.client.request(
            "POST",
            "/api/finance/transactions/manual",
            token=tok,
            json_body={
                "fund_account_id": mc_id,
                "tx_type": "manual_out",
                "amount": 200_000,
                "note": f"Rút quỹ dự phòng {tag}",
            },
        )
        assert_status(r_out, 201, "manual_out")
        assert_eq(r_out.json_body["tx_type"], "outflow", "manual_out map -> outflow")
        assert_eq(r_out.json_body["category"], "manual_out", "category manual_out")
        assert_eq(r_out.json_body["balance_after"], mc_bal + 300_000, "balance_after manual_out")

    def tc_023() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        # Unicode case-insensitive search (lowercase + uppercase Vietnamese)
        r_uni1 = ctx.client.request("GET", "/api/finance/transactions", token=tok, query={"search": "bổ sung vốn tiền lẻ"})
        assert_status(r_uni1, 200, "search unicode lower")
        assert_true(r_uni1.json_body["total"] >= 1, "Phải tìm thấy giao dịch Unicode tiếng Việt")
        r_uni2 = ctx.client.request("GET", "/api/finance/transactions", token=tok, query={"search": "TIỀN LẺ ĐẶC BIỆT"})
        assert_status(r_uni2, 200, "search unicode upper")
        assert_true(r_uni2.json_body["total"] >= 1, "Tìm kiếm tiếng Việt không phân biệt hoa/thường")

        # Filter by category & clamp pagination
        r_cat = ctx.client.request(
            "GET",
            "/api/finance/transactions",
            token=tok,
            query={"category": "fund_transfer", "page": 0, "page_size": 500},
        )
        assert_status(r_cat, 200, "filter category + clamp")
        assert_eq(r_cat.json_body["page"], 1, "page clamp về 1")
        assert_eq(r_cat.json_body["page_size"], 200, "page_size clamp về 200")
        assert_true(
            all(it["category"] == "fund_transfer" for it in r_cat.json_body["items"]),
            "Mọi item phải thuộc category=fund_transfer",
        )
        calc_in = sum(it["amount"] for it in r_cat.json_body["items"] if it["tx_type"] in ("inflow", "transfer_in"))
        calc_out = sum(it["amount"] for it in r_cat.json_body["items"] if it["tx_type"] in ("outflow", "transfer_out"))
        assert_eq(r_cat.json_body["total_inflow"], calc_in, "total_inflow khớp")
        assert_eq(r_cat.json_body["total_outflow"], calc_out, "total_outflow khớp")

        # Invalid filters -> 400
        for q in ({"tx_type": "bogus"}, {"category": "bogus"}, {"from": "not-a-date"}):
            assert_status(ctx.client.request("GET", "/api/finance/transactions", token=tok, query=q), 400, f"bad filter {q}")

    created_noncash_order: dict = {}

    def tc_024() -> None:
        csh_tok = ctx.ensure_demo_tokens()["cashier"]
        prod = _ensure_prod()
        before = get_fund_accounts_map(ctx)
        # 3 units * 40,000 = 120,000 split across bank_transfer (50k), card (40k), ewallet (30k)
        ord_r = ctx.client.request(
            "POST",
            "/api/orders",
            token=csh_tok,
            json_body={
                "channel": "take_away",
                "items": [{"product_id": prod["id"], "quantity": 3}],
                "payments": [
                    {"method": "bank_transfer", "amount": 50_000},
                    {"method": "card", "amount": 40_000},
                    {"method": "ewallet", "amount": 30_000},
                ],
            },
        )
        assert_status(ord_r, 201, "POS split non-cash checkout")
        created_noncash_order.update(ord_r.json_body)

        after = get_fund_accounts_map(ctx)
        assert_eq(
            after["BANK_ACCOUNT"]["current_balance"],
            before["BANK_ACCOUNT"]["current_balance"] + 50_000,
            "bank_transfer phải cộng vào BANK_ACCOUNT",
        )
        assert_eq(
            after["EWALLET_DELIVERY"]["current_balance"],
            before["EWALLET_DELIVERY"]["current_balance"] + 70_000,
            "card (40k) + ewallet (30k) phải cộng vào EWALLET_DELIVERY",
        )
        assert_eq(
            after["CASH_DRAWER"]["current_balance"],
            before["CASH_DRAWER"]["current_balance"],
            "thanh toán phi tiền mặt không tác động CASH_DRAWER",
        )

    def tc_025() -> None:
        assert_true(bool(created_noncash_order.get("id")), "Cần đơn hàng phi tiền mặt từ TC-P5-024")
        mgr_tok = ctx.ensure_demo_tokens()["manager"]
        csh_tok = ctx.ensure_demo_tokens()["cashier"]
        prod = _ensure_prod()
        before = get_fund_accounts_map(ctx)

        # Cash-only order must NOT touch BANK_ACCOUNT or EWALLET_DELIVERY
        cash_ord = ctx.client.request(
            "POST",
            "/api/orders",
            token=csh_tok,
            json_body={
                "channel": "take_away",
                "items": [{"product_id": prod["id"], "quantity": 1}],
                "payments": [{"method": "cash", "amount": 40_000}],
            },
        )
        assert_status(cash_ord, 201, "POS cash-only order")
        after_cash = get_fund_accounts_map(ctx)
        assert_eq(
            after_cash["BANK_ACCOUNT"]["current_balance"],
            before["BANK_ACCOUNT"]["current_balance"],
            "đơn cash không cộng BANK_ACCOUNT",
        )
        assert_eq(
            after_cash["EWALLET_DELIVERY"]["current_balance"],
            before["EWALLET_DELIVERY"]["current_balance"],
            "đơn cash không cộng EWALLET_DELIVERY",
        )

        # Refund the bank/card/ewallet order -> reverses BANK_ACCOUNT (-50k) and EWALLET_DELIVERY (-70k)
        ref_r = ctx.client.request(
            "POST",
            f"/api/orders/{created_noncash_order['id']}/refund",
            token=mgr_tok,
            json_body={"reason": f"Hoàn tiền auto-sync {tag}"},
        )
        assert_status(ref_r, 200, "refund non-cash order")
        after_ref = get_fund_accounts_map(ctx)
        assert_eq(
            after_ref["BANK_ACCOUNT"]["current_balance"],
            before["BANK_ACCOUNT"]["current_balance"] - 50_000,
            "refund bank_transfer phải trừ BANK_ACCOUNT",
        )
        assert_eq(
            after_ref["EWALLET_DELIVERY"]["current_balance"],
            before["EWALLET_DELIVERY"]["current_balance"] - 70_000,
            "refund card+ewallet phải trừ EWALLET_DELIVERY",
        )

    def tc_026() -> None:
        csh_tok = ctx.ensure_demo_tokens()["cashier"]
        _close_shift_if_open(ctx)
        before = get_fund_accounts_map(ctx)
        total_before = sum(f["current_balance"] for f in before.values())

        assert_status(
            ctx.client.request(
                "POST",
                "/api/shifts/open",
                token=csh_tok,
                json_body={"opening_float": 500_000, "opening_note": f"Mở ca QA5 {tag}"},
            ),
            201,
            "open shift",
        )
        assert_status(
            ctx.client.request(
                "POST",
                "/api/shifts/current/movements",
                token=csh_tok,
                json_body={"movement_type": "cash_drop", "amount": 200_000, "reason": f"Nộp giữa ca QA5 {tag}"},
            ),
            201,
            "shift cash_drop",
        )
        after = get_fund_accounts_map(ctx)
        assert_eq(
            after["CASH_DRAWER"]["current_balance"],
            before["CASH_DRAWER"]["current_balance"] - 200_000,
            "cash_drop trừ CASH_DRAWER",
        )
        assert_eq(
            after["MAIN_CASH"]["current_balance"],
            before["MAIN_CASH"]["current_balance"] + 200_000,
            "cash_drop cộng MAIN_CASH",
        )
        assert_eq(sum(f["current_balance"] for f in after.values()), total_before, "cash_drop bảo toàn tổng quỹ")

    def tc_027() -> None:
        csh_tok = ctx.ensure_demo_tokens()["cashier"]
        adm_tok = ctx.ensure_demo_tokens()["admin"]
        before = get_fund_accounts_map(ctx)
        tx_before = ctx.client.request(
            "GET", "/api/finance/transactions", token=adm_tok, query={"category": "shift_cash_drop"}
        ).json_body["total"]

        # Close current shift with cash_dropped_to_safe = 150,000
        assert_status(
            ctx.client.request(
                "POST",
                "/api/shifts/current/close",
                token=csh_tok,
                json_body={
                    "actual_cash": 300_000,
                    "cash_dropped_to_safe": 150_000,
                    "next_shift_float": 150_000,
                    "closing_note": f"Chốt ca QA5 {tag}",
                },
            ),
            200,
            "close shift with cash_dropped_to_safe",
        )
        after = get_fund_accounts_map(ctx)
        assert_eq(
            after["CASH_DRAWER"]["current_balance"],
            before["CASH_DRAWER"]["current_balance"] - 150_000,
            "đóng ca cash_dropped_to_safe trừ CASH_DRAWER",
        )
        assert_eq(
            after["MAIN_CASH"]["current_balance"],
            before["MAIN_CASH"]["current_balance"] + 150_000,
            "đóng ca cash_dropped_to_safe cộng MAIN_CASH",
        )
        tx_after_drop = ctx.client.request(
            "GET", "/api/finance/transactions", token=adm_tok, query={"category": "shift_cash_drop"}
        ).json_body["total"]
        assert_eq(tx_after_drop, tx_before + 2, "cash_dropped_to_safe > 0 tạo cặp transfer_out/transfer_in")

        # Open & close with cash_dropped_to_safe == 0 -> NO new shift_cash_drop tx
        assert_status(
            ctx.client.request(
                "POST",
                "/api/shifts/open",
                token=csh_tok,
                json_body={"opening_float": 150_000, "opening_note": "Ca drop=0"},
            ),
            201,
            "open shift drop=0",
        )
        assert_status(
            ctx.client.request(
                "POST",
                "/api/shifts/current/close",
                token=csh_tok,
                json_body={
                    "actual_cash": 150_000,
                    "cash_dropped_to_safe": 0,
                    "next_shift_float": 150_000,
                },
            ),
            200,
            "close shift drop=0",
        )
        tx_after_zero = ctx.client.request(
            "GET", "/api/finance/transactions", token=adm_tok, query={"category": "shift_cash_drop"}
        ).json_body["total"]
        assert_eq(tx_after_zero, tx_after_drop, "cash_dropped_to_safe == 0 không sinh bút toán shift_cash_drop")

    def tc_028() -> None:
        adm_tok = ctx.ensure_demo_tokens()["admin"]
        sup = create_qa_supplier(ctx, "P5")
        ing = create_qa_ingredient(ctx, "SUP", current_stock=0.0, weighted_avg_cost=100.0)
        before = get_fund_accounts_map(ctx)

        po_r = ctx.client.request(
            "POST",
            "/api/purchase-orders",
            token=adm_tok,
            json_body={
                "supplier_id": sup["id"],
                "items": [{"ingredient_id": ing["id"], "quantity_in_purchase_unit": 3.0, "unit_price": 100_000}],
            },
        )
        assert_status(po_r, 201, "create PO")
        po_id = po_r.json_body["id"]

        # Receive with initial_payment from bank_account (50k)
        assert_status(
            ctx.client.request(
                "POST",
                f"/api/purchase-orders/{po_id}/receive",
                token=adm_tok,
                json_body={
                    "initial_payment": {
                        "amount": 50_000,
                        "payment_method": "bank_transfer",
                        "fund_source": "bank_account",
                    }
                },
            ),
            200,
            "receive PO bank_account 50k",
        )
        # Subsequent payments from main_cash (75k) and cash_drawer (25k)
        assert_status(
            ctx.client.request(
                "POST",
                f"/api/purchase-orders/{po_id}/payments",
                token=adm_tok,
                json_body={"amount": 75_000, "payment_method": "cash", "fund_source": "main_cash"},
            ),
            200,
            "supplier payment main_cash 75k",
        )
        assert_status(
            ctx.client.request(
                "POST",
                f"/api/purchase-orders/{po_id}/payments",
                token=adm_tok,
                json_body={"amount": 25_000, "payment_method": "cash", "fund_source": "cash_drawer"},
            ),
            200,
            "supplier payment cash_drawer 25k",
        )

        after = get_fund_accounts_map(ctx)
        assert_eq(
            after["BANK_ACCOUNT"]["current_balance"],
            before["BANK_ACCOUNT"]["current_balance"] - 50_000,
            "trả NCC bank_account trừ BANK_ACCOUNT",
        )
        assert_eq(
            after["MAIN_CASH"]["current_balance"],
            before["MAIN_CASH"]["current_balance"] - 75_000,
            "trả NCC main_cash trừ MAIN_CASH",
        )
        assert_eq(
            after["CASH_DRAWER"]["current_balance"],
            before["CASH_DRAWER"]["current_balance"] - 25_000,
            "trả NCC cash_drawer trừ CASH_DRAWER",
        )

    def tc_029() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        funds = get_fund_accounts_map(ctx)
        for code, acc in funds.items():
            tx_resp = ctx.client.request(
                "GET",
                "/api/finance/transactions",
                token=tok,
                query={"fund_account_id": acc["id"], "page_size": 200},
            )
            assert_status(tx_resp, 200, f"transactions for {code}")
            body = tx_resp.json_body
            assert_true(body["total"] <= 200, f"quá 200 giao dịch trong test cho {code}")
            expected = acc["opening_balance"] + body["total_inflow"] - body["total_outflow"]
            assert_eq(
                acc["current_balance"],
                expected,
                f"Đối soát sổ quỹ {code}: opening + inflow - outflow phải == current_balance",
            )

    runner.run("TC-P5-017", group, "RBAC: unauth 401, cashier/barista 403 trên toàn bộ /api/finance/*", tc_017)
    runner.run("TC-P5-018", group, "RBAC: unauth 401, cashier/barista 403 trên toàn bộ /api/reports/*", tc_018)
    runner.run("TC-P5-019", group, "RBAC: manager truy cập đọc /api/finance/* & /api/reports/*", tc_019)
    runner.run("TC-P5-020", group, "Validation chuyển quỹ (trùng quỹ, <=0, rỗng, vượt số dư, 404)", tc_020)
    runner.run("TC-P5-021", group, "Chuyển quỹ nội bộ nguyên tử: cặp transfer_out/transfer_in & balance_after", tc_021)
    runner.run("TC-P5-022", group, "Thu/Chi thủ công (manual_in/manual_out) & validation biên", tc_022)
    runner.run("TC-P5-023", group, "Lọc, phân trang clamp & tìm kiếm Unicode tiếng Việt trên sổ quỹ", tc_023)
    runner.run("TC-P5-024", group, "Auto-sync POS: bank_transfer -> BANK_ACCOUNT, card/ewallet -> EWALLET_DELIVERY", tc_024)
    runner.run("TC-P5-025", group, "Auto-sync refund phi tiền mặt trừ ngược quỹ & cash không ảnh hưởng", tc_025)
    runner.run("TC-P5-026", group, "Auto-sync shift cash_drop chuyển CASH_DRAWER -> MAIN_CASH", tc_026)
    runner.run("TC-P5-027", group, "Auto-sync đóng ca cash_dropped_to_safe > 0 (và =0 không sinh tx)", tc_027)
    runner.run("TC-P5-028", group, "Auto-sync supplier_payments trừ đúng quỹ theo fund_source", tc_028)
    runner.run("TC-P5-029", group, "Đối soát tổng quát opening + inflow - outflow == current_balance", tc_029)
