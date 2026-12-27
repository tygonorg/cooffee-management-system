"""TC-P4-059..068: Loyalty Settings Backward Compatibility, Audit Logs, Secret Scan, Regression & Restart."""

from __future__ import annotations

from common import (
    SkipTest,
    TestContext,
    TestRunner,
    adjust_qa_points,
    assert_eq,
    assert_no_secret_leak_json,
    assert_status,
    assert_true,
    create_qa_customer,
    create_qa_promotion,
    find_audit_logs,
    get_store_settings,
    iter_all_audit_logs,
    make_unique_phone,
    parse_audit_details,
    restore_store_settings,
)


def run(runner: TestRunner, ctx: TestContext) -> None:
    group = "Settings, Audit, Security & Restart"
    tag = ctx.run_id[:5].upper()
    seed_base = (abs(hash(ctx.run_id)) % 6000000) + 3100000

    def tc_059() -> None:
        orig = get_store_settings(ctx)
        body = {
            "store_name": orig["store_name"],
            "address": orig["address"],
            "phone": orig["phone"],
            "bank_bin": orig["bank_bin"],
            "bank_account_no": orig["bank_account_no"],
            "bank_account_name": orig["bank_account_name"],
            "vat_percent": orig["vat_percent"],
            "receipt_paper_width": orig["receipt_paper_width"],
            "receipt_footer": orig["receipt_footer"],
            "timezone": orig["timezone"],
        }
        assert_status(ctx.client.request("PUT", "/api/settings", json_body=body), 401, "unauth PUT /api/settings")
        for role in ("manager", "cashier", "barista"):
            tok = ctx.ensure_demo_tokens()[role]
            assert_status(ctx.client.request("PUT", "/api/settings", token=tok, json_body=body), 403, f"{role} PUT /api/settings")
        admin_tok = ctx.ensure_demo_tokens()["admin"]
        assert_status(ctx.client.request("PUT", "/api/settings", token=admin_tok, json_body=body), 200, "admin PUT /api/settings")

    def tc_060() -> None:
        orig = get_store_settings(ctx)
        admin_tok = ctx.ensure_demo_tokens()["admin"]
        base_body = {
            "store_name": orig["store_name"],
            "address": orig["address"],
            "phone": orig["phone"],
            "bank_bin": orig["bank_bin"],
            "bank_account_no": orig["bank_account_no"],
            "bank_account_name": orig["bank_account_name"],
            "vat_percent": orig["vat_percent"],
            "receipt_paper_width": orig["receipt_paper_width"],
            "receipt_footer": orig["receipt_footer"],
            "timezone": orig["timezone"],
        }
        try:
            bad_cases = [
                {"loyalty_earn_vnd_per_point": -1},
                {"loyalty_redeem_vnd_per_point": -1},
                {"loyalty_silver_threshold": -100},
                {"loyalty_gold_threshold": -100},
                {"loyalty_silver_threshold": 3_000_000, "loyalty_gold_threshold": 2_000_000},
            ]
            for idx, extra in enumerate(bad_cases):
                resp = ctx.client.request("PUT", "/api/settings", token=admin_tok, json_body={**base_body, **extra})
                assert_status(resp, 400, f"bad loyalty setting #{idx}")

            ok = ctx.client.request(
                "PUT",
                "/api/settings",
                token=admin_tok,
                json_body={
                    **base_body,
                    "loyalty_earn_vnd_per_point": 12_000,
                    "loyalty_redeem_vnd_per_point": 1_500,
                    "loyalty_silver_threshold": 1_500_000,
                    "loyalty_gold_threshold": 4_500_000,
                },
            )
            assert_status(ok, 200, "update loyalty policy")
            s = ok.json_body
            assert_eq(s["loyalty_earn_vnd_per_point"], 12_000, "earn rate")
            assert_eq(s["loyalty_redeem_vnd_per_point"], 1_500, "redeem rate")
            assert_eq(s["loyalty_silver_threshold"], 1_500_000, "silver threshold")
            assert_eq(s["loyalty_gold_threshold"], 4_500_000, "gold threshold")
        finally:
            restore_store_settings(ctx, orig)

    def tc_061() -> None:
        orig = get_store_settings(ctx)
        admin_tok = ctx.ensure_demo_tokens()["admin"]
        try:
            # First set custom loyalty values
            set_resp = ctx.client.request(
                "PUT",
                "/api/settings",
                token=admin_tok,
                json_body={
                    "store_name": orig["store_name"],
                    "address": orig["address"],
                    "phone": orig["phone"],
                    "bank_bin": orig["bank_bin"],
                    "bank_account_no": orig["bank_account_no"],
                    "bank_account_name": orig["bank_account_name"],
                    "vat_percent": orig["vat_percent"],
                    "receipt_paper_width": orig["receipt_paper_width"],
                    "receipt_footer": orig["receipt_footer"],
                    "timezone": orig["timezone"],
                    "loyalty_earn_vnd_per_point": 15_000,
                    "loyalty_redeem_vnd_per_point": 2_000,
                    "loyalty_silver_threshold": 2_500_000,
                    "loyalty_gold_threshold": 6_000_000,
                },
            )
            assert_status(set_resp, 200, "set custom loyalty settings")

            # Phase 0 style PUT omitting all 4 loyalty_* fields
            p0_resp = ctx.client.request(
                "PUT",
                "/api/settings",
                token=admin_tok,
                json_body={
                    "store_name": orig["store_name"],
                    "address": orig["address"],
                    "phone": orig["phone"],
                    "bank_bin": orig["bank_bin"],
                    "bank_account_no": orig["bank_account_no"],
                    "bank_account_name": orig["bank_account_name"],
                    "vat_percent": orig["vat_percent"],
                    "receipt_paper_width": orig["receipt_paper_width"],
                    "receipt_footer": "Footer Phase 0 compat",
                    "timezone": orig["timezone"],
                },
            )
            assert_status(p0_resp, 200, "Phase 0 PUT /api/settings without loyalty_*")
            s = p0_resp.json_body
            assert_eq(s["receipt_footer"], "Footer Phase 0 compat", "receipt_footer phải cập nhật")
            assert_eq(s["loyalty_earn_vnd_per_point"], 15_000, "Phải giữ nguyên earn rate")
            assert_eq(s["loyalty_redeem_vnd_per_point"], 2_000, "Phải giữ nguyên redeem rate")
            assert_eq(s["loyalty_silver_threshold"], 2_500_000, "Phải giữ nguyên silver threshold")
            assert_eq(s["loyalty_gold_threshold"], 6_000_000, "Phải giữ nguyên gold threshold")
        finally:
            restore_store_settings(ctx, orig)

    def tc_062() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        # Ensure at least one clean audited customer lifecycle exists
        c = create_qa_customer(ctx, make_unique_phone(seed_base + 1), f"Audit Cust {tag}")
        assert_status(
            ctx.client.request("PATCH", f"/api/customers/{c['id']}", token=tok, json_body={"notes": "Audit update"}),
            200,
            "update customer for audit",
        )
        adjust_qa_points(ctx, c["id"], 25, "Audit adjust")

        logs = list(iter_all_audit_logs(ctx.client, tok))
        for action in ("customer.create", "customer.update", "customer.adjust_points"):
            matched = find_audit_logs(logs, action=action, entity_id=c["id"])
            assert_true(len(matched) >= 1, f"Thiếu audit log {action} cho customer {c['id']}")
            details = parse_audit_details(matched[0])
            assert_eq(details.get("phone"), c["phone"], f"{action} details_json thiếu phone")
            if action == "customer.adjust_points":
                assert_eq(details.get("points_delta"), 25, "adjust_points details_json thiếu points_delta")
                assert_eq(details.get("balance_after"), 25, "adjust_points details_json thiếu balance_after")
                assert_eq(details.get("note"), "Audit adjust", "adjust_points details_json thiếu note")

    def tc_063() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        p_unused = create_qa_promotion(
            ctx,
            name=f"Audit Del {tag}",
            promo_type="voucher",
            discount_type="fixed",
            discount_value=5_000,
            code=f"ADL{tag}",
        )
        assert_status(
            ctx.client.request("PATCH", f"/api/promotions/{p_unused['id']}", token=tok, json_body={"description": "upd"}),
            200,
            "update promo for audit",
        )
        assert_status(ctx.client.request("DELETE", f"/api/promotions/{p_unused['id']}", token=tok), 200, "delete unused promo")

        logs = list(iter_all_audit_logs(ctx.client, tok))
        for action in ("promotion.create", "promotion.update", "promotion.delete"):
            matched = find_audit_logs(logs, action=action, entity_id=p_unused["id"])
            assert_true(len(matched) >= 1, f"Thiếu audit log {action} cho promotion {p_unused['id']}")
            details = parse_audit_details(matched[0])
            if action == "promotion.create":
                assert_eq(details.get("code"), p_unused["code"], "promotion.create thiếu code")
                assert_eq(details.get("promo_type"), "voucher", "promotion.create thiếu promo_type")
            if action == "promotion.delete":
                assert_true(details.get("deleted") is True, "promotion.delete thiếu deleted=true")

        # Soft deactivate audit (created by TC-P4-055 or verified if present)
        deact_logs = find_audit_logs(logs, action="promotion.deactivate")
        if deact_logs:
            d = parse_audit_details(deact_logs[0])
            assert_true(d.get("deactivated") is True, "promotion.deactivate phải có deactivated=true")

    def tc_064() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        logs = list(iter_all_audit_logs(ctx.client, tok))

        settings_logs = find_audit_logs(logs, action="settings.update")
        assert_true(len(settings_logs) >= 1, "Thiếu audit log settings.update")
        s_det = parse_audit_details(settings_logs[0])
        for key in (
            "loyalty_earn_vnd_per_point",
            "loyalty_redeem_vnd_per_point",
            "loyalty_silver_threshold",
            "loyalty_gold_threshold",
        ):
            assert_true(key in s_det, f"settings.update details_json thiếu '{key}'")

        cap_logs = find_audit_logs(logs, action="order.create_and_pay")
        assert_true(len(cap_logs) >= 1, "Thiếu audit log order.create_and_pay")
        o_det = parse_audit_details(cap_logs[0])
        for key in ("customer_id", "promotion_code", "promotion_discount_amount", "points_redeemed", "points_earned"):
            assert_true(key in o_det, f"order.create_and_pay details_json thiếu '{key}'")

        pay_logs = find_audit_logs(logs, action="order.pay")
        if pay_logs:
            p_det = parse_audit_details(pay_logs[0])
            for key in ("customer_id", "promotion_code", "promotion_discount_amount", "points_redeemed", "points_earned"):
                assert_true(key in p_det, f"order.pay details_json thiếu '{key}'")

    def tc_065() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        custs = ctx.client.request("GET", "/api/customers", token=tok).json_body
        assert_no_secret_leak_json(custs, "GET /api/customers")
        first_cid = custs["items"][0]["id"]
        assert_no_secret_leak_json(
            ctx.client.request("GET", f"/api/customers/{first_cid}", token=tok).json_body,
            "GET /api/customers/{id}",
        )
        assert_no_secret_leak_json(
            ctx.client.request("GET", "/api/customers/lookup", token=tok, query={"phone": "0909000001"}).json_body,
            "GET /api/customers/lookup",
        )
        assert_no_secret_leak_json(
            ctx.client.request("GET", "/api/promotions", token=tok).json_body,
            "GET /api/promotions",
        )
        assert_no_secret_leak_json(
            ctx.client.request("POST", "/api/promotions/evaluate", token=tok, json_body={"items": [], "subtotal": 100_000}).json_body,
            "POST /api/promotions/evaluate",
        )
        assert_no_secret_leak_json(
            ctx.client.request("GET", "/api/settings", token=tok).json_body,
            "GET /api/settings",
        )
        assert_no_secret_leak_json(list(iter_all_audit_logs(ctx.client, tok)), "GET /api/audit-logs")

    def tc_066() -> None:
        admin_tok = ctx.ensure_demo_tokens()["admin"]
        cashier_tok = ctx.ensure_demo_tokens()["cashier"]
        for path, tok in (
            ("/api/menu/pos", cashier_tok),
            ("/api/kds/queue", cashier_tok),
            ("/api/cash-ledger", admin_tok),
            ("/api/dashboard/sales-summary", admin_tok),
            ("/api/suppliers/payables-summary", admin_tok),
            ("/api/inventory/alerts", admin_tok),
            ("/api/dashboard/overview", admin_tok),
        ):
            r = ctx.client.request("GET", path, token=tok)
            assert_status(r, 200, f"regression {path}")

    def tc_067() -> None:
        if ctx.mode != "spawned" or ctx.backend is None:
            raise SkipTest("Chỉ chạy persistence restart trong chế độ spawned")
        tok = ctx.ensure_demo_tokens()["admin"]
        c_before = ctx.client.request("GET", "/api/customers", token=tok, query={"page_size": 100}).json_body
        p_before = ctx.client.request("GET", "/api/promotions", token=tok).json_body
        s_before = get_store_settings(ctx)

        ctx.backend.restart()
        ctx.tokens.clear()
        tok2 = ctx.ensure_demo_tokens()["admin"]

        c_after = ctx.client.request("GET", "/api/customers", token=tok2, query={"page_size": 100}).json_body
        p_after = ctx.client.request("GET", "/api/promotions", token=tok2).json_body
        s_after = get_store_settings(ctx)

        assert_eq(c_after["summary"], c_before["summary"], "Customer summary phải bền vững sau restart")
        before_map = {c["id"]: (c["tier"], c["points_balance"], c["total_spent"], c["visit_count"]) for c in c_before["items"]}
        after_map = {c["id"]: (c["tier"], c["points_balance"], c["total_spent"], c["visit_count"]) for c in c_after["items"]}
        assert_eq(after_map, before_map, "Trạng thái điểm/hạng khách phải bền vững sau restart")

        p_bmap = {p["id"]: (p["usage_count"], p["is_active"], p["code"]) for p in p_before}
        p_amap = {p["id"]: (p["usage_count"], p["is_active"], p["code"]) for p in p_after}
        assert_eq(p_amap, p_bmap, "Trạng thái khuyến mãi phải bền vững sau restart")

        for k in (
            "loyalty_earn_vnd_per_point",
            "loyalty_redeem_vnd_per_point",
            "loyalty_silver_threshold",
            "loyalty_gold_threshold",
        ):
            assert_eq(s_after[k], s_before[k], f"settings.{k} phải bền vững sau restart")

    def tc_068() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        all_custs = ctx.client.request("GET", "/api/customers", token=tok, query={"page_size": 100}).json_body["items"]
        assert_true(len(all_custs) >= 4, "Phải có >= 4 khách hàng để đối chiếu sổ cái điểm")
        for c in all_custs:
            detail = ctx.client.request("GET", f"/api/customers/{c['id']}", token=tok).json_body
            txs = detail.get("loyalty_transactions") or []
            if not txs:
                continue
            # Latest transaction's balance_after MUST match current points_balance (list ordered newest-first)
            assert_eq(
                txs[0]["balance_after"],
                detail["points_balance"],
                f"Khách {c['phone']}: balance_after giao dịch mới nhất phải khớp points_balance",
            )
            assert_true(detail["points_balance"] >= 0, f"Khách {c['phone']} points_balance không được âm")

    runner.run("TC-P4-059", group, "RBAC PUT /api/settings: unauth 401, non-admin 403, admin 200", tc_059)
    runner.run("TC-P4-060", group, "Cập nhật chính sách loyalty_* & validation biên (< 0, gold < silver)", tc_060)
    runner.run("TC-P4-061", group, "Tương thích ngược Phase 0 PUT /api/settings (giữ nguyên loyalty_*)", tc_061)
    runner.run("TC-P4-062", group, "Audit logs details_json cho customer.create/update/adjust_points", tc_062)
    runner.run("TC-P4-063", group, "Audit logs details_json cho promotion.create/update/delete/deactivate", tc_063)
    runner.run("TC-P4-064", group, "Audit logs details_json cho order.create_and_pay/pay & settings.update", tc_064)
    runner.run("TC-P4-065", group, "Quét rò rỉ bí mật ($argon2, password_hash, pin_hash) Phase 4", tc_065)
    runner.run("TC-P4-066", group, "Hồi quy nhanh Phase 1/2/3 endpoints sau tích hợp Phase 4", tc_066)
    runner.run("TC-P4-067", group, "Bền vững khách hàng, khuyến mãi & chính sách sau restart()", tc_067)
    runner.run("TC-P4-068", group, "Đối chiếu toàn vẹn sổ cái điểm (balance_after == points_balance)", tc_068)
