"""TC-P1-089..095: Dashboard sales-summary, overview backward-compatibility & leak scan."""

from __future__ import annotations

from datetime import datetime, timedelta

from common import (
    DEMO_ACCOUNTS,
    TestContext,
    TestRunner,
    VN_TZ,
    assert_eq,
    assert_no_secret_leak_json,
    assert_status,
    assert_true,
    cancel_if_open,
    find_product_by_sku,
    get_cash_ledger,
    get_pos_menu,
    get_sales_summary,
    iter_all_audit_logs,
    vn_today_str,
)


def run(runner: TestRunner, ctx: TestContext) -> None:
    group = "Dashboard & Security"
    state: dict = {}

    def _tokens() -> dict[str, str]:
        return ctx.ensure_demo_tokens()

    def tc_089() -> None:
        assert_status(ctx.client.request("GET", "/api/dashboard/sales-summary"), 401, "unauth sales-summary")
        assert_status(ctx.client.request("GET", "/api/dashboard/sales-summary", token=_tokens()["barista"]), 403, "barista sales-summary")
        for role in ("cashier", "manager", "admin"):
            assert_status(ctx.client.request("GET", "/api/dashboard/sales-summary", token=_tokens()[role]), 200, f"{role} sales-summary")

    def tc_090() -> None:
        base_sum = get_sales_summary(ctx)
        base_bal = get_cash_ledger(ctx)["current_balance"]
        menu = get_pos_menu(ctx)
        mc01 = find_product_by_sku(menu, "MC01")
        bk02 = find_product_by_sku(menu, "BK02")
        tok = _tokens()["cashier"]

        # 1. Paid cash order (keep paid)
        d1 = ctx.client.request("POST", "/api/orders", token=tok, json_body={"channel": "take_away", "items": [{"product_id": mc01["id"], "quantity": 2}]})
        assert_status(d1, 201)
        t1 = d1.json_body["total_amount"]
        assert_status(ctx.client.request("POST", f"/api/orders/{d1.json_body['id']}/pay", token=tok, json_body={"payments": [{"method": "cash", "amount": t1, "cash_received": t1}]}), 200)

        # 2. Paid bank order then refunded (must NOT count toward today_revenue)
        d2 = ctx.client.request("POST", "/api/orders", token=tok, json_body={"channel": "take_away", "items": [{"product_id": bk02["id"], "quantity": 1}]})
        assert_status(d2, 201)
        t2 = d2.json_body["total_amount"]
        assert_status(ctx.client.request("POST", f"/api/orders/{d2.json_body['id']}/pay", token=tok, json_body={"payments": [{"method": "bank_transfer", "amount": t2}]}), 200)
        assert_status(ctx.client.request("POST", f"/api/orders/{d2.json_body['id']}/refund", token=_tokens()["admin"], json_body={"reason": "Loại khỏi doanh thu"}), 200)

        # 3. Open order (must count in open_orders_count, NOT revenue)
        d3 = ctx.client.request("POST", "/api/orders", token=tok, json_body={"channel": "take_away", "items": [{"product_id": bk02["id"], "quantity": 1}]})
        assert_status(d3, 201)
        try:
            after = get_sales_summary(ctx)
            assert_eq(after["date"], vn_today_str())
            assert_eq(after["today_revenue"], base_sum["today_revenue"] + t1)
            assert_eq(after["paid_orders_count"], base_sum["paid_orders_count"] + 1)
            assert_eq(after["open_orders_count"], base_sum["open_orders_count"] + 1)
            exp_aov = (after["today_revenue"] + after["paid_orders_count"] // 2) // after["paid_orders_count"]
            assert_eq(after["average_order_value"], exp_aov)
            assert_eq(after["current_cash_balance"], base_bal + t1)
            state["summary"] = after
        finally:
            cancel_if_open(ctx, d3.json_body["id"])

    def tc_091() -> None:
        s = state.get("summary") or get_sales_summary(ctx)
        pb_sum = sum(p["total_amount"] for p in s["payment_breakdown"])
        assert_eq(pb_sum, s["today_revenue"], "Tổng payment_breakdown hôm nay phải khớp today_revenue")
        for p in s["payment_breakdown"]:
            assert_true(
                p["method"] in {"cash", "bank_transfer", "card", "ewallet"},
                f"Phương thức thanh toán không hợp lệ trong breakdown: {p['method']!r}",
            )
            assert_true(
                p["transaction_count"] >= 1,
                f"transaction_count của {p['method']!r} phải >= 1",
            )

    def tc_092() -> None:
        s = state.get("summary") or get_sales_summary(ctx)
        top = s["top_products"]
        assert_true(len(top) >= 1 and len(top) <= 8, "top_products phải có 1..=8 phần tử")
        sort_keys = [(x["revenue"], x["quantity_sold"]) for x in top]
        assert_eq(sort_keys, sorted(sort_keys, reverse=True), "top_products phải sắp xếp giảm dần theo revenue, qty")

        series = s["revenue_last_7_days"]
        assert_eq(len(series), 7, "revenue_last_7_days phải có đúng 7 ngày")
        today = datetime.now(VN_TZ).date()
        expected_dates = [(today - timedelta(days=6 - i)).strftime("%Y-%m-%d") for i in range(7)]
        assert_eq([d["date"] for d in series], expected_dates)
        assert_eq(series[-1]["revenue"], s["today_revenue"])
        assert_eq(series[-1]["order_count"], s["paid_orders_count"])

    def tc_093() -> None:
        summary = get_sales_summary(ctx)
        for role in ("admin", "manager"):
            resp = ctx.client.request("GET", "/api/dashboard/overview", token=_tokens()[role])
            assert_status(resp, 200, f"{role} GET /api/dashboard/overview")
            ov = resp.json_body
            # Phase 0 backward-compatible fields
            for key in (
                "current_user",
                "store",
                "db_driver",
                "version",
                "vietqr_configured",
                "total_users",
                "active_users",
                "pin_enabled_users",
                "recent_audit_count",
            ):
                assert_true(key in ov and ov[key] is not None, f"{role} overview thiếu trường Phase 0 '{key}'")
            # Phase 1 additions
            assert_eq(ov["today_revenue"], summary["today_revenue"])
            assert_eq(ov["paid_orders_today"], summary["paid_orders_count"])
            assert_eq(ov["average_order_value"], summary["average_order_value"])
            assert_eq(ov["current_cash_balance"], summary["current_cash_balance"])
            assert_eq(ov["open_tables_count"], summary["open_tables_count"])
            assert_true(
                isinstance(ov["active_products_count"], int) and ov["active_products_count"] >= 1,
                "active_products_count phải là số nguyên >= 1",
            )

    def tc_094() -> None:
        for role in ("cashier", "barista"):
            resp = ctx.client.request("GET", "/api/dashboard/overview", token=_tokens()[role])
            assert_status(resp, 200, f"{role} GET /api/dashboard/overview")
            ov = resp.json_body
            for hidden_key in (
                "total_users",
                "active_users",
                "pin_enabled_users",
                "recent_audit_count",
                "today_revenue",
                "paid_orders_today",
                "average_order_value",
                "current_cash_balance",
            ):
                assert_eq(ov[hidden_key], None, f"{role} overview phải ẩn '{hidden_key}' (null)")
            assert_true(isinstance(ov["open_tables_count"], int), f"{role} vẫn thấy open_tables_count")
            assert_true(isinstance(ov["active_products_count"], int), f"{role} vẫn thấy active_products_count")

    def tc_095() -> None:
        tokens = _tokens()
        for path in ("/api/menu/pos", "/api/products", "/api/tables", "/api/orders", "/api/cash-ledger", "/api/dashboard/sales-summary", "/api/dashboard/overview"):
            r = ctx.client.request("GET", path, token=tokens["admin"])
            assert_status(r, 200, f"leak scan {path}")
            assert_no_secret_leak_json(r.json_body, path)

        forbidden_passwords = {acc["password"] for acc in DEMO_ACCOUNTS}
        forbidden_pins = {acc["pin"] for acc in DEMO_ACCOUNTS}
        for log in iter_all_audit_logs(ctx.client, tokens["admin"]):
            assert_no_secret_leak_json(log, f"audit:{log.get('id')}")
            details_raw = log.get("details_json", "")
            details_str = str(details_raw)
            for pw in forbidden_passwords:
                assert_true(pw not in details_str, f"Phát hiện rò rỉ password trong audit log {log.get('action')}")
            action = str(log.get("action", ""))
            if action.startswith(("auth.", "user.")):
                for pin in forbidden_pins:
                    assert_true(pin not in details_str, f"Phát hiện rò rỉ PIN '{pin}' trong audit log {action}")

    runner.run("TC-P1-089", group, "RBAC GET /api/dashboard/sales-summary (barista 403)", tc_089)
    runner.run("TC-P1-090", group, "Đối soát doanh thu hôm nay, số đơn paid, AOV, open_orders, số dư két", tc_090)
    runner.run("TC-P1-091", group, "payment_breakdown khớp tổng today_revenue (đã loại đơn refunded)", tc_091)
    runner.run("TC-P1-092", group, "top_products (≤8, giảm dần) & chuỗi revenue_last_7_days", tc_092)
    runner.run("TC-P1-093", group, "Tương thích ngược GET /api/dashboard/overview cho admin/manager", tc_093)
    runner.run("TC-P1-094", group, "Ẩn KPI tài chính & quản trị trên overview cho cashier/barista", tc_094)
    runner.run("TC-P1-095", group, "Không rò rỉ hash/secret trên toàn bộ API Phase 1 & audit_logs", tc_095)
