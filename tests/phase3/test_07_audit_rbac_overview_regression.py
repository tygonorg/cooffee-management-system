"""TC-P3-069..076: Audit logs (details_json), Overview RBAC, secret scan, regression & restart persistence."""

from __future__ import annotations

from common import (
    SkipTest,
    TestContext,
    TestRunner,
    assert_eq,
    assert_float_close,
    assert_no_secret_leak_json,
    assert_status,
    assert_true,
    find_audit_logs,
    iter_all_audit_logs,
    parse_audit_details,
)


def run(runner: TestRunner, ctx: TestContext) -> None:
    group = "Audit, Overview & Regression"
    state: dict = {}

    def _get_audits() -> list[dict]:
        if "audits" not in state:
            tok = ctx.ensure_demo_tokens()["admin"]
            state["audits"] = list(iter_all_audit_logs(ctx.client, tok))
        return state["audits"]

    def tc_069() -> None:
        audits = _get_audits()
        for action, required_keys in (
            ("supplier.create", ("code", "name", "payment_term_days")),
            ("supplier.update", ("code", "name", "is_active")),
            ("supplier.ingredients_update", ("ingredient_count",)),
        ):
            matches = find_audit_logs(audits, action=action)
            assert_true(len(matches) >= 1, f"Thiếu audit log action='{action}'")
            details = parse_audit_details(matches[0])
            for key in required_keys:
                assert_true(key in details, f"audit '{action}' thiếu key '{key}' trong details_json: {details}")

    def tc_070() -> None:
        audits = _get_audits()
        for action, required_keys in (
            ("purchase_order.create", ("po_number", "supplier_code", "total_amount", "item_count")),
            ("purchase_order.receive", ("po_number", "total_amount", "paid_amount", "payment_status", "due_date")),
            ("purchase_order.cancel", ("po_number",)),
            (
                "supplier_payment.create",
                ("po_number", "supplier_code", "amount", "payment_method", "fund_source", "remaining_amount"),
            ),
        ):
            matches = find_audit_logs(audits, action=action)
            assert_true(len(matches) >= 1, f"Thiếu audit log action='{action}'")
            details = parse_audit_details(matches[0])
            for key in required_keys:
                assert_true(key in details, f"audit '{action}' thiếu key '{key}' trong details_json: {details}")

    def tc_071() -> None:
        audits = _get_audits()
        for action, required_keys in (
            ("ingredient.create", ("sku", "name", "current_stock", "weighted_avg_cost")),
            ("ingredient.update", ("sku", "name", "min_stock", "is_active")),
            ("inventory.waste", ("sku", "quantity_delta", "total_cost")),
            ("stocktake.create", ("stocktake_code", "item_count", "total_variance_value")),
            ("recipe.update", ("product_sku", "line_count", "estimated_cogs")),
        ):
            matches = find_audit_logs(audits, action=action)
            assert_true(len(matches) >= 1, f"Thiếu audit log action='{action}'")
            details = parse_audit_details(matches[0])
            for key in required_keys:
                assert_true(key in details, f"audit '{action}' thiếu key '{key}' trong details_json: {details}")

        refunds = find_audit_logs(audits, action="order.refund")
        assert_true(len(refunds) >= 2, "Phải có ít nhất 2 audit log order.refund (false & true)")
        restore_flags = [parse_audit_details(e).get("restore_inventory") for e in refunds]
        assert_true(True in restore_flags, f"Phải có audit order.refund với restore_inventory=True: {restore_flags}")
        assert_true(False in restore_flags, f"Phải có audit order.refund với restore_inventory=False: {restore_flags}")

    def tc_072() -> None:
        toks = ctx.ensure_demo_tokens()
        alerts = ctx.client.request("GET", "/api/inventory/alerts", token=toks["admin"]).json_body
        payables = ctx.client.request("GET", "/api/suppliers/payables-summary", token=toks["admin"]).json_body

        for role in ("admin", "manager"):
            r = ctx.client.request("GET", "/api/dashboard/overview", token=toks[role])
            assert_status(r, 200, f"{role} GET /api/dashboard/overview")
            ov = r.json_body
            assert_eq(ov["low_stock_count"], alerts["low_stock_count"], f"{role} low_stock_count khớp alerts")
            assert_eq(
                ov["expiring_batches_count"],
                alerts["expiring_count"],
                f"{role} expiring_batches_count khớp alerts",
            )
            assert_eq(
                ov["unpaid_payables_total"],
                payables["total_outstanding"],
                f"{role} unpaid_payables_total khớp payables-summary",
            )

    def tc_073() -> None:
        toks = ctx.ensure_demo_tokens()
        for role in ("cashier", "barista"):
            r = ctx.client.request("GET", "/api/dashboard/overview", token=toks[role])
            assert_status(r, 200, f"{role} GET /api/dashboard/overview")
            ov = r.json_body
            for field in (
                "low_stock_count",
                "expiring_batches_count",
                "unpaid_payables_total",
                "today_revenue",
                "current_cash_balance",
            ):
                assert_true(
                    ov.get(field) is None,
                    f"{role} không được thấy trường nhạy cảm '{field}' trên overview (got {ov.get(field)!r})",
                )

    def tc_074() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        paths = [
            "/api/suppliers",
            "/api/suppliers/payables-summary",
            "/api/purchase-orders",
            "/api/ingredients",
            "/api/inventory/alerts",
            "/api/inventory/transactions",
            "/api/stocktakes",
            "/api/recipes/cost-analysis",
        ]
        for path in paths:
            resp = ctx.client.request("GET", path, token=tok)
            assert_status(resp, 200, f"secret scan GET {path}")
            assert_no_secret_leak_json(resp.json_body, path)
        assert_no_secret_leak_json(_get_audits(), "/api/audit-logs")

    def tc_075() -> None:
        toks = ctx.ensure_demo_tokens()
        assert_status(ctx.client.request("GET", "/api/menu/pos", token=toks["cashier"]), 200, "regression menu/pos")
        assert_status(ctx.client.request("GET", "/api/kds/queue", token=toks["barista"]), 200, "regression kds/queue")
        ledger = ctx.client.request("GET", "/api/cash-ledger", token=toks["admin"])
        assert_status(ledger, 200, "regression cash-ledger")
        ss = ctx.client.request("GET", "/api/dashboard/sales-summary", token=toks["admin"])
        assert_status(ss, 200, "regression sales-summary")
        assert_eq(
            ledger.json_body["current_balance"],
            ss.json_body["current_cash_balance"],
            "cash-ledger.current_balance khớp sales-summary.current_cash_balance",
        )

    def tc_076() -> None:
        if ctx.mode != "spawned" or ctx.backend is None:
            raise SkipTest("Chỉ kiểm tra persistence qua restart trong chế độ spawned")
        tok = ctx.ensure_demo_tokens()["admin"]
        sup_cnt_b = len(ctx.client.request("GET", "/api/suppliers", token=tok).json_body)
        ing_list_b = ctx.client.request("GET", "/api/ingredients", token=tok).json_body
        ing_map_b = {i["id"]: (i["current_stock"], i["weighted_avg_cost"]) for i in ing_list_b}
        pay_b = ctx.client.request("GET", "/api/suppliers/payables-summary", token=tok).json_body["total_outstanding"]
        st_cnt_b = len(ctx.client.request("GET", "/api/stocktakes", token=tok).json_body)
        cost_b = ctx.client.request("GET", "/api/recipes/cost-analysis", token=tok).json_body["theoretical_vs_actual"]

        ctx.backend.restart()
        ctx.demo_tokens.clear()
        tok2 = ctx.ensure_demo_tokens()["admin"]

        sup_cnt_a = len(ctx.client.request("GET", "/api/suppliers", token=tok2).json_body)
        ing_list_a = ctx.client.request("GET", "/api/ingredients", token=tok2).json_body
        ing_map_a = {i["id"]: (i["current_stock"], i["weighted_avg_cost"]) for i in ing_list_a}
        pay_a = ctx.client.request("GET", "/api/suppliers/payables-summary", token=tok2).json_body["total_outstanding"]
        st_cnt_a = len(ctx.client.request("GET", "/api/stocktakes", token=tok2).json_body)
        cost_a = ctx.client.request("GET", "/api/recipes/cost-analysis", token=tok2).json_body["theoretical_vs_actual"]

        assert_eq(sup_cnt_a, sup_cnt_b, "Số NCC giữ nguyên sau restart")
        assert_eq(len(ing_map_a), len(ing_map_b), "Số nguyên liệu giữ nguyên sau restart")
        for iid, (stk_b, wac_b) in ing_map_b.items():
            stk_a, wac_a = ing_map_a[iid]
            assert_float_close(stk_a, stk_b, 1e-6, f"current_stock {iid} giữ nguyên sau restart")
            assert_float_close(wac_a, wac_b, 1e-4, f"weighted_avg_cost {iid} giữ nguyên sau restart")
        assert_eq(pay_a, pay_b, "Tổng công nợ giữ nguyên sau restart")
        assert_eq(st_cnt_a, st_cnt_b, "Số phiếu kiểm kho giữ nguyên sau restart")
        assert_eq(cost_a["total_snapshot_cogs"], cost_b["total_snapshot_cogs"], "Snapshot COGS giữ nguyên sau restart")

    runner.run("TC-P3-069", group, "Audit logs details_json cho NCC & bảng giá NCC", tc_069)
    runner.run("TC-P3-070", group, "Audit logs details_json cho PO create/receive/cancel & thanh toán NCC", tc_070)
    runner.run("TC-P3-071", group, "Audit logs details_json cho nguyên liệu, waste, stocktake, recipes & refund", tc_071)
    runner.run("TC-P3-072", group, "Overview trả đúng KPI Phase 3 cho admin & manager", tc_072)
    runner.run("TC-P3-073", group, "Overview ẩn (null) KPI Phase 3 & tài chính với cashier/barista", tc_073)
    runner.run("TC-P3-074", group, "Quét rò rỉ bí mật ($argon2/password_hash/pin_hash) toàn phân hệ Phase 3", tc_074)
    runner.run("TC-P3-075", group, "Hồi quy nhanh Phase 1/2 (menu, KDS, cash-ledger, sales-summary)", tc_075)
    runner.run("TC-P3-076", group, "Bền vững toàn bộ dữ liệu Kho/WAC/BOM/Công nợ sau backend.restart()", tc_076)
