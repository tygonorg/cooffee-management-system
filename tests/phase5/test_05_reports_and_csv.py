"""TC-P5-043..051: Menu Engineering, 24h Hourly Sales, Staff Performance & RFC 4180 UTF-8 BOM CSV exports."""

from __future__ import annotations

import csv
import io

from common import (
    TestContext,
    TestRunner,
    assert_eq,
    assert_status,
    assert_true,
    create_qa_category,
    create_qa_ingredient,
    create_qa_product,
    http_get_raw,
    set_qa_recipe,
    vn_now,
    vn_today_str,
)

ALL_CSV_REPORTS = ("pnl", "orders", "cash_ledger", "menu_engineering", "payables", "payroll")


def _parse_csv_bom(raw: bytes) -> list[list[str]]:
    assert_true(raw.startswith(b"\xef\xbb\xbf"), "File CSV phải bắt đầu bằng UTF-8 BOM (\\xef\\xbb\\xbf)")
    text = raw[3:].decode("utf-8")
    return list(csv.reader(io.StringIO(text)))


def run(runner: TestRunner, ctx: TestContext) -> None:
    group = "Báo cáo & Xuất CSV"
    tag = ctx.run_id[:5].upper()

    def tc_043() -> None:
        mgr_tok = ctx.ensure_demo_tokens()["manager"]
        csh_tok = ctx.ensure_demo_tokens()["cashier"]
        today = vn_today_str()

        # Engineer 4 extreme items to deterministically hit ALL 4 quadrants
        ing = create_qa_ingredient(ctx, "ME", current_stock=500.0, weighted_avg_cost=10_000.0)
        cat = create_qa_category(ctx, "MenuEng")
        p_star = create_qa_product(ctx, cat["id"], "MESTAR", name=f"Star {tag}", base_price=100_000)
        p_plow = create_qa_product(ctx, cat["id"], "MEPLOW", name=f"Plowhorse {tag}", base_price=15_000)
        p_puzz = create_qa_product(ctx, cat["id"], "MEPUZZ", name=f"Puzzle {tag}", base_price=100_000)
        p_dog = create_qa_product(ctx, cat["id"], "MEDOG", name=f"Dog {tag}", base_price=15_000)

        for p in (p_star, p_plow, p_puzz, p_dog):
            set_qa_recipe(ctx, p["id"], [{"ingredient_id": ing["id"], "quantity_required": 1.0}])

        # Star: qty 100, margin 90k | Plowhorse: qty 100, margin 5k
        # Puzzle: qty 1, margin 90k | Dog: qty 1, margin 5k
        total_due = 100 * 100_000 + 100 * 15_000 + 1 * 100_000 + 1 * 15_000
        ord_r = ctx.client.request(
            "POST",
            "/api/orders",
            token=csh_tok,
            json_body={
                "channel": "dine_in",
                "items": [
                    {"product_id": p_star["id"], "quantity": 100},
                    {"product_id": p_plow["id"], "quantity": 100},
                    {"product_id": p_puzz["id"], "quantity": 1},
                    {"product_id": p_dog["id"], "quantity": 1},
                ],
                "payments": [{"method": "cash", "amount": total_due}],
            },
        )
        assert_status(ord_r, 201, "create Menu Engineering order")

        me_r = ctx.client.request("GET", "/api/reports/menu-engineering", token=mgr_tok, query={"from": today, "to": today})
        assert_status(me_r, 200, "GET menu-engineering")
        me = me_r.json_body
        items = me["items"]
        by_id = {it["product_id"]: it for it in items}

        assert_eq(by_id[p_star["id"]]["quadrant"], "star", "Star item sai nhóm")
        assert_eq(by_id[p_plow["id"]]["quadrant"], "plowhorse", "Plowhorse item sai nhóm")
        assert_eq(by_id[p_puzz["id"]]["quadrant"], "puzzle", "Puzzle item sai nhóm")
        assert_eq(by_id[p_dog["id"]]["quadrant"], "dog", "Dog item sai nhóm")

        # Verify threshold & quadrant counts across every single returned item
        q_counts = {"star": 0, "plowhorse": 0, "puzzle": 0, "dog": 0}
        avg_q = me["avg_quantity_threshold"]
        avg_m = me["avg_unit_margin_threshold"]
        for it in items:
            assert_eq(it["gross_profit"], it["revenue"] - it["total_cogs"], f"{it['product_name']} gross_profit")
            assert_eq(it["unit_margin"], it["avg_unit_price"] - it["avg_unit_cost"], f"{it['product_name']} unit_margin")
            hp = it["quantity_sold"] >= avg_q
            hm = it["unit_margin"] >= avg_m
            expected_q = {(True, True): "star", (True, False): "plowhorse", (False, True): "puzzle", (False, False): "dog"}[(hp, hm)]
            assert_eq(it["quadrant"], expected_q, f"{it['product_name']} quadrant khớp công thức")
            q_counts[expected_q] += 1
        assert_eq(me["stars_count"], q_counts["star"], "stars_count")
        assert_eq(me["plowhorses_count"], q_counts["plowhorse"], "plowhorses_count")
        assert_eq(me["puzzles_count"], q_counts["puzzle"], "puzzles_count")
        assert_eq(me["dogs_count"], q_counts["dog"], "dogs_count")
        assert_eq(sum(it["revenue"] for it in items), me["total_revenue"], "total_revenue")
        assert_eq(sum(it["quantity_sold"] for it in items), me["total_quantity_sold"], "total_quantity_sold")

    def tc_044() -> None:
        mgr_tok = ctx.ensure_demo_tokens()["manager"]
        today = vn_today_str()
        vn_hour = vn_now().hour
        r = ctx.client.request("GET", "/api/reports/hourly-sales", token=mgr_tok, query={"from": today, "to": today})
        assert_status(r, 200, "GET hourly-sales")
        hs = r.json_body
        hours = hs["hours"]
        assert_eq(len(hours), 24, "hourly-sales phải đủ 24 khung giờ 00..23")
        for idx, pt in enumerate(hours):
            assert_eq(pt["hour"], idx, f"hour[{idx}]")
            assert_eq(pt["label"], f"{idx:02d}:00", f"label[{idx}]")
        assert_eq(sum(pt["order_count"] for pt in hours), hs["total_orders"], "Σ order_count == total_orders")
        assert_eq(sum(pt["revenue"] for pt in hours), hs["total_revenue"], "Σ revenue == total_revenue")
        assert_true(hs["total_orders"] >= 1, "Phải có >= 1 đơn hôm nay")
        assert_true(hours[vn_hour]["order_count"] >= 1, f"Giờ VN hiện tại {vn_hour:02d}:00 phải ghi nhận đơn")
        max_rev = max(pt["revenue"] for pt in hours)
        peak = hs["peak_hour"]
        assert_true(peak is not None and hours[peak]["revenue"] == max_rev, "peak_hour phải là giờ doanh thu cao nhất")

    def tc_045() -> None:
        mgr_tok = ctx.ensure_demo_tokens()["manager"]
        csh_tok = ctx.ensure_demo_tokens()["cashier"]
        today = vn_today_str()
        cat = create_qa_category(ctx, "StaffPerf")
        prod = create_qa_product(ctx, cat["id"], "PERF", base_price=60_000)

        before = ctx.client.request("GET", "/api/reports/staff-performance", token=mgr_tok, query={"from": today, "to": today}).json_body
        b_map = {it["role"]: it for it in before["items"] if it["role"] == "cashier"}
        b_csh = b_map.get("cashier", {"paid_orders_count": 0, "total_revenue": 0, "cancelled_orders_count": 0, "refunded_orders_count": 0, "refunded_amount": 0})

        # 1 paid (60k) + 1 open->cancelled + 1 paid->refunded (60k) by cashier
        assert_status(
            ctx.client.request(
                "POST",
                "/api/orders",
                token=csh_tok,
                json_body={"channel": "take_away", "items": [{"product_id": prod["id"], "quantity": 1}], "payments": [{"method": "cash", "amount": 60_000}]},
            ),
            201,
            "cashier paid order",
        )
        open_r = ctx.client.request(
            "POST",
            "/api/orders",
            token=csh_tok,
            json_body={"channel": "take_away", "items": [{"product_id": prod["id"], "quantity": 1}]},
        )
        assert_status(open_r, 201, "cashier open order to cancel")
        assert_status(
            ctx.client.request("POST", f"/api/orders/{open_r.json_body['id']}/cancel", token=csh_tok, json_body={"reason": "QA5 cancel"}),
            200,
            "cancel order",
        )
        ref_r = ctx.client.request(
            "POST",
            "/api/orders",
            token=csh_tok,
            json_body={"channel": "take_away", "items": [{"product_id": prod["id"], "quantity": 1}], "payments": [{"method": "cash", "amount": 60_000}]},
        )
        assert_status(ref_r, 201, "cashier order to refund")
        assert_status(
            ctx.client.request("POST", f"/api/orders/{ref_r.json_body['id']}/refund", token=mgr_tok, json_body={"reason": "QA5 refund"}),
            200,
            "manager refund order",
        )

        after = ctx.client.request("GET", "/api/reports/staff-performance", token=mgr_tok, query={"from": today, "to": today}).json_body
        a_csh = next((it for it in after["items"] if it["role"] == "cashier"), None)
        assert_true(a_csh is not None, "Phải có dòng cashier trong staff-performance")
        assert_eq(a_csh["paid_orders_count"] - b_csh["paid_orders_count"], 1, "cashier paid_orders_count +1")
        assert_eq(a_csh["total_revenue"] - b_csh["total_revenue"], 60_000, "cashier total_revenue +60k")
        assert_eq(a_csh["cancelled_orders_count"] - b_csh["cancelled_orders_count"], 1, "cashier cancelled_orders_count +1")
        assert_true(
            a_csh["avg_order_value"] == round(a_csh["total_revenue"] / a_csh["paid_orders_count"])
            or abs(a_csh["avg_order_value"] - (a_csh["total_revenue"] / a_csh["paid_orders_count"])) <= 1,
            "AOV khớp total_revenue / paid_orders_count",
        )
        # Refunded count credited to manager (cancelled_by)
        mgr_refunded_total = sum(it["refunded_orders_count"] for it in after["items"])
        b_ref_total = sum(it["refunded_orders_count"] for it in before["items"])
        assert_eq(mgr_refunded_total - b_ref_total, 1, "tổng refunded_orders_count +1")

    def tc_046() -> None:
        mgr_tok = ctx.ensure_demo_tokens()["manager"]
        today = vn_today_str()
        for rep in ALL_CSV_REPORTS:
            st, headers, raw = http_get_raw(
                ctx.client,
                "/api/reports/export.csv",
                token=mgr_tok,
                query={"report": rep, "from": today, "to": today},
            )
            assert_eq(st, 200, f"export.csv?report={rep}")
            ct = headers.get("content-type", "")
            assert_true("text/csv" in ct.lower() and "utf-8" in ct.lower(), f"{rep} Content-Type sai: {ct}")
            cd = headers.get("content-disposition", "")
            assert_true("attachment" in cd.lower() and ".csv" in cd.lower(), f"{rep} Content-Disposition sai: {cd}")
            rows = _parse_csv_bom(raw)
            assert_true(len(rows) >= 1, f"{rep} CSV phải có header")
            expected_cols = len(rows[0])
            for idx, row in enumerate(rows):
                assert_eq(len(row), expected_cols, f"{rep} CSV row {idx} lệch số cột RFC 4180")

    def tc_047() -> None:
        mgr_tok = ctx.ensure_demo_tokens()["manager"]
        today = vn_today_str()
        pnl = ctx.client.request("GET", "/api/finance/pnl", token=mgr_tok, query={"from": today, "to": today}).json_body
        _, _, raw_pnl = http_get_raw(ctx.client, "/api/reports/export.csv", token=mgr_tok, query={"report": "pnl", "from": today, "to": today})
        rows_pnl = _parse_csv_bom(raw_pnl)
        pnl_kv = {r[0]: r[1] for r in rows_pnl[1:]}
        assert_eq(pnl_kv.get("Doanh thu gộp (Gross Sales)"), str(pnl["gross_sales"]), "CSV pnl gross_sales khớp")
        assert_eq(pnl_kv.get("Doanh thu thuần (Net Revenue)"), str(pnl["net_revenue"]), "CSV pnl net_revenue khớp")
        assert_eq(pnl_kv.get("Lợi nhuận ròng (Net Profit)"), str(pnl["net_profit"]), "CSV pnl net_profit khớp")
        assert_eq(pnl_kv.get("Điểm hòa vốn kỳ (Break-even Revenue)"), str(pnl["break_even_revenue"]), "CSV pnl break_even khớp")

        me = ctx.client.request("GET", "/api/reports/menu-engineering", token=mgr_tok, query={"from": today, "to": today}).json_body
        _, _, raw_me = http_get_raw(ctx.client, "/api/reports/export.csv", token=mgr_tok, query={"report": "menu_engineering", "from": today, "to": today})
        rows_me = _parse_csv_bom(raw_me)
        assert_eq(len(rows_me) - 1, len(me["items"]), "CSV menu_engineering số dòng khớp JSON")

    def tc_048() -> None:
        mgr_tok = ctx.ensure_demo_tokens()["manager"]
        today = vn_today_str()
        expected_cols = {
            "orders": 12,
            "cash_ledger": 10,
            "payables": 7,
            "payroll": 11,
        }
        for rep, col_cnt in expected_cols.items():
            st, _, raw = http_get_raw(ctx.client, "/api/reports/export.csv", token=mgr_tok, query={"report": rep, "from": today, "to": today})
            assert_eq(st, 200, f"CSV {rep}")
            rows = _parse_csv_bom(raw)
            assert_eq(len(rows[0]), col_cnt, f"CSV {rep} số cột header sai")
            if rep in ("orders", "cash_ledger", "payroll"):
                assert_true(len(rows) >= 2, f"CSV {rep} phải có dữ liệu thực tế")

    def tc_049() -> None:
        mgr_tok = ctx.ensure_demo_tokens()["manager"]
        csh_tok = ctx.ensure_demo_tokens()["cashier"]
        today = vn_today_str()

        cat = create_qa_category(ctx, "CsvInj")
        # Create products whose names trigger formula injection & RFC 4180 quoting
        danger_names = [
            f"=SUM(1+1)-{tag}",
            f"+CMD|' /C calc'!A0-{tag}",
            f"@evil-{tag}",
            f"-cmd-{tag}",
        ]
        quoted_name = f'Cà phê, "Đặc biệt" {tag}'
        prods = []
        for idx, nm in enumerate(danger_names + [quoted_name]):
            prods.append(create_qa_product(ctx, cat["id"], f"INJ{idx}", name=nm, base_price=10_000))

        ord_r = ctx.client.request(
            "POST",
            "/api/orders",
            token=csh_tok,
            json_body={
                "channel": "take_away",
                "items": [{"product_id": p["id"], "quantity": 1} for p in prods],
                "payments": [{"method": "cash", "amount": 10_000 * len(prods)}],
            },
        )
        assert_status(ord_r, 201, "create order with formula-injection product names")

        st, _, raw_me = http_get_raw(ctx.client, "/api/reports/export.csv", token=mgr_tok, query={"report": "menu_engineering", "from": today, "to": today})
        assert_eq(st, 200, "export menu_engineering for CSV injection")
        rows = _parse_csv_bom(raw_me)
        exported_names = {r[0] for r in rows[1:]}
        for nm in danger_names:
            assert_true(f"'{nm}" in exported_names, f"CSV phải trung hòa formula injection cho {nm!r}")
            assert_true(nm not in exported_names, f"CSV không được xuất nguyên văn {nm!r}")
        assert_true(quoted_name in exported_names, f"RFC 4180 phải bảo toàn dấu phẩy/ngoặc kép cho {quoted_name!r}")

        # Negative numeric values (e.g. -manual_discounts in P&L CSV) MUST NOT be prefixed with '
        _, _, raw_pnl = http_get_raw(ctx.client, "/api/reports/export.csv", token=mgr_tok, query={"report": "pnl", "from": today, "to": today})
        rows_pnl = _parse_csv_bom(raw_pnl)
        pnl_kv = {r[0]: r[1] for r in rows_pnl[1:]}
        cogs_val = pnl_kv.get("Tổng giá vốn (Total COGS)", "")
        assert_true(cogs_val.startswith("-") and not cogs_val.startswith("'-"), f"Số âm hợp lệ không được thêm dấu ': {cogs_val!r}")

    def tc_050() -> None:
        mgr_tok = ctx.ensure_demo_tokens()["manager"]
        for query in (
            {"report": "unknown"},
            {"report": ""},
            {},
            {"report": "pnl", "from": "2026-99-99"},
        ):
            st, _, _ = http_get_raw(ctx.client, "/api/reports/export.csv", token=mgr_tok, query=query)
            assert_eq(st, 400, f"export.csv invalid query {query} phải 400")

    def tc_051() -> None:
        # Ensure cashier/barista rejected on all report queries even with custom date ranges
        today = vn_today_str()
        for role in ("cashier", "barista"):
            tok = ctx.ensure_demo_tokens()[role]
            for rep in ALL_CSV_REPORTS:
                st, _, _ = http_get_raw(
                    ctx.client,
                    "/api/reports/export.csv",
                    token=tok,
                    query={"report": rep, "from": today, "to": today},
                )
                assert_eq(st, 403, f"{role} export.csv?report={rep} phải 403")

    runner.run("TC-P5-043", group, "Menu Engineering: phân loại đủ 4 nhóm star/plowhorse/puzzle/dog", tc_043)
    runner.run("TC-P5-044", group, "Hourly Sales: đủ 24 khung giờ VN (00:00..23:00) & peak_hour", tc_044)
    runner.run("TC-P5-045", group, "Staff Performance: đơn bán, doanh thu, AOV, hủy & hoàn tiền", tc_045)
    runner.run("TC-P5-046", group, "Xuất CSV đủ 6 loại: UTF-8 BOM, Content-Type & chuẩn RFC 4180", tc_046)
    runner.run("TC-P5-047", group, "Đối soát số liệu CSV pnl & menu_engineering với JSON API", tc_047)
    runner.run("TC-P5-048", group, "Kiểm tra số cột & dữ liệu CSV orders, cash_ledger, payables, payroll", tc_048)
    runner.run("TC-P5-049", group, "Chống CSV formula injection (=,+,-,@) & giữ nguyên số âm/RFC 4180", tc_049)
    runner.run("TC-P5-050", group, "export.csv từ chối report=unknown/rỗng/ngày lỗi -> 400", tc_050)
    runner.run("TC-P5-051", group, "RBAC export.csv cả 6 loại: cashier/barista -> 403", tc_051)
