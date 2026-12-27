"""TC-P5-030..042: Expense categories, expenses CRUD, prepaid amortization, P&L math & break-even."""

from __future__ import annotations

import math
import re
from datetime import date, timedelta

from common import (
    TestContext,
    TestRunner,
    adjust_qa_points,
    allocate_expense_to_range,
    assert_eq,
    assert_status,
    assert_true,
    cleanup_expense_if_exists,
    create_qa_category,
    create_qa_customer,
    create_qa_ingredient,
    create_qa_product,
    create_qa_promotion,
    get_expense_categories_map,
    get_fund_accounts_map,
    get_store_settings,
    make_unique_phone,
    restore_store_settings,
    round_pct_1dp,
    set_qa_recipe,
    vn_today_str,
)


def _rust_round(value: float) -> int:
    if value >= 0:
        return int(math.floor(value + 0.5))
    return -int(math.floor(-value + 0.5))


def run(runner: TestRunner, ctx: TestContext) -> None:
    group = "Chi phí & Báo cáo P&L"
    tag = ctx.run_id[:5].upper()
    seed_base = (abs(hash(ctx.run_id)) % 5000000) + 4100000

    def tc_030() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        cats = get_expense_categories_map(ctx)
        assert_true(len(cats) >= 8, "Phải có >= 8 danh mục chi phí")

        custom_code = f"qa5m_{tag.lower()}"
        resp = ctx.client.request(
            "POST",
            "/api/finance/expense-categories",
            token=tok,
            json_body={"code": f"  {custom_code}  ", "name": f"Bản quyền nhạc {tag}", "cost_type": "fixed", "sort_order": 99},
        )
        assert_status(resp, 201, "create custom expense category")
        assert_eq(resp.json_body["code"], custom_code.upper(), "code phải tự UPPERCASE & trim")

        # Duplicate -> 409
        assert_status(
            ctx.client.request(
                "POST",
                "/api/finance/expense-categories",
                token=tok,
                json_body={"code": custom_code.upper(), "name": "Dup", "cost_type": "fixed"},
            ),
            409,
            "trùng mã danh mục chi phí phải 409",
        )
        # Validations -> 400
        for body, desc in (
            ({"code": "", "name": "X", "cost_type": "fixed"}, "code rỗng"),
            ({"code": "EMPTYNAME", "name": "   ", "cost_type": "fixed"}, "name rỗng"),
            ({"code": "BADTYPE", "name": "X", "cost_type": "other"}, "cost_type sai"),
        ):
            assert_status(
                ctx.client.request("POST", "/api/finance/expense-categories", token=tok, json_body=body),
                400,
                f"category validation: {desc}",
            )

    def tc_031() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        rent_id = get_expense_categories_map(ctx)["RENT"]["id"]
        today = vn_today_str()
        bad_payloads = [
            ({"category_id": rent_id, "title": "   ", "amount": 1000, "expense_date": today}, "title rỗng"),
            ({"category_id": rent_id, "title": "Zero", "amount": 0, "expense_date": today}, "amount=0"),
            ({"category_id": rent_id, "title": "Neg", "amount": -500, "expense_date": today}, "amount âm"),
            ({"category_id": rent_id, "title": "BadDate", "amount": 1000, "expense_date": "2026-13-45"}, "expense_date sai"),
            ({"category_id": rent_id, "title": "BadAmort", "amount": 1000, "expense_date": today, "amortize_months": 0}, "amortize_months < 1"),
            ({"category_id": rent_id, "title": "BadDay0", "amount": 1000, "expense_date": today, "recurrence_day": 0}, "recurrence_day=0"),
            ({"category_id": rent_id, "title": "BadDay29", "amount": 1000, "expense_date": today, "recurrence_day": 29}, "recurrence_day=29"),
            ({"category_id": rent_id, "title": "BadDayNeg", "amount": 1000, "expense_date": today, "recurrence_day": -1}, "recurrence_day âm"),
            ({"category_id": "missing-cat", "title": "NoCat", "amount": 1000, "expense_date": today}, "category lạ"),
            ({"category_id": rent_id, "fund_account_id": "missing-fund", "title": "NoFund", "amount": 1000, "expense_date": today}, "fund lạ"),
            ({"category_id": rent_id, "title": "BadCT", "amount": 1000, "expense_date": today, "cost_type": "capex"}, "cost_type sai"),
        ]
        for body, desc in bad_payloads:
            assert_status(
                ctx.client.request("POST", "/api/finance/expenses", token=tok, json_body=body),
                400,
                f"create expense validation: {desc}",
            )

    state_exp: dict = {}

    def tc_032() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        cats = get_expense_categories_map(ctx)
        funds_before = get_fund_accounts_map(ctx)
        bank = funds_before["BANK_ACCOUNT"]
        today = vn_today_str()

        r = ctx.client.request(
            "POST",
            "/api/finance/expenses",
            token=tok,
            json_body={
                "category_id": cats["RENT"]["id"],
                "fund_account_id": bank["id"],
                "title": f"Thuê mặt bằng đặc thù {tag}",
                "amount": 150_000,
                "expense_date": today,
                "is_recurring": True,
                "recurrence_day": 5,
                "amortize_months": 1,
                "note": "Test trừ quỹ",
            },
        )
        assert_status(r, 201, "create expense with fund")
        exp = r.json_body
        state_exp["id"] = exp["id"]
        state_exp["bank_before"] = bank["current_balance"]
        assert_true(
            bool(re.match(r"^CP-\d{8}-\d{4}$", exp["expense_code"])),
            f"expense_code sai định dạng CP-YYYYMMDD-0001: {exp['expense_code']}",
        )
        assert_eq(exp["cost_type"], "fixed", "cost_type phải kế thừa từ danh mục RENT")
        assert_eq(exp["fund_account_id"], bank["id"], "fund_account_id phải khớp")

        funds_after = get_fund_accounts_map(ctx)
        assert_eq(
            funds_after["BANK_ACCOUNT"]["current_balance"],
            bank["current_balance"] - 150_000,
            "tạo phiếu chi có fund_account_id phải trừ quỹ ngay",
        )

    def tc_033() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        r_search = ctx.client.request(
            "GET",
            "/api/finance/expenses",
            token=tok,
            query={"cost_type": "fixed", "search": "mặt bằng đặc thù"},
        )
        assert_status(r_search, 200, "list expenses unicode search")
        body = r_search.json_body
        assert_true(body["total"] >= 1, "Phải tìm thấy phiếu chi Unicode tiếng Việt")
        assert_eq(body["fixed_total"] + body["variable_total"], body["total_amount"], "fixed + variable == total_amount")
        assert_true(all(it["cost_type"] == "fixed" for it in body["items"]), "Filter cost_type=fixed sai")
        assert_status(
            ctx.client.request("GET", "/api/finance/expenses", token=tok, query={"cost_type": "bogus"}),
            400,
            "cost_type filter sai phải 400",
        )

    def tc_034() -> None:
        assert_true(bool(state_exp.get("id")), "Cần phiếu chi từ TC-P5-032")
        tok = ctx.ensure_demo_tokens()["admin"]
        eid = state_exp["id"]
        funds_before = get_fund_accounts_map(ctx)
        main_cash = funds_before["MAIN_CASH"]
        bank_before = funds_before["BANK_ACCOUNT"]["current_balance"]

        # Switch fund_account_id BANK_ACCOUNT -> MAIN_CASH and change amount 150k -> 200k
        r_upd = ctx.client.request(
            "PUT",
            f"/api/finance/expenses/{eid}",
            token=tok,
            json_body={
                "fund_account_id": main_cash["id"],
                "amount": 200_000,
                "clear_recurrence_day": True,
            },
        )
        assert_status(r_upd, 200, "update expense fund + amount")
        assert_eq(r_upd.json_body["amount"], 200_000, "amount cập nhật")
        assert_true(r_upd.json_body["recurrence_day"] is None, "clear_recurrence_day phải xóa ngày định kỳ")

        funds_mid = get_fund_accounts_map(ctx)
        assert_eq(
            funds_mid["BANK_ACCOUNT"]["current_balance"],
            bank_before + 150_000,
            "sửa đổi quỹ phải hoàn 150k về BANK_ACCOUNT",
        )
        assert_eq(
            funds_mid["MAIN_CASH"]["current_balance"],
            main_cash["current_balance"] - 200_000,
            "sửa đổi quỹ phải trừ 200k khỏi MAIN_CASH",
        )

        # clear_fund_account = true refunds MAIN_CASH back
        r_clr = ctx.client.request(
            "PATCH",
            f"/api/finance/expenses/{eid}",
            token=tok,
            json_body={"clear_fund_account": True},
        )
        assert_status(r_clr, 200, "clear_fund_account")
        assert_true(r_clr.json_body["fund_account_id"] is None, "fund_account_id phải thành null")
        funds_end = get_fund_accounts_map(ctx)
        assert_eq(
            funds_end["MAIN_CASH"]["current_balance"],
            main_cash["current_balance"],
            "clear_fund_account phải hoàn lại 200k vào MAIN_CASH",
        )
        assert_status(
            ctx.client.request("PUT", "/api/finance/expenses/missing-exp", token=tok, json_body={"title": "x"}),
            404,
            "PUT expense lạ phải 404",
        )

    def tc_035() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        cats = get_expense_categories_map(ctx)
        funds_before = get_fund_accounts_map(ctx)
        bank_id = funds_before["BANK_ACCOUNT"]["id"]
        bank_bal = funds_before["BANK_ACCOUNT"]["current_balance"]
        today = vn_today_str()

        # Delete expense linked to fund -> refunds
        r_del_prep = ctx.client.request(
            "POST",
            "/api/finance/expenses",
            token=tok,
            json_body={
                "category_id": cats["MARKETING"]["id"],
                "fund_account_id": bank_id,
                "title": f"Chi phí xóa hoàn quỹ {tag}",
                "amount": 120_000,
                "expense_date": today,
            },
        )
        assert_status(r_del_prep, 201, "create exp to delete")
        eid = r_del_prep.json_body["id"]
        assert_eq(
            get_fund_accounts_map(ctx)["BANK_ACCOUNT"]["current_balance"],
            bank_bal - 120_000,
            "đã trừ 120k trước khi xóa",
        )
        r_del = ctx.client.request("DELETE", f"/api/finance/expenses/{eid}", token=tok)
        assert_status(r_del, 200, "DELETE expense")
        assert_eq(
            get_fund_accounts_map(ctx)["BANK_ACCOUNT"]["current_balance"],
            bank_bal,
            "xóa phiếu chi có gắn quỹ phải hoàn lại đúng 120k",
        )

        # Clean up TC-P5-032's unlinked expense as well -> no fund movement
        if state_exp.get("id"):
            r_del2 = ctx.client.request("DELETE", f"/api/finance/expenses/{state_exp['id']}", token=tok)
            assert_status(r_del2, 200, "DELETE unlinked expense")
            assert_eq(
                get_fund_accounts_map(ctx)["BANK_ACCOUNT"]["current_balance"],
                bank_bal,
                "xóa phiếu chi không gắn quỹ không đổi số dư",
            )
            state_exp["id"] = None

        assert_status(
            ctx.client.request("DELETE", "/api/finance/expenses/missing-exp", token=tok),
            404,
            "DELETE expense lạ phải 404",
        )

    def tc_036() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        cats = get_expense_categories_map(ctx)
        created_ids: list[str] = []
        try:
            # 90,000,000 VND / 3 months starting 2028-03-01 (isolated future quarter)
            r1 = ctx.client.request(
                "POST",
                "/api/finance/expenses",
                token=tok,
                json_body={
                    "category_id": cats["RENT"]["id"],
                    "title": f"Thuê MB Q1 2028 trả trước {tag}",
                    "amount": 90_000_000,
                    "expense_date": "2028-03-15",
                    "amortize_months": 3,
                },
            )
            assert_status(r1, 201, "create 90M 3-month amortized expense")
            created_ids.append(r1.json_body["id"])

            # Calendar-month-aligned: Mar, Apr, May 2028 each get 30,000,000
            for label, f_dt, t_dt, exp_val in (
                ("Mar 2028", "2028-03-01", "2028-03-31", 30_000_000),
                ("Apr 2028", "2028-04-01", "2028-04-30", 30_000_000),
                ("May 2028", "2028-05-01", "2028-05-31", 30_000_000),
                ("Jun 2028", "2028-06-01", "2028-06-30", 0),
                ("Full Q", "2028-03-01", "2028-05-31", 90_000_000),
            ):
                p = ctx.client.request("GET", "/api/finance/pnl", token=tok, query={"from": f_dt, "to": t_dt})
                assert_status(p, 200, f"PnL {label}")
                body = p.json_body
                assert_eq(body["fixed_expenses"], exp_val, f"{label} fixed_expenses sai")
                assert_eq(
                    sum(pt["opex"] for pt in body["daily_series"]),
                    body["total_opex"],
                    f"{label} Σ daily_series.opex phải == total_opex",
                )

            # Partial-month proration check (first 10 days of March 2028)
            part = ctx.client.request("GET", "/api/finance/pnl", token=tok, query={"from": "2028-03-01", "to": "2028-03-10"})
            assert_status(part, 200, "PnL partial month")
            expected_part = allocate_expense_to_range(
                date(2028, 3, 15), 90_000_000, 3, date(2028, 3, 1), date(2028, 3, 10)
            )
            assert_eq(part.json_body["fixed_expenses"], expected_part, "phân bổ theo ngày giao nhau tháng 3 sai")
            assert_eq(
                sum(pt["opex"] for pt in part.json_body["daily_series"]),
                part.json_body["total_opex"],
                "partial month Σ daily_series.opex == total_opex",
            )

            # Remainder test: 10,000,000 / 3 -> 3,333,334 + 3,333,333 + 3,333,333
            r2 = ctx.client.request(
                "POST",
                "/api/finance/expenses",
                token=tok,
                json_body={
                    "category_id": cats["INTERNET_SOFTWARE"]["id"],
                    "title": f"Phần mềm chia lẻ 3 tháng {tag}",
                    "amount": 10_000_000,
                    "expense_date": "2028-09-01",
                    "amortize_months": 3,
                },
            )
            assert_status(r2, 201, "create 10M 3-month expense")
            created_ids.append(r2.json_body["id"])
            for f_dt, t_dt, exp_val in (
                ("2028-09-01", "2028-09-30", 3_333_334),
                ("2028-10-01", "2028-10-31", 3_333_333),
                ("2028-11-01", "2028-11-30", 3_333_333),
                ("2028-09-01", "2028-11-30", 10_000_000),
            ):
                p = ctx.client.request("GET", "/api/finance/pnl", token=tok, query={"from": f_dt, "to": t_dt})
                assert_status(p, 200, f"PnL remainder {f_dt}")
                assert_eq(p.json_body["fixed_expenses"], exp_val, f"chia phần dư {f_dt} sai")
        finally:
            for eid in created_ids:
                cleanup_expense_if_exists(ctx, eid)

    def tc_037() -> None:
        orig_settings = get_store_settings(ctx)
        adm_tok = ctx.ensure_demo_tokens()["admin"]
        csh_tok = ctx.ensure_demo_tokens()["cashier"]
        mgr_tok = ctx.ensure_demo_tokens()["manager"]
        today = vn_today_str()
        try:
            # Temporarily enable VAT 10% to prove vat_collected is tracked separately from net_revenue
            upd_s = ctx.client.request(
                "PUT",
                "/api/settings",
                token=adm_tok,
                json_body={
                    "store_name": orig_settings["store_name"],
                    "address": orig_settings["address"],
                    "phone": orig_settings["phone"],
                    "bank_bin": orig_settings["bank_bin"],
                    "bank_account_no": orig_settings["bank_account_no"],
                    "bank_account_name": orig_settings["bank_account_name"],
                    "vat_percent": 10,
                    "receipt_paper_width": orig_settings["receipt_paper_width"],
                    "receipt_footer": orig_settings["receipt_footer"],
                    "timezone": orig_settings["timezone"],
                    "loyalty_earn_vnd_per_point": 10_000,
                    "loyalty_redeem_vnd_per_point": 1_000,
                    "loyalty_silver_threshold": 2_000_000,
                    "loyalty_gold_threshold": 5_000_000,
                },
            )
            assert_status(upd_s, 200, "set vat_percent=10 for PnL")

            cat = create_qa_category(ctx, "PnLRev")
            prod = create_qa_product(ctx, cat["id"], "PNLREV", base_price=100_000)
            cust = create_qa_customer(ctx, make_unique_phone(seed_base + 1), f"PnL Cust {tag}")
            adjust_qa_points(ctx, cust["id"], 20, "QA5 PnL seed points")
            promo = create_qa_promotion(
                ctx, name=f"PnL Voucher {tag}", code=f"PNL{tag}", discount_type="fixed", discount_value=10_000
            )

            before = ctx.client.request("GET", "/api/finance/pnl", token=mgr_tok, query={"from": today, "to": today}).json_body

            # subtotal=200k, manual=20k, promo=10k, points=10k (10 pts), taxable=160k, vat=16k, total=176k
            ord_r = ctx.client.request(
                "POST",
                "/api/orders",
                token=csh_tok,
                json_body={
                    "channel": "dine_in",
                    "customer_id": cust["id"],
                    "items": [{"product_id": prod["id"], "quantity": 2}],
                    "discount_type": "fixed",
                    "discount_value": 20_000,
                    "promotion_code": promo["code"],
                    "points_to_redeem": 10,
                    "payments": [{"method": "cash", "amount": 176_000}],
                },
            )
            assert_status(ord_r, 201, "create PnL 3-discount order")

            # Also create + refund a 100k order (+10% VAT = 110k)
            ref_ord = ctx.client.request(
                "POST",
                "/api/orders",
                token=csh_tok,
                json_body={
                    "channel": "take_away",
                    "items": [{"product_id": prod["id"], "quantity": 1}],
                    "payments": [{"method": "cash", "amount": 110_000}],
                },
            )
            assert_status(ref_ord, 201, "create order to refund for PnL")
            assert_status(
                ctx.client.request(
                    "POST",
                    f"/api/orders/{ref_ord.json_body['id']}/refund",
                    token=mgr_tok,
                    json_body={"reason": "QA5 PnL refund"},
                ),
                200,
                "refund order for PnL",
            )

            after = ctx.client.request("GET", "/api/finance/pnl", token=mgr_tok, query={"from": today, "to": today}).json_body
            assert_eq(after["paid_orders_count"] - before["paid_orders_count"], 1, "paid_orders_count +1")
            assert_eq(after["gross_sales"] - before["gross_sales"], 200_000, "gross_sales +200k")
            assert_eq(after["manual_discounts"] - before["manual_discounts"], 20_000, "manual_discounts +20k")
            assert_eq(after["promotion_discounts"] - before["promotion_discounts"], 10_000, "promotion_discounts +10k")
            assert_eq(after["points_discounts"] - before["points_discounts"], 10_000, "points_discounts +10k")
            assert_eq(after["total_discounts"] - before["total_discounts"], 40_000, "total_discounts +40k")
            assert_eq(after["net_revenue"] - before["net_revenue"], 160_000, "net_revenue +160k (không gồm VAT)")
            assert_eq(after["vat_collected"] - before["vat_collected"], 16_000, "vat_collected +16k")
            assert_eq(after["refunded_orders_count"] - before["refunded_orders_count"], 1, "refunded_orders_count +1")
            assert_eq(after["refunded_amount"] - before["refunded_amount"], 110_000, "refunded_amount +110k")
        finally:
            restore_store_settings(ctx, orig_settings)

    pnl_ing_state: dict = {}

    def tc_038() -> None:
        mgr_tok = ctx.ensure_demo_tokens()["manager"]
        csh_tok = ctx.ensure_demo_tokens()["cashier"]
        today = vn_today_str()
        ing = create_qa_ingredient(ctx, "COGS", current_stock=100.0, weighted_avg_cost=10_000.0)
        pnl_ing_state["ing"] = ing
        cat = create_qa_category(ctx, "PnLCogs")
        prod = create_qa_product(ctx, cat["id"], "PNLCOGS", base_price=50_000)
        set_qa_recipe(ctx, prod["id"], [{"ingredient_id": ing["id"], "quantity_required": 2.0}])

        before = ctx.client.request("GET", "/api/finance/pnl", token=mgr_tok, query={"from": today, "to": today}).json_body
        # Sell 3 units -> revenue 150k, COGS snapshot = 3 * 2 * 10k = 60k
        ord_r = ctx.client.request(
            "POST",
            "/api/orders",
            token=csh_tok,
            json_body={
                "channel": "take_away",
                "items": [{"product_id": prod["id"], "quantity": 3}],
                "payments": [{"method": "cash", "amount": 150_000}],
            },
        )
        assert_status(ord_r, 201, "sell BOM product for PnL COGS")
        after = ctx.client.request("GET", "/api/finance/pnl", token=mgr_tok, query={"from": today, "to": today}).json_body
        assert_eq(after["cogs_from_sales"] - before["cogs_from_sales"], 60_000, "cogs_from_sales phải khớp BOM snapshot (+60k)")
        assert_eq(after["total_cogs"] - before["total_cogs"], 60_000, "total_cogs +60k")

    def tc_039() -> None:
        adm_tok = ctx.ensure_demo_tokens()["admin"]
        mgr_tok = ctx.ensure_demo_tokens()["manager"]
        today = vn_today_str()
        ing = pnl_ing_state.get("ing") or create_qa_ingredient(ctx, "WASTE", current_stock=100.0, weighted_avg_cost=10_000.0)
        before = ctx.client.request("GET", "/api/finance/pnl", token=mgr_tok, query={"from": today, "to": today}).json_body

        # Current stock after selling 6 units from tc_038 (or fresh 100)
        cur_ing = ctx.client.request("GET", f"/api/ingredients/{ing['id']}", token=adm_tok).json_body
        stock_now = float(cur_ing["current_stock"])

        # 1) waste_out 1 unit -> 10,000 VND
        w_r = ctx.client.request(
            "POST",
            "/api/inventory/waste",
            token=adm_tok,
            json_body={"ingredient_id": ing["id"], "quantity": 1.0, "reason": "Hao hụt QA5", "waste_type": "spoilage"},
        )
        assert_status(w_r, 201, "create waste_out")
        stock_after_waste = stock_now - 1.0

        # 2) stocktake shortfall (-2 units) -> 20,000 VND
        st_short = ctx.client.request(
            "POST",
            "/api/stocktakes",
            token=adm_tok,
            json_body={
                "note": "Kiểm kho thiếu QA5",
                "items": [{"ingredient_id": ing["id"], "actual_stock": stock_after_waste - 2.0, "note": "Thiếu 2"}],
            },
        )
        assert_status(st_short, 201, "create stocktake shortfall")

        # 3) stocktake surplus (+5 units) -> must NOT count toward inventory_waste_cost!
        st_plus = ctx.client.request(
            "POST",
            "/api/stocktakes",
            token=adm_tok,
            json_body={
                "note": "Kiểm kho dư QA5",
                "items": [{"ingredient_id": ing["id"], "actual_stock": stock_after_waste - 2.0 + 5.0, "note": "Dư 5"}],
            },
        )
        assert_status(st_plus, 201, "create stocktake surplus")

        after = ctx.client.request("GET", "/api/finance/pnl", token=mgr_tok, query={"from": today, "to": today}).json_body
        assert_eq(
            after["inventory_waste_cost"] - before["inventory_waste_cost"],
            30_000,
            "inventory_waste_cost = waste_out (10k) + stocktake âm (20k), bỏ qua surplus (+5)",
        )

    def tc_040() -> None:
        adm_tok = ctx.ensure_demo_tokens()["admin"]
        mgr_tok = ctx.ensure_demo_tokens()["manager"]
        cats = get_expense_categories_map(ctx)
        today = vn_today_str()
        created: list[str] = []
        try:
            r_fix = ctx.client.request(
                "POST",
                "/api/finance/expenses",
                token=adm_tok,
                json_body={"category_id": cats["RENT"]["id"], "title": f"Định phí kiểm toán {tag}", "amount": 100_000, "expense_date": today},
            )
            r_var = ctx.client.request(
                "POST",
                "/api/finance/expenses",
                token=adm_tok,
                json_body={"category_id": cats["UTILITIES"]["id"], "title": f"Biến phí kiểm toán {tag}", "amount": 25_000, "expense_date": today},
            )
            assert_status(r_fix, 201, "fixed exp")
            assert_status(r_var, 201, "variable exp")
            created.extend([r_fix.json_body["id"], r_var.json_body["id"]])

            pnl = ctx.client.request("GET", "/api/finance/pnl", token=mgr_tok, query={"from": today, "to": today}).json_body
            assert_eq(pnl["total_discounts"], pnl["manual_discounts"] + pnl["promotion_discounts"] + pnl["points_discounts"], "total_discounts")
            assert_eq(pnl["net_revenue"], pnl["gross_sales"] - pnl["total_discounts"], "net_revenue")
            assert_eq(pnl["total_cogs"], pnl["cogs_from_sales"] + pnl["inventory_waste_cost"], "total_cogs")
            assert_eq(pnl["gross_profit"], pnl["net_revenue"] - pnl["total_cogs"], "gross_profit")
            exp_gm = round_pct_1dp(pnl["gross_profit"] * 100.0 / pnl["net_revenue"]) if pnl["net_revenue"] > 0 else 0.0
            assert_eq(pnl["gross_margin_percent"], exp_gm, "gross_margin_percent")
            assert_eq(pnl["total_opex"], pnl["fixed_expenses"] + pnl["variable_expenses"], "total_opex")
            assert_eq(
                sum(b["amount"] for b in pnl["expense_breakdown"]),
                pnl["total_opex"],
                "expense_breakdown sum == total_opex",
            )
            assert_eq(pnl["net_profit"], pnl["gross_profit"] - pnl["total_opex"], "net_profit")
            exp_nm = round_pct_1dp(pnl["net_profit"] * 100.0 / pnl["net_revenue"]) if pnl["net_revenue"] > 0 else 0.0
            assert_eq(pnl["net_margin_percent"], exp_nm, "net_margin_percent")
        finally:
            for eid in created:
                cleanup_expense_if_exists(ctx, eid)

    def tc_041() -> None:
        adm_tok = ctx.ensure_demo_tokens()["admin"]
        mgr_tok = ctx.ensure_demo_tokens()["manager"]
        cats = get_expense_categories_map(ctx)
        today = vn_today_str()
        created: list[str] = []
        try:
            # 1) Multi-day period ending today with fixed + variable expenses
            f_dt = (date.fromisoformat(today) - timedelta(days=4)).isoformat()
            r_fix = ctx.client.request(
                "POST",
                "/api/finance/expenses",
                token=adm_tok,
                json_body={"category_id": cats["RENT"]["id"], "title": f"BE fixed {tag}", "amount": 100_000, "expense_date": today},
            )
            r_var = ctx.client.request(
                "POST",
                "/api/finance/expenses",
                token=adm_tok,
                json_body={"category_id": cats["UTILITIES"]["id"], "title": f"BE var {tag}", "amount": 20_000, "expense_date": today},
            )
            created.extend([r_fix.json_body["id"], r_var.json_body["id"]])

            pnl = ctx.client.request("GET", "/api/finance/pnl", token=mgr_tok, query={"from": f_dt, "to": today}).json_body
            assert_eq(pnl["days_count"], 5, "days_count=5")
            cm = pnl["net_revenue"] - pnl["total_cogs"] - pnl["variable_expenses"]
            assert_eq(pnl["contribution_margin"], cm, "contribution_margin")
            cm_raw = (cm / pnl["net_revenue"]) if pnl["net_revenue"] > 0 else 0.0
            assert_eq(pnl["contribution_margin_ratio"], round_pct_1dp(cm_raw * 100.0), "contribution_margin_ratio")
            if cm_raw > 0 and pnl["fixed_expenses"] > 0:
                exp_be = _rust_round(pnl["fixed_expenses"] / cm_raw)
                exp_daily_be = _rust_round(exp_be / pnl["days_count"])
            else:
                exp_be, exp_daily_be = 0, 0
            assert_eq(pnl["break_even_revenue"], exp_be, "break_even_revenue")
            assert_eq(pnl["daily_break_even_revenue"], exp_daily_be, "daily_break_even_revenue")

            # 2) Zero-revenue period with fixed expense -> break_even_revenue == 0 (no div-by-zero)
            r_zero = ctx.client.request(
                "POST",
                "/api/finance/expenses",
                token=adm_tok,
                json_body={"category_id": cats["RENT"]["id"], "title": f"ZeroRev BE {tag}", "amount": 500_000, "expense_date": "2028-08-02"},
            )
            created.append(r_zero.json_body["id"])
            pnl_zero = ctx.client.request("GET", "/api/finance/pnl", token=mgr_tok, query={"from": "2028-08-01", "to": "2028-08-05"}).json_body
            assert_eq(pnl_zero["net_revenue"], 0, "net_revenue=0")
            assert_eq(pnl_zero["break_even_revenue"], 0, "zero revenue không chia cho 0")
            assert_eq(pnl_zero["daily_break_even_revenue"], 0, "daily_break_even_revenue=0")
        finally:
            for eid in created:
                cleanup_expense_if_exists(ctx, eid)

    def tc_042() -> None:
        mgr_tok = ctx.ensure_demo_tokens()["manager"]
        today = vn_today_str()
        f_dt = (date.fromisoformat(today) - timedelta(days=6)).isoformat()
        pnl = ctx.client.request("GET", "/api/finance/pnl", token=mgr_tok, query={"from": f_dt, "to": today}).json_body
        payroll = ctx.client.request("GET", "/api/hr/payroll-summary", token=mgr_tok, query={"from": f_dt, "to": today}).json_body
        assert_eq(pnl["estimated_payroll"], payroll["total_estimated_payroll"], "estimated_payroll khớp payroll-summary")
        assert_eq(pnl["total_opex"], pnl["fixed_expenses"] + pnl["variable_expenses"], "estimated_payroll không cộng trùng vào total_opex")

        series = pnl["daily_series"]
        assert_eq(len(series), pnl["days_count"], "len(daily_series) == days_count")
        assert_eq(sum(p["net_revenue"] for p in series), pnl["net_revenue"], "Σ daily_series.net_revenue")
        assert_eq(sum(p["total_cogs"] for p in series), pnl["total_cogs"], "Σ daily_series.total_cogs")
        assert_eq(sum(p["opex"] for p in series), pnl["total_opex"], "Σ daily_series.opex")
        assert_eq(sum(p["net_profit"] for p in series), pnl["net_profit"], "Σ daily_series.net_profit")

        assert_status(
            ctx.client.request("GET", "/api/finance/pnl", token=mgr_tok, query={"from": "invalid-date"}),
            400,
            "invalid from param phải 400",
        )

    runner.run("TC-P5-030", group, "Danh mục chi phí CRUD, auto-UPPERCASE, trùng 409 & validation", tc_030)
    runner.run("TC-P5-031", group, "Validation tạo phiếu chi (amount<=0, amortize<1, recurrence_day 1..28)", tc_031)
    runner.run("TC-P5-032", group, "Tạo phiếu chi CP-YYYYMMDD-XXXX & trừ quỹ tự động", tc_032)
    runner.run("TC-P5-033", group, "Lọc & tìm kiếm Unicode tiếng Việt danh sách phiếu chi", tc_033)
    runner.run("TC-P5-034", group, "Sửa phiếu chi đổi quỹ/số tiền hoàn quỹ cũ & clear_fund_account", tc_034)
    runner.run("TC-P5-035", group, "Xóa phiếu chi hoàn lại đúng quỹ (expense_refund) & 404", tc_035)
    runner.run("TC-P5-036", group, "Phân bổ chi phí trả trước amortize_months=3 (đều, lẻ dư & partial month)", tc_036)
    runner.run("TC-P5-037", group, "P&L: gross_sales, tách 3 giảm giá, net_revenue, VAT & refund", tc_037)
    runner.run("TC-P5-038", group, "P&L: cogs_from_sales khớp chính xác BOM snapshot Phase 3", tc_038)
    runner.run("TC-P5-039", group, "P&L: inventory_waste_cost = waste_out + stocktake âm (bỏ surplus)", tc_039)
    runner.run("TC-P5-040", group, "P&L: đối soát gross_profit, margin %, opex, breakdown & net_profit", tc_040)
    runner.run("TC-P5-041", group, "P&L: contribution_margin, break_even_revenue & biên zero-revenue", tc_041)
    runner.run("TC-P5-042", group, "P&L: estimated_payroll không cộng trùng & toàn vẹn daily_series", tc_042)
