"""TC-P2-035..046: Shifts RBAC, lifecycle, CA-YYYYMMDD-01, concurrent open & auto-linking shift_id."""

from __future__ import annotations

from concurrent.futures import ThreadPoolExecutor
from typing import Any, Dict, List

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
    get_current_shift,
    get_pos_menu,
    get_product_min_order_item,
    get_store_vat_percent,
    parse_shift_seq,
    pick_simple_product,
    vn_shift_prefix,
)


def _create_order_payload(
    menu: Dict[str, Any],
    vat_percent: int,
    qty: int,
    note: str,
    payments_builder: Any,
) -> tuple[Dict[str, Any], int]:
    prod = pick_simple_product(menu)
    item, unit = get_product_min_order_item(menu, prod, qty=qty)
    total = compute_total_with_vat(unit * qty, vat_percent)
    payload = {
        "channel": "take_away",
        "notes": note,
        "items": [item],
        "payments": payments_builder(total),
    }
    return payload, total


def run(runner: TestRunner, ctx: TestContext) -> None:
    group = "Shifts Lifecycle & Linking"
    state: Dict[str, Any] = {}

    def _require_no_open_shift() -> None:
        cur = get_current_shift(ctx, "admin")
        if cur.get("active_shift") is not None:
            raise SkipTest("Server external đang có ca mở sẵn; bỏ qua test yêu cầu chưa có ca mở.")

    def tc_035() -> None:
        # Unauthenticated -> 401
        unauth_calls = [
            ("GET", "/api/shifts/current", None),
            ("POST", "/api/shifts/open", {"opening_float": 500_000}),
            ("POST", "/api/shifts/current/movements", {"movement_type": "cash_in", "amount": 10_000, "reason": "x"}),
            ("POST", "/api/shifts/current/close", {"actual_cash": 0, "cash_dropped_to_safe": 0, "next_shift_float": 0}),
            ("GET", "/api/shifts", None),
            ("GET", "/api/shifts/non-existent-id", None),
        ]
        for method, path, body in unauth_calls:
            r = ctx.client.request(method, path, json_body=body)
            assert_status(r, 401, f"unauth {method} {path}")

        # Barista -> 403 on all 6 endpoints
        barista_tok = ctx.ensure_demo_tokens()["barista"]
        for method, path, body in unauth_calls:
            r = ctx.client.request(method, path, token=barista_tok, json_body=body)
            assert_status(r, 403, f"barista 403 {method} {path}")
            assert_error_json(r, f"barista {method} {path}")

    def tc_036() -> None:
        _require_no_open_shift()
        cur = get_current_shift(ctx, "cashier")
        assert_true(cur["active_shift"] is None, "active_shift phải là null khi chưa mở ca")
        assert_true(isinstance(cur["suggested_opening_float"], int), "suggested_opening_float phải là số nguyên")
        if ctx.mode == "spawned":
            assert_true(cur["last_closed_shift"] is None, "DB mới chưa có ca đóng trước đó")
            assert_eq(cur["suggested_opening_float"], 0, "DB mới suggested_opening_float phải = 0")

    def tc_037() -> None:
        _require_no_open_shift()
        cashier_tok = ctx.ensure_demo_tokens()["cashier"]
        menu = get_pos_menu(ctx, "cashier")
        vat = get_store_vat_percent(ctx)
        payload, total = _create_order_payload(
            menu,
            vat,
            qty=1,
            note=alloc_name(ctx, "PRE-SHIFT"),
            payments_builder=lambda t: [{"method": "cash", "amount": t, "cash_received": t}],
        )
        r = ctx.client.request("POST", "/api/orders", token=cashier_tok, json_body=payload)
        assert_status(r, 201, "POS payment without open shift (backward compat)")
        order = r.json_body
        assert_eq(order["total_amount"], total, "Tổng tiền đơn trước ca khớp")
        assert_true(order["payments"][0]["shift_id"] is None, "payments.shift_id phải null khi chưa mở ca")
        assert_true(
            order["cash_ledger_entries"][0]["shift_id"] is None,
            "cash_ledger.shift_id phải null khi chưa mở ca",
        )
        state["pre_shift_order"] = order

    def tc_038() -> None:
        cashier_tok = ctx.ensure_demo_tokens()["cashier"]
        r = ctx.client.request(
            "POST",
            "/api/shifts/open",
            token=cashier_tok,
            json_body={"opening_float": -10_000, "opening_note": "Âm"},
        )
        assert_status(r, 400, "opening_float < 0 phải trả 400")
        assert_error_json(r, "opening_float negative")

    def tc_039() -> None:
        _require_no_open_shift()
        prefix = vn_shift_prefix()
        admin_tok = ctx.ensure_demo_tokens()["admin"]
        existing_today = ctx.client.request("GET", "/api/shifts", token=admin_tok, query={"page": 1, "page_size": 100})
        assert_status(existing_today, 200, "GET /api/shifts baseline")
        prev_today_seqs = [
            parse_shift_seq(s["shift_code"])
            for s in existing_today.json_body.get("items", [])
            if s["shift_code"].startswith(prefix)
        ]

        cashier_tok = ctx.ensure_demo_tokens()["cashier"]
        r = ctx.client.request(
            "POST",
            "/api/shifts/open",
            token=cashier_tok,
            json_body={"opening_float": 1_000_000, "opening_note": alloc_name(ctx, "CA-SANG")},
        )
        assert_status(r, 201, "POST /api/shifts/open")
        shift = r.json_body
        state["shift"] = shift
        assert_eq(shift["status"], "open", "status phải là open")
        assert_eq(shift["opening_float"], 1_000_000, "opening_float khớp")
        assert_true(shift["shift_code"].startswith(prefix), f"shift_code phải bắt đầu {prefix}: {shift['shift_code']}")
        seq = parse_shift_seq(shift["shift_code"])
        expected_seq = (max(prev_today_seqs) + 1) if prev_today_seqs else 1
        assert_eq(seq, expected_seq, "Mã ca tuần tự không khớp")
        if ctx.mode == "spawned" and not prev_today_seqs:
            assert_eq(shift["shift_code"], f"{prefix}01", "Ca đầu tiên trên DB mới phải là -01")

    def tc_040() -> None:
        if "shift" not in state:
            raise SkipTest("Không có ca do test_04 mở.")
        mgr_tok = ctx.ensure_demo_tokens()["manager"]
        r_dup = ctx.client.request(
            "POST",
            "/api/shifts/open",
            token=mgr_tok,
            json_body={"opening_float": 500_000},
        )
        assert_status(r_dup, 409, "Mở ca thứ 2 khi đang có ca mở phải trả 409 Conflict")
        assert_error_json(r_dup, "duplicate open shift")

    def tc_041() -> None:
        # Temporarily close shift so we can race 4 concurrent open calls cleanly.
        if "shift" not in state:
            raise SkipTest("Không có ca do test_04 mở.")
        close_shift_safely(ctx)
        _require_no_open_shift()

        tokens = [
            ctx.ensure_demo_tokens()["cashier"],
            ctx.ensure_demo_tokens()["manager"],
            ctx.ensure_demo_tokens()["admin"],
            ctx.ensure_demo_tokens()["cashier"],
        ]

        def _try_open(tok: str) -> tuple[int, Any]:
            resp = ctx.client.request(
                "POST",
                "/api/shifts/open",
                token=tok,
                json_body={"opening_float": 1_000_000, "opening_note": alloc_name(ctx, "RACE")},
            )
            return resp.status, resp.json_body

        with ThreadPoolExecutor(max_workers=4) as pool:
            results = list(pool.map(_try_open, tokens))

        statuses = sorted(s for s, _ in results)
        assert_eq(
            statuses,
            [201, 409, 409, 409],
            f"Mở 4 ca song song phải có đúng 1x201 & 3x409, thực tế={statuses}",
        )
        winner = next(body for s, body in results if s == 201)
        state["shift"] = winner

    def tc_042() -> None:
        if "shift" not in state:
            raise SkipTest("Không có ca do test_04 mở.")
        shift_id = state["shift"]["id"]
        cashier_tok = ctx.ensure_demo_tokens()["cashier"]
        menu = get_pos_menu(ctx, "cashier")
        vat = get_store_vat_percent(ctx)

        # Direct create + pay cash
        payload_a, total_a = _create_order_payload(
            menu,
            vat,
            qty=2,
            note=alloc_name(ctx, "LINK-CASH-A"),
            payments_builder=lambda t: [{"method": "cash", "amount": t, "cash_received": t + 20_000}],
        )
        r_a = ctx.client.request("POST", "/api/orders", token=cashier_tok, json_body=payload_a)
        assert_status(r_a, 201, "create+pay cash order A")
        order_a = r_a.json_body
        assert_eq(order_a["payments"][0]["shift_id"], shift_id, "order A payments.shift_id")
        assert_eq(order_a["cash_ledger_entries"][0]["shift_id"], shift_id, "order A cash_ledger.shift_id")
        state["order_cash_a"] = order_a
        state["cash_sales"] = total_a

        # Draft then POST /pay cash
        payload_b, total_b = _create_order_payload(
            menu,
            vat,
            qty=1,
            note=alloc_name(ctx, "LINK-CASH-B"),
            payments_builder=lambda _t: [],
        )
        r_b_draft = ctx.client.request("POST", "/api/orders", token=cashier_tok, json_body=payload_b)
        assert_status(r_b_draft, 201, "create draft order B")
        r_b = ctx.client.request(
            "POST",
            f"/api/orders/{r_b_draft.json_body['id']}/pay",
            token=cashier_tok,
            json_body={"payments": [{"method": "cash", "amount": total_b, "cash_received": total_b}]},
        )
        assert_status(r_b, 200, "POST /pay cash order B")
        order_b = r_b.json_body
        assert_eq(order_b["payments"][0]["shift_id"], shift_id, "order B payments.shift_id")
        assert_eq(order_b["cash_ledger_entries"][0]["shift_id"], shift_id, "order B cash_ledger.shift_id")
        state["cash_sales"] += total_b

    def tc_043() -> None:
        if "shift" not in state:
            raise SkipTest("Không có ca do test_04 mở.")
        shift_id = state["shift"]["id"]
        cashier_tok = ctx.ensure_demo_tokens()["cashier"]
        menu = get_pos_menu(ctx, "cashier")
        vat = get_store_vat_percent(ctx)

        def _split_pay(total: int) -> List[Dict[str, Any]]:
            cash_part = min(20_000, max(1_000, total // 3))
            bank_part = min(15_000, max(1_000, total // 3))
            card_part = total - cash_part - bank_part
            parts = [
                {"method": "cash", "amount": cash_part, "cash_received": cash_part + 30_000},
                {"method": "bank_transfer", "amount": bank_part, "reference_code": "VQR-QA2"},
            ]
            if card_part > 0:
                parts.append({"method": "card", "amount": card_part, "reference_code": "POS-QA2"})
            state["split_cash"] = cash_part
            state["split_bank"] = bank_part
            state["split_card"] = max(0, card_part)
            return parts

        payload, _total = _create_order_payload(
            menu, vat, qty=3, note=alloc_name(ctx, "LINK-SPLIT"), payments_builder=_split_pay
        )
        r = ctx.client.request("POST", "/api/orders", token=cashier_tok, json_body=payload)
        assert_status(r, 201, "create split order")
        order = r.json_body
        assert_true(
            all(p["shift_id"] == shift_id for p in order["payments"]),
            "Mọi dòng payments của Split Payment phải gắn shift_id",
        )
        assert_eq(len(order["cash_ledger_entries"]), 1, "Chỉ duy nhất phần cash ghi cash_ledger")
        assert_eq(order["cash_ledger_entries"][0]["shift_id"], shift_id, "cash_ledger split phải gắn shift_id")
        assert_eq(order["cash_ledger_entries"][0]["net_cash_delta"], state["split_cash"], "net_cash_delta đúng phần cash")
        state["cash_sales"] += state["split_cash"]

    def tc_044() -> None:
        if "shift" not in state:
            raise SkipTest("Không có ca do test_04 mở.")
        shift_id = state["shift"]["id"]
        cashier_tok = ctx.ensure_demo_tokens()["cashier"]
        menu = get_pos_menu(ctx, "cashier")
        vat = get_store_vat_percent(ctx)

        payload_bank, total_bank = _create_order_payload(
            menu,
            vat,
            qty=1,
            note=alloc_name(ctx, "LINK-BANK"),
            payments_builder=lambda t: [{"method": "bank_transfer", "amount": t, "reference_code": "BNK-QA2"}],
        )
        r_bank = ctx.client.request("POST", "/api/orders", token=cashier_tok, json_body=payload_bank)
        assert_status(r_bank, 201, "bank_transfer order")
        assert_eq(r_bank.json_body["payments"][0]["shift_id"], shift_id, "bank payment shift_id")
        assert_eq(len(r_bank.json_body["cash_ledger_entries"]), 0, "bank_transfer không sinh cash_ledger")

        payload_ew, total_ew = _create_order_payload(
            menu,
            vat,
            qty=1,
            note=alloc_name(ctx, "LINK-EWALLET"),
            payments_builder=lambda t: [{"method": "ewallet", "amount": t, "reference_code": "MOMO-QA2"}],
        )
        r_ew = ctx.client.request("POST", "/api/orders", token=cashier_tok, json_body=payload_ew)
        assert_status(r_ew, 201, "ewallet order")
        assert_eq(r_ew.json_body["payments"][0]["shift_id"], shift_id, "ewallet payment shift_id")
        assert_eq(len(r_ew.json_body["cash_ledger_entries"]), 0, "ewallet không sinh cash_ledger")

        state["bank_total"] = state.get("split_bank", 0) + total_bank
        state["ewallet_total"] = total_ew

    def tc_045() -> None:
        if "shift" not in state or "pre_shift_order" not in state:
            raise SkipTest("Thiếu ca hoặc đơn pre-shift.")
        shift_id = state["shift"]["id"]
        mgr_tok = ctx.ensure_demo_tokens()["manager"]
        pre_order = state["pre_shift_order"]
        r_ref = ctx.client.request(
            "POST",
            f"/api/orders/{pre_order['id']}/refund",
            token=mgr_tok,
            json_body={"reason": "Hoàn tiền đơn cũ trong ca hiện tại"},
        )
        assert_status(r_ref, 200, "refund pre-shift order inside active shift")
        refund_entries = [e for e in r_ref.json_body["cash_ledger_entries"] if e["entry_type"] == "refund_cash"]
        assert_eq(len(refund_entries), 1, "Phải có đúng 1 bút toán refund_cash")
        assert_eq(refund_entries[0]["shift_id"], shift_id, "refund_cash phải gắn shift_id ca đang mở hiện tại")
        state["cash_refunds"] = int(abs(refund_entries[0]["net_cash_delta"]))

    def tc_046() -> None:
        if "shift" not in state:
            raise SkipTest("Không có ca do test_04 mở.")
        try:
            cur = get_current_shift(ctx, "cashier")
            active = cur["active_shift"]
            assert_true(active is not None, "active_shift phải khác null")
            assert_eq(active["id"], state["shift"]["id"], "shift id khớp")

            expected_cash_sales = state["cash_sales"]
            expected_refunds = state["cash_refunds"]
            expected_cash = 1_000_000 + expected_cash_sales - expected_refunds

            assert_eq(active["total_cash_sales"], expected_cash_sales, "total_cash_sales khớp")
            assert_eq(active["total_cash_refunds"], expected_refunds, "total_cash_refunds khớp")
            assert_eq(active["total_bank_transfer"], state["bank_total"], "total_bank_transfer khớp")
            assert_eq(active["total_card_sales"], state["split_card"], "total_card_sales khớp")
            assert_eq(active["total_ewallet_sales"], state["ewallet_total"], "total_ewallet_sales khớp")
            assert_eq(active["total_orders_count"], 5, "total_orders_count khớp (A, B, split, bank, ewallet)")
            assert_eq(active["expected_cash"], expected_cash, "expected_cash khớp công thức")

            ledger_entries = active["cash_ledger_entries"]
            # 4 entries: A (sale), B (sale), split (sale), pre_shift (refund)
            assert_eq(len(ledger_entries), 4, "Bảng kê 100% hóa đơn tiền mặt phải có đúng 4 dòng")
            assert_true(
                all(e["shift_id"] == state["shift"]["id"] for e in ledger_entries),
                "Mọi dòng trong bảng kê ca phải thuộc shift hiện tại",
            )
            assert_eq(
                sum(int(e["net_cash_delta"]) for e in ledger_entries),
                expected_cash_sales - expected_refunds,
                "Tổng net_cash_delta bảng kê khớp doanh thu cash ròng",
            )
        finally:
            close_shift_safely(ctx)

    runner.run("TC-P2-035", group, "Chặn 401 unauth & 403 barista trên 6 endpoint /api/shifts*", tc_035)
    runner.run("TC-P2-036", group, "GET /api/shifts/current khi chưa mở ca trả active_shift=null", tc_036)
    runner.run("TC-P2-037", group, "Tương thích ngược Phase 1: thanh toán POS khi chưa mở ca (shift_id=null)", tc_037)
    runner.run("TC-P2-038", group, "Validation POST /api/shifts/open từ chối opening_float < 0 (400)", tc_038)
    runner.run("TC-P2-039", group, "Mở ca sinh mã tuần tự CA-YYYYMMDD-01 (UTC+7)", tc_039)
    runner.run("TC-P2-040", group, "Chặn mở ca thứ 2 khi đang có ca mở (409 Conflict)", tc_040)
    runner.run("TC-P2-041", group, "Mở 4 ca đồng thời: chính xác 1x201 & 3x409", tc_041)
    runner.run("TC-P2-042", group, "Thanh toán tiền mặt (create & /pay) tự gắn shift_id", tc_042)
    runner.run("TC-P2-043", group, "Split Payment tự gắn shift_id & chỉ ghi phần cash vào ledger", tc_043)
    runner.run("TC-P2-044", group, "Thanh toán bank_transfer/ewallet gắn shift_id, không sinh ledger", tc_044)
    runner.run("TC-P2-045", group, "Hoàn tiền mặt tự gắn shift_id ca đang mở & trừ expected_cash", tc_045)
    runner.run("TC-P2-046", group, "Đối soát bảng kê 100% hóa đơn tiền mặt & các kênh trong ca", tc_046)
