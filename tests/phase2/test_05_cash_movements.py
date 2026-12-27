"""TC-P2-047..056: Cash movements (cash_in, cash_out, cash_drop), PIN approval & expected_cash formula."""

from __future__ import annotations

from typing import Any, Dict

from common import (
    SkipTest,
    TestContext,
    TestRunner,
    alloc_name,
    assert_eq,
    assert_error_json,
    assert_status,
    assert_true,
    close_shift_safely,
    compute_total_with_vat,
    ensure_qa_user,
    get_current_shift,
    get_pos_menu,
    get_product_min_order_item,
    get_store_vat_percent,
    iter_all_audit_logs,
    pick_simple_product,
)


def run(runner: TestRunner, ctx: TestContext) -> None:
    group = "Cash Movements"
    state: Dict[str, Any] = {}

    def tc_047() -> None:
        cur = get_current_shift(ctx, "admin")
        if cur.get("active_shift") is not None:
            raise SkipTest("Server external đang có ca mở; bỏ qua kiểm tra không có ca mở.")
        cashier_tok = ctx.ensure_demo_tokens()["cashier"]
        r = ctx.client.request(
            "POST",
            "/api/shifts/current/movements",
            token=cashier_tok,
            json_body={"movement_type": "cash_in", "amount": 50_000, "reason": "Không có ca mở"},
        )
        assert_status(r, (400, 404), "Lập phiếu khi chưa có ca mở")
        assert_error_json(r, "movement without open shift")

    def _ensure_open_shift() -> Dict[str, Any]:
        if "shift" in state:
            return state["shift"]
        cur = get_current_shift(ctx, "admin")
        if cur.get("active_shift") is not None:
            raise SkipTest("Server external đang có ca mở từ ngoài; bỏ qua chuỗi kiểm tra movements cô lập.")
        cashier_tok = ctx.ensure_demo_tokens()["cashier"]
        r = ctx.client.request(
            "POST",
            "/api/shifts/open",
            token=cashier_tok,
            json_body={"opening_float": 1_000_000, "opening_note": alloc_name(ctx, "MOV-SHIFT")},
        )
        assert_status(r, 201, "open shift for cash movements")
        state["shift"] = r.json_body
        return state["shift"]

    def tc_048() -> None:
        _ensure_open_shift()
        cashier_tok = ctx.ensure_demo_tokens()["cashier"]
        for bad_amt in (0, -50_000):
            r = ctx.client.request(
                "POST",
                "/api/shifts/current/movements",
                token=cashier_tok,
                json_body={"movement_type": "cash_in", "amount": bad_amt, "reason": "Test amount"},
            )
            assert_status(r, 400, f"amount={bad_amt} phải trả 400")
            assert_error_json(r, f"bad amount {bad_amt}")

    def tc_049() -> None:
        _ensure_open_shift()
        cashier_tok = ctx.ensure_demo_tokens()["cashier"]
        for bad_reason in ("", "    "):
            r = ctx.client.request(
                "POST",
                "/api/shifts/current/movements",
                token=cashier_tok,
                json_body={"movement_type": "cash_out", "amount": 20_000, "reason": bad_reason},
            )
            assert_status(r, 400, f"reason rỗng phải trả 400")
            assert_error_json(r, "empty reason")

    def tc_050() -> None:
        _ensure_open_shift()
        cashier_tok = ctx.ensure_demo_tokens()["cashier"]
        r = ctx.client.request(
            "POST",
            "/api/shifts/current/movements",
            token=cashier_tok,
            json_body={"movement_type": "steal_cash", "amount": 20_000, "reason": "Sai loại"},
        )
        assert_status(r, 400, "movement_type sai phải trả 400")
        assert_error_json(r, "bad movement_type")

    def tc_051() -> None:
        _ensure_open_shift()
        cashier_tok = ctx.ensure_demo_tokens()["cashier"]
        r = ctx.client.request(
            "POST",
            "/api/shifts/current/movements",
            token=cashier_tok,
            json_body={"movement_type": "cash_in", "amount": 120_000, "reason": "Bổ sung tiền lẻ đầu ca"},
        )
        assert_status(r, 201, "create cash_in")
        body = r.json_body
        assert_eq(body["movement"]["movement_type"], "cash_in", "type cash_in")
        assert_eq(body["movement"]["amount"], 120_000, "amount cash_in")
        assert_true(body["movement"]["approved_by"] is None, "cash_in không PIN -> approved_by=null")
        assert_eq(body["shift"]["total_cash_in"], 120_000, "total_cash_in khớp")
        assert_eq(body["shift"]["expected_cash"], 1_120_000, "expected_cash sau cash_in")

    def tc_052() -> None:
        _ensure_open_shift()
        cashier_tok = ctx.ensure_demo_tokens()["cashier"]
        qa_mgr = ensure_qa_user(
            ctx,
            "movmgr",
            role="manager",
            pin="739184",
            full_name="Quản lý QA Duyệt Phiếu",
        )
        state["qa_mgr"] = qa_mgr

        # Without PIN
        r1 = ctx.client.request(
            "POST",
            "/api/shifts/current/movements",
            token=cashier_tok,
            json_body={"movement_type": "cash_out", "amount": 35_000, "reason": "Mua đá viên"},
        )
        assert_status(r1, 201, "cash_out không PIN")
        assert_true(r1.json_body["movement"]["approved_by"] is None, "không PIN -> approved_by=null")

        # With manager PIN
        r2 = ctx.client.request(
            "POST",
            "/api/shifts/current/movements",
            token=cashier_tok,
            json_body={
                "movement_type": "cash_out",
                "amount": 45_000,
                "reason": "Mua chanh tươi có duyệt",
                "approved_by_pin": qa_mgr["pin"],
            },
        )
        assert_status(r2, 201, "cash_out có PIN manager")
        assert_eq(r2.json_body["movement"]["approved_by"], qa_mgr["id"], "approved_by phải là QA manager")
        assert_eq(r2.json_body["shift"]["total_cash_out"], 80_000, "total_cash_out = 35k + 45k")
        assert_eq(r2.json_body["shift"]["expected_cash"], 1_040_000, "expected_cash sau cash_out")

        # Also verify admin PIN is accepted
        r3 = ctx.client.request(
            "POST",
            "/api/shifts/current/movements",
            token=cashier_tok,
            json_body={
                "movement_type": "cash_out",
                "amount": 10_000,
                "reason": "Mua ống hút duyệt admin",
                "approved_by_pin": "1111",
            },
        )
        assert_status(r3, 201, "cash_out có PIN admin")
        assert_true(bool(r3.json_body["movement"]["approved_by"]), "admin duyệt -> approved_by khác null")

    def tc_053() -> None:
        _ensure_open_shift()
        cashier_tok = ctx.ensure_demo_tokens()["cashier"]
        r = ctx.client.request(
            "POST",
            "/api/shifts/current/movements",
            token=cashier_tok,
            json_body={"movement_type": "cash_drop", "amount": 300_000, "reason": "Nộp két tổng giữa ca"},
        )
        assert_status(r, 201, "create cash_drop")
        assert_eq(r.json_body["shift"]["total_cash_drop"], 300_000, "total_cash_drop khớp")
        assert_eq(r.json_body["shift"]["expected_cash"], 730_000, "expected_cash sau cash_drop")

    def tc_054() -> None:
        _ensure_open_shift()
        cashier_tok = ctx.ensure_demo_tokens()["cashier"]
        for non_mgmt_pin, role_label in (("3333", "cashier"), ("4444", "barista")):
            r = ctx.client.request(
                "POST",
                "/api/shifts/current/movements",
                token=cashier_tok,
                json_body={
                    "movement_type": "cash_out",
                    "amount": 25_000,
                    "reason": f"Test duyệt bởi {role_label}",
                    "approved_by_pin": non_mgmt_pin,
                },
            )
            assert_status(r, 403, f"approved_by_pin của {role_label} phải trả 403 (KHÔNG 401)")
            assert_error_json(r, f"movement pin 403 {role_label}")

    def tc_055() -> None:
        _ensure_open_shift()
        cashier_tok = ctx.ensure_demo_tokens()["cashier"]
        admin_tok = ctx.ensure_demo_tokens()["admin"]
        # Wrong PIN and bad format PIN -> 400 (NOT 401)
        for bad_pin in ("999999", "12ab"):
            r = ctx.client.request(
                "POST",
                "/api/shifts/current/movements",
                token=cashier_tok,
                json_body={
                    "movement_type": "cash_out",
                    "amount": 25_000,
                    "reason": "Test PIN sai",
                    "approved_by_pin": bad_pin,
                },
            )
            assert_status(r, 400, f"approved_by_pin={bad_pin!r} phải trả 400 (KHÔNG 401)")
            assert_error_json(r, f"bad pin {bad_pin}")

        # Locked manager PIN -> 400
        locked_mgr = ensure_qa_user(
            ctx,
            "movlock",
            role="manager",
            pin="846295",
            full_name="Quản lý QA Bị Khóa",
        )
        r_lock = ctx.client.request(
            "PATCH",
            f"/api/users/{locked_mgr['id']}/status",
            token=admin_tok,
            json_body={"is_active": False},
        )
        assert_status(r_lock, 200, "lock QA manager")
        r_locked_pin = ctx.client.request(
            "POST",
            "/api/shifts/current/movements",
            token=cashier_tok,
            json_body={
                "movement_type": "cash_out",
                "amount": 25_000,
                "reason": "Duyệt bằng user khóa",
                "approved_by_pin": locked_mgr["pin"],
            },
        )
        assert_status(r_locked_pin, 400, "PIN user khóa phải trả 400 (KHÔNG 401)")

    def tc_056() -> None:
        if "shift" not in state:
            raise SkipTest("Không có ca do test_05 mở.")
        try:
            cashier_tok = ctx.ensure_demo_tokens()["cashier"]
            mgr_tok = ctx.ensure_demo_tokens()["manager"]
            admin_tok = ctx.ensure_demo_tokens()["admin"]
            menu = get_pos_menu(ctx, "cashier")
            vat = get_store_vat_percent(ctx)
            prod = pick_simple_product(menu)
            item, unit = get_product_min_order_item(menu, prod, qty=2)
            sale_total = compute_total_with_vat(unit * 2, vat)

            r_sale = ctx.client.request(
                "POST",
                "/api/orders",
                token=cashier_tok,
                json_body={
                    "channel": "take_away",
                    "notes": alloc_name(ctx, "MOV-FORMULA"),
                    "items": [item],
                    "payments": [{"method": "cash", "amount": sale_total, "cash_received": sale_total}],
                },
            )
            assert_status(r_sale, 201, "cash sale inside movements shift")

            # Add one more single-unit cash sale and refund it
            item1, _u1 = get_product_min_order_item(menu, prod, qty=1)
            ref_total = compute_total_with_vat(unit, vat)
            r_ref_ord = ctx.client.request(
                "POST",
                "/api/orders",
                token=cashier_tok,
                json_body={
                    "channel": "take_away",
                    "notes": alloc_name(ctx, "MOV-REFUND"),
                    "items": [item1],
                    "payments": [{"method": "cash", "amount": ref_total, "cash_received": ref_total}],
                },
            )
            assert_status(r_ref_ord, 201, "cash order to refund")
            r_ref = ctx.client.request(
                "POST",
                f"/api/orders/{r_ref_ord.json_body['id']}/refund",
                token=mgr_tok,
                json_body={"reason": "Test công thức expected_cash"},
            )
            assert_status(r_ref, 200, "refund order")

            # Full formula check:
            # opening_float(1_000_000) + sale_cash(sale_total + ref_total) - refund_cash(ref_total)
            # + cash_in(120_000) - cash_out(90_000) - cash_drop(300_000)
            expected_cash = 1_000_000 + (sale_total + ref_total) - ref_total + 120_000 - 90_000 - 300_000
            cur = get_current_shift(ctx, "cashier")["active_shift"]
            assert_eq(cur["expected_cash"], expected_cash, "Công thức expected_cash lệch")
            assert_eq(cur["total_cash_in"], 120_000, "total_cash_in")
            assert_eq(cur["total_cash_out"], 90_000, "total_cash_out")
            assert_eq(cur["total_cash_drop"], 300_000, "total_cash_drop")
            assert_eq(len(cur["cash_movements"]), 5, "Đúng 5 phiếu cash_movements")

            # Confirm no plaintext approved_by_pin leaked in audit_logs
            logs = list(iter_all_audit_logs(ctx.client, admin_tok))
            dumped = str(logs)
            qa_mgr_pin = state["qa_mgr"]["pin"]
            assert_true(qa_mgr_pin not in dumped, f"Phát hiện rò rỉ PIN {qa_mgr_pin} trong audit_logs!")
            assert_true("approved_by_pin" not in dumped, "Phát hiện key approved_by_pin trong audit_logs!")
        finally:
            close_shift_safely(ctx)

    runner.run("TC-P2-047", group, "Từ chối lập phiếu thu/chi lẻ khi chưa có ca mở", tc_047)
    runner.run("TC-P2-048", group, "Validation amount <= 0 (0, âm) -> 400", tc_048)
    runner.run("TC-P2-049", group, "Validation reason rỗng/chỉ khoảng trắng -> 400", tc_049)
    runner.run("TC-P2-050", group, "Validation movement_type sai -> 400", tc_050)
    runner.run("TC-P2-051", group, "Tạo phiếu cash_in cập nhật expected_cash", tc_051)
    runner.run("TC-P2-052", group, "Tạo phiếu cash_out (không PIN & có PIN manager/admin)", tc_052)
    runner.run("TC-P2-053", group, "Tạo phiếu cash_drop (nộp giữa ca) cập nhật expected_cash", tc_053)
    runner.run("TC-P2-054", group, "Từ chối approved_by_pin của cashier/barista (403, không 401)", tc_054)
    runner.run("TC-P2-055", group, "Từ chối approved_by_pin sai/format lỗi/user khóa (400, không 401)", tc_055)
    runner.run("TC-P2-056", group, "Công thức expected_cash tổng hợp & không lộ PIN trong audit_logs", tc_056)
