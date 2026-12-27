"""TC-P1-069..088: Atomic payments, Split Payment, Cash Ledger, Cancel, Refund & Concurrency."""

from __future__ import annotations

from concurrent.futures import ThreadPoolExecutor

from common import (
    SkipTest,
    TestContext,
    TestRunner,
    assert_eq,
    assert_error_json,
    assert_status,
    assert_true,
    cancel_if_open,
    create_qa_table,
    create_qa_zone,
    find_product_by_sku,
    get_cash_ledger,
    get_pos_menu,
    get_settings,
    iter_all_audit_logs,
    open_sqlite_readonly,
    restore_settings,
    set_vat_percent,
    vn_today_str,
)


def run(runner: TestRunner, ctx: TestContext) -> None:
    group = "Payments & Cash Ledger"
    state: dict = {}

    def _tokens() -> dict[str, str]:
        return ctx.ensure_demo_tokens()

    def _open_draft(product_sku: str = "CF02", quantity: int = 2, *, table_id: str | None = None, notes: str = "") -> dict:
        menu = get_pos_menu(ctx)
        prod = find_product_by_sku(menu, product_sku)
        payload = {
            "channel": "dine_in" if table_id else "take_away",
            "table_id": table_id,
            "notes": notes,
            "items": [{"product_id": prod["id"], "quantity": quantity}],
        }
        r = ctx.client.request("POST", "/api/orders", token=_tokens()["cashier"], json_body=payload)
        assert_status(r, 201, f"open draft {product_sku}")
        return r.json_body

    def tc_069() -> None:
        base_bal = get_cash_ledger(ctx)["current_balance"]
        draft = _open_draft("CF02", 2)
        total = draft["total_amount"]
        cancel_if_open(ctx, draft["id"])

        menu = get_pos_menu(ctx)
        cf02 = find_product_by_sku(menu, "CF02")
        cash_in = total + 50000
        r = ctx.client.request(
            "POST",
            "/api/orders",
            token=_tokens()["cashier"],
            json_body={
                "channel": "take_away",
                "items": [{"product_id": cf02["id"], "quantity": 2}],
                "payments": [{"method": "cash", "amount": total, "cash_received": cash_in}],
            },
        )
        assert_status(r, 201, "create and pay cash")
        o = r.json_body
        assert_eq(o["status"], "paid")
        assert_true(o["paid_at"] is not None, "paid_at phải khác null")
        assert_eq(len(o["payments"]), 1)
        p = o["payments"][0]
        assert_eq(p["method"], "cash")
        assert_eq(p["amount"], total)
        assert_eq(p["cash_received"], cash_in)
        assert_eq(p["change_given"], 50000)
        assert_eq(p["shift_id"], None)

        assert_eq(len(o["cash_ledger_entries"]), 1)
        cl = o["cash_ledger_entries"][0]
        assert_eq(cl["entry_type"], "sale_cash")
        assert_eq(cl["invoice_number"], o["invoice_number"])
        assert_eq(cl["cash_due"], total)
        assert_eq(cl["cash_received"], cash_in)
        assert_eq(cl["change_given"], 50000)
        assert_eq(cl["net_cash_delta"], total)
        assert_eq(cl["running_balance"], base_bal + total)
        state["cash_order"] = o
        state["cash_order_total"] = total

    def tc_070() -> None:
        base_bal = get_cash_ledger(ctx)["current_balance"]
        draft = _open_draft("CF01", 1)
        total = draft["total_amount"]
        r = ctx.client.request(
            "POST",
            f"/api/orders/{draft['id']}/pay",
            token=_tokens()["cashier"],
            json_body={"payments": [{"method": "cash", "amount": total}]},
        )
        assert_status(r, 200, "exact cash without cash_received")
        p = r.json_body["payments"][0]
        assert_eq(p["cash_received"], total)
        assert_eq(p["change_given"], 0)
        assert_eq(r.json_body["cash_ledger_entries"][0]["running_balance"], base_bal + total)

    def tc_071() -> None:
        base_bal = get_cash_ledger(ctx)["current_balance"]
        draft = _open_draft("CF02", 1)
        total = draft["total_amount"]
        try:
            bad = ctx.client.request(
                "POST",
                f"/api/orders/{draft['id']}/pay",
                token=_tokens()["cashier"],
                json_body={"payments": [{"method": "cash", "amount": total, "cash_received": total - 1000}]},
            )
            assert_status(bad, 400, "cash_received < amount")
            assert_error_json(bad)

            check = ctx.client.request("GET", f"/api/orders/{draft['id']}", token=_tokens()["cashier"])
            assert_eq(check.json_body["status"], "open", "Đơn vẫn phải open sau khi bị từ chối")
            assert_eq(len(check.json_body["payments"]), 0)
            assert_eq(len(check.json_body["cash_ledger_entries"]), 0)
            assert_eq(get_cash_ledger(ctx)["current_balance"], base_bal)
        finally:
            cancel_if_open(ctx, draft["id"])

    def tc_072() -> None:
        base_bal = get_cash_ledger(ctx)["current_balance"]
        draft = _open_draft("TR01", 2)  # >= 90,000
        total = draft["total_amount"]
        cash_part = 50000
        bank_part = 25000
        card_part = total - cash_part - bank_part
        r = ctx.client.request(
            "POST",
            f"/api/orders/{draft['id']}/pay",
            token=_tokens()["cashier"],
            json_body={
                "payments": [
                    {"method": "cash", "amount": cash_part, "cash_received": 100000},
                    {"method": "bank_transfer", "amount": bank_part, "reference_code": f"VQR-{ctx.run_id}"},
                    {"method": "card", "amount": card_part, "reference_code": f"POS-{ctx.run_id}"},
                ]
            },
        )
        assert_status(r, 200, "split payment cash + bank_transfer + card")
        o = r.json_body
        assert_eq(len(o["payments"]), 3)
        assert_eq(len(o["cash_ledger_entries"]), 1, "Chỉ duy nhất phần tiền mặt được ghi vào cash_ledger")
        cl = o["cash_ledger_entries"][0]
        assert_eq(cl["cash_due"], cash_part)
        assert_eq(cl["cash_received"], 100000)
        assert_eq(cl["change_given"], 50000)
        assert_eq(cl["net_cash_delta"], cash_part)
        assert_eq(cl["running_balance"], base_bal + cash_part)
        state["split_order"] = o
        state["split_cash_part"] = cash_part

    def tc_073() -> None:
        draft = _open_draft("CF01", 1)
        total = draft["total_amount"]
        tok = _tokens()["cashier"]
        try:
            cases = [
                ("underpaid split", [{"method": "cash", "amount": total - 1000, "cash_received": total}]),
                ("overpaid split", [{"method": "cash", "amount": total + 1000, "cash_received": total + 1000}]),
                ("zero payment amount", [{"method": "cash", "amount": 0}, {"method": "card", "amount": total}]),
                ("negative payment amount", [{"method": "cash", "amount": -1000}, {"method": "card", "amount": total + 1000}]),
                ("invalid method", [{"method": "crypto", "amount": total}]),
                ("empty payments", []),
            ]
            for label, payments in cases:
                resp = ctx.client.request("POST", f"/api/orders/{draft['id']}/pay", token=tok, json_body={"payments": payments})
                assert_status(resp, 400, label)

            check = ctx.client.request("GET", f"/api/orders/{draft['id']}", token=tok)
            assert_eq(check.json_body["status"], "open", "Rollback giữ đơn open")
        finally:
            cancel_if_open(ctx, draft["id"])

    def tc_074() -> None:
        base_bal = get_cash_ledger(ctx)["current_balance"]
        last_bank = None
        for method in ("bank_transfer", "card", "ewallet"):
            draft = _open_draft("CF01", 1)
            r = ctx.client.request(
                "POST",
                f"/api/orders/{draft['id']}/pay",
                token=_tokens()["cashier"],
                json_body={"payments": [{"method": method, "amount": draft["total_amount"], "reference_code": f"REF-{method}"}]},
            )
            assert_status(r, 200, f"pay {method}")
            assert_eq(len(r.json_body["cash_ledger_entries"]), 0, f"{method} không được tạo cash_ledger")
            assert_eq(get_cash_ledger(ctx)["current_balance"], base_bal, f"{method} không đổi running_balance")
            if method == "bank_transfer":
                last_bank = r.json_body
        state["bank_order"] = last_bank

    def tc_075() -> None:
        tok = _tokens()["cashier"]
        # Empty open order
        empty = ctx.client.request("POST", "/api/orders", token=tok, json_body={"channel": "take_away", "items": []})
        assert_status(empty, 201)
        try:
            r_emp = ctx.client.request("POST", f"/api/orders/{empty.json_body['id']}/pay", token=tok, json_body={"payments": [{"method": "cash", "amount": 1000}]})
            assert_status(r_emp, 400, "pay empty order")
        finally:
            cancel_if_open(ctx, empty.json_body["id"])

        # Double pay on already-paid order
        if "cash_order" in state:
            co = state["cash_order"]
            r_dup = ctx.client.request(
                "POST",
                f"/api/orders/{co['id']}/pay",
                token=tok,
                json_body={"payments": [{"method": "cash", "amount": co["total_amount"]}]},
            )
            assert_status(r_dup, 400, "double pay paid order")

        # Pay cancelled order
        r_can = ctx.client.request(
            "POST",
            f"/api/orders/{empty.json_body['id']}/pay",
            token=tok,
            json_body={"payments": [{"method": "cash", "amount": 1000}]},
        )
        assert_status(r_can, 400, "pay cancelled order")

    def tc_076() -> None:
        orig = get_settings(ctx)
        try:
            set_vat_percent(ctx, 10, orig)
            draft = _open_draft("TR01", 2)  # 90,000 subtotal
            # Apply discount fixed 10,000 at pay time -> 80,000 -> VAT 10% = 8,000 -> 88,000
            r = ctx.client.request(
                "POST",
                f"/api/orders/{draft['id']}/pay",
                token=_tokens()["cashier"],
                json_body={
                    "discount_type": "fixed",
                    "discount_value": 10000,
                    "payments": [{"method": "bank_transfer", "amount": 88000}],
                },
            )
            assert_status(r, 200, "apply discount during /pay")
            assert_eq(r.json_body["discount_amount"], 10000)
            assert_eq(r.json_body["vat_amount"], 8000)
            assert_eq(r.json_body["total_amount"], 88000)
        finally:
            restore_settings(ctx, orig)

    def tc_077() -> None:
        bal = get_cash_ledger(ctx)["current_balance"]
        steps = [
            ("CF01", 1, "cash"),
            ("CF02", 1, "bank_transfer"),
            ("TR01", 1, "split"),
            ("BK01", 1, "cash"),
        ]
        for sku, qty, kind in steps:
            d = _open_draft(sku, qty)
            tot = d["total_amount"]
            if kind == "cash":
                pays = [{"method": "cash", "amount": tot, "cash_received": tot}]
                bal += tot
            elif kind == "bank_transfer":
                pays = [{"method": "bank_transfer", "amount": tot}]
            else:
                cash_p = tot // 2
                pays = [
                    {"method": "cash", "amount": cash_p, "cash_received": cash_p},
                    {"method": "ewallet", "amount": tot - cash_p},
                ]
                bal += cash_p
            r = ctx.client.request("POST", f"/api/orders/{d['id']}/pay", token=_tokens()["cashier"], json_body={"payments": pays})
            assert_status(r, 200)
            assert_eq(get_cash_ledger(ctx)["current_balance"], bal, f"Sau bước {kind}, balance phải khớp")

        ledger = get_cash_ledger(ctx, query={"page": 1, "page_size": 10})
        def _parse_ts(val: str) -> str:
            # Normalize fractional seconds to 6 digits so ISO-8601 strings compare cleanly across drivers
            if "." in val and val.endswith("Z"):
                head, frac = val[:-1].split(".", 1)
                return f"{head}.{frac.ljust(9, '0')[:9]}Z"
            return val.replace("+00:00", "Z")
        ts_list = [_parse_ts(x["created_at"]) for x in ledger["items"]]
        assert_eq(ts_list, sorted(ts_list, reverse=True), "Sổ cái phải sắp xếp created_at DESC")
        assert_eq(ledger["items"][0]["running_balance"], ledger["current_balance"])

    def tc_078() -> None:
        base_bal = get_cash_ledger(ctx)["current_balance"]
        menu = get_pos_menu(ctx)
        cf01 = find_product_by_sku(menu, "CF01")
        sample = _open_draft("CF01", 1)
        unit_total = sample["total_amount"]
        cancel_if_open(ctx, sample["id"])

        tok = _tokens()["cashier"]
        workers = 6

        def _create_and_pay(_idx: int):
            return ctx.client.request(
                "POST",
                "/api/orders",
                token=tok,
                json_body={
                    "channel": "take_away",
                    "items": [{"product_id": cf01["id"], "quantity": 1}],
                    "payments": [{"method": "cash", "amount": unit_total, "cash_received": unit_total}],
                },
            )

        with ThreadPoolExecutor(max_workers=workers) as ex:
            responses = list(ex.map(_create_and_pay, range(workers)))

        failures = [
            (r.status, r.raw_body.decode("utf-8", errors="replace")[:200])
            for r in responses
            if r.status != 201
        ]
        assert_true(
            not failures,
            f"Phát hiện lỗi concurrency khi tạo & thanh toán song song ({len(failures)}/{workers} lỗi): {failures}",
        )
        invoices = [r.json_body["invoice_number"] for r in responses]
        assert_eq(len(set(invoices)), workers, f"Trùng invoice_number khi chạy song song: {invoices}")
        ledger = get_cash_ledger(ctx)
        assert_eq(
            ledger["current_balance"],
            base_bal + workers * unit_total,
            "running_balance bị lệch sau khi thanh toán song song",
        )

    def tc_079() -> None:
        z = create_qa_zone(ctx, "Zone Cancel QA")
        tbl = create_qa_table(ctx, z["id"], "Bàn Cancel")
        d = _open_draft("CF01", 1, table_id=tbl["id"])
        tok = _tokens()["cashier"]
        base_bal = get_cash_ledger(ctx)["current_balance"]

        bad = ctx.client.request("POST", f"/api/orders/{d['id']}/cancel", token=tok, json_body={"reason": "   "})
        assert_status(bad, 400, "cancel without reason")

        ok = ctx.client.request("POST", f"/api/orders/{d['id']}/cancel", token=tok, json_body={"reason": "Khách rời đi"})
        assert_status(ok, 200, "cancel open order")
        assert_eq(ok.json_body["status"], "cancelled")
        assert_eq(ok.json_body["cancelled_reason"], "Khách rời đi")
        assert_eq(get_cash_ledger(ctx)["current_balance"], base_bal, "Hủy đơn không được ghi cash_ledger")

        tbl_after = ctx.client.request("GET", f"/api/tables/{tbl['id']}", token=tok)
        assert_eq(tbl_after.json_body["status"], "available", "Hủy đơn phải giải phóng bàn")

        # Cannot cancel again
        again = ctx.client.request("POST", f"/api/orders/{d['id']}/cancel", token=tok, json_body={"reason": "Lần 2"})
        assert_status(again, 400, "cancel already cancelled")

        # Cannot cancel paid order
        if "cash_order" in state:
            paid_can = ctx.client.request(
                "POST",
                f"/api/orders/{state['cash_order']['id']}/cancel",
                token=tok,
                json_body={"reason": "Thử hủy đơn đã trả"},
            )
            assert_status(paid_can, 400, "cancel paid order")

    def tc_080() -> None:
        oid = state["cash_order"]["id"] if "cash_order" in state else "dummy"
        assert_status(ctx.client.request("POST", f"/api/orders/{oid}/refund", json_body={"reason": "No auth"}), 401)
        for role in ("cashier", "barista"):
            resp = ctx.client.request(
                "POST",
                f"/api/orders/{oid}/refund",
                token=_tokens()[role],
                json_body={"reason": "Không đủ quyền"},
            )
            assert_status(resp, 403, f"{role} refund forbidden")

    def tc_081() -> None:
        o = state.get("cash_order")
        if o is None:
            raise SkipTest("Thiếu cash_order từ TC-P1-069")
        base_bal = get_cash_ledger(ctx)["current_balance"]
        m_tok = _tokens()["manager"]

        bad = ctx.client.request("POST", f"/api/orders/{o['id']}/refund", token=m_tok, json_body={"reason": "  "})
        assert_status(bad, 400, "refund requires reason")

        r = ctx.client.request("POST", f"/api/orders/{o['id']}/refund", token=m_tok, json_body={"reason": f"Hoàn toàn phần QA {ctx.run_id}"})
        assert_status(r, 200, "manager refund pure cash order")
        assert_eq(r.json_body["status"], "refunded")
        ref_entries = [e for e in r.json_body["cash_ledger_entries"] if e["entry_type"] == "refund_cash"]
        assert_eq(len(ref_entries), 1)
        e = ref_entries[0]
        amt = o["total_amount"]
        assert_eq(e["cash_due"], amt)
        assert_eq(e["cash_received"], 0)
        assert_eq(e["change_given"], 0)
        assert_eq(e["net_cash_delta"], -amt)
        assert_eq(e["running_balance"], base_bal - amt)
        assert_eq(get_cash_ledger(ctx)["current_balance"], base_bal - amt)

    def tc_082() -> None:
        o = state.get("split_order")
        if o is None:
            raise SkipTest("Thiếu split_order từ TC-P1-072")
        cash_part = state["split_cash_part"]
        base_bal = get_cash_ledger(ctx)["current_balance"]

        r = ctx.client.request(
            "POST",
            f"/api/orders/{o['id']}/refund",
            token=_tokens()["admin"],
            json_body={"reason": f"Hoàn split QA {ctx.run_id}"},
        )
        assert_status(r, 200, "refund split payment order")
        assert_eq(r.json_body["status"], "refunded")
        ref_entries = [e for e in r.json_body["cash_ledger_entries"] if e["entry_type"] == "refund_cash"]
        assert_eq(len(ref_entries), 1)
        assert_eq(ref_entries[0]["net_cash_delta"], -cash_part, "Chỉ đảo đúng phần tiền mặt của Split Payment")
        assert_eq(get_cash_ledger(ctx)["current_balance"], base_bal - cash_part)

    def tc_083() -> None:
        o = state.get("bank_order")
        if o is None:
            raise SkipTest("Thiếu bank_order từ TC-P1-074")
        base_bal = get_cash_ledger(ctx)["current_balance"]
        r = ctx.client.request(
            "POST",
            f"/api/orders/{o['id']}/refund",
            token=_tokens()["admin"],
            json_body={"reason": "Hoàn chuyển khoản"},
        )
        assert_status(r, 200, "refund bank_transfer order")
        assert_eq(r.json_body["status"], "refunded")
        assert_eq(len(r.json_body["cash_ledger_entries"]), 0, "Hoàn đơn thuần chuyển khoản không sinh refund_cash")
        assert_eq(get_cash_ledger(ctx)["current_balance"], base_bal)

    def tc_084() -> None:
        adm = _tokens()["admin"]
        if "cash_order" in state:
            r_dup = ctx.client.request("POST", f"/api/orders/{state['cash_order']['id']}/refund", token=adm, json_body={"reason": "Hoàn lần 2"})
            assert_status(r_dup, 400, "double refund")

        d = _open_draft("CF01", 1)
        try:
            r_open = ctx.client.request("POST", f"/api/orders/{d['id']}/refund", token=adm, json_body={"reason": "Hoàn đơn open"})
            assert_status(r_open, 400, "refund open order")
        finally:
            cancel_if_open(ctx, d["id"])
        r_can = ctx.client.request("POST", f"/api/orders/{d['id']}/refund", token=adm, json_body={"reason": "Hoàn đơn huỷ"})
        assert_status(r_can, 400, "refund cancelled order")

    def tc_085() -> None:
        today = vn_today_str()
        ledger = get_cash_ledger(ctx, query={"date": today, "page_size": 100})
        assert_eq(
            ledger["period_net_delta"],
            ledger["total_cash_in"] - ledger["total_cash_refund"] + ledger["total_adjustment"],
        )

        # Filter by refund_cash & Vietnamese search note
        ref_q = get_cash_ledger(
            ctx,
            query={"entry_type": "refund_cash", "search": f"hoàn toàn phần qa {ctx.run_id.lower()}"},
        )
        assert_true(ref_q["total"] >= 1, "Lọc refund_cash + search tiếng Việt khác hoa/thường phải tìm thấy")
        assert_eq(ref_q["items"][0]["entry_type"], "refund_cash")

        if "split_order" in state:
            inv = state["split_order"]["invoice_number"]
            by_inv = get_cash_ledger(ctx, query={"invoice_number": inv.lower()})
            assert_eq(by_inv["total"], 2, "Hóa đơn split đã hoàn phải có 2 bút toán (sale_cash + refund_cash)")

        cashier_id = ctx.demo_users["cashier"]["id"]
        by_cashier = get_cash_ledger(ctx, query={"cashier_id": cashier_id, "date": today})
        assert_true(
            all(x["cashier_id"] == cashier_id for x in by_cashier["items"]),
            "Lọc theo cashier_id phải chỉ trả bút toán của đúng thu ngân",
        )

        bad_type = ctx.client.request("GET", "/api/cash-ledger", token=_tokens()["admin"], query={"entry_type": "wire"})
        assert_status(bad_type, 400, "invalid cash_ledger entry_type")
        bad_date = ctx.client.request("GET", "/api/cash-ledger", token=_tokens()["admin"], query={"date": "invalid"})
        assert_status(bad_date, 400, "invalid cash_ledger date")

    def tc_086() -> None:
        assert_status(ctx.client.request("GET", "/api/cash-ledger"), 401, "unauth cash-ledger")
        assert_status(ctx.client.request("GET", "/api/cash-ledger", token=_tokens()["barista"]), 403, "barista cash-ledger")
        for role in ("cashier", "manager", "admin"):
            assert_status(ctx.client.request("GET", "/api/cash-ledger", token=_tokens()[role]), 200, f"{role} cash-ledger")

    def tc_087() -> None:
        if ctx.mode != "spawned" or ctx.db_path is None:
            raise SkipTest("Chỉ chạy ở chế độ Spawned SQLite cô lập")
        with open_sqlite_readonly(ctx.db_path) as conn:
            total_delta = int(conn.execute("SELECT COALESCE(SUM(net_cash_delta), 0) FROM cash_ledger").fetchone()[0])
            head = conn.execute("SELECT running_balance FROM cash_ledger ORDER BY created_at DESC, id DESC LIMIT 1").fetchone()
            assert_true(head is not None, "Bảng cash_ledger không được rỗng")
            assert_eq(int(head[0]), total_delta, "running_balance dòng mới nhất phải khớp SUM(net_cash_delta)")
            assert_eq(get_cash_ledger(ctx)["current_balance"], total_delta)

            # Verify no physical deletion of cancelled/refunded orders
            statuses = {r[0] for r in conn.execute("SELECT DISTINCT status FROM orders").fetchall()}
            assert_true({"paid", "cancelled", "refunded"}.issubset(statuses), f"Thiếu status trong orders: {statuses}")

    def tc_088() -> None:
        actions = {log["action"] for log in iter_all_audit_logs(ctx.client, _tokens()["admin"])}
        for required in ("order.create", "order.create_and_pay", "order.pay", "order.cancel", "order.refund"):
            assert_true(required in actions, f"Thiếu audit action '{required}'")
        refund_logs = [
            log for log in iter_all_audit_logs(ctx.client, _tokens()["admin"]) if log["action"] == "order.refund"
        ]
        assert_true(len(refund_logs) >= 1, "Phải có ít nhất 1 log order.refund")
        assert_true("refunded_cash_amount" in refund_logs[0]["details_json"], "Log order.refund phải ghi refunded_cash_amount")

    runner.run("TC-P1-069", group, "Thanh toán thuần tiền mặt ghi đúng payments & cash_ledger (sale_cash)", tc_069)
    runner.run("TC-P1-070", group, "Thanh toán tiền mặt đủ không thối (change_given=0)", tc_070)
    runner.run("TC-P1-071", group, "Chặn cash_received < amount (400), không đổi trạng thái/sổ cái", tc_071)
    runner.run("TC-P1-072", group, "Split Payment (tiền mặt + VietQR + thẻ): chỉ tiền mặt vào cash_ledger", tc_072)
    runner.run("TC-P1-073", group, "Chặn Split Payment lệch tổng / method sai / rỗng (400 rollback sạch)", tc_073)
    runner.run("TC-P1-074", group, "Thanh toán thuần bank_transfer / card / ewallet không ghi cash_ledger", tc_074)
    runner.run("TC-P1-075", group, "Chặn thanh toán đơn rỗng / đơn đã paid / đơn đã cancelled", tc_075)
    runner.run("TC-P1-076", group, "Áp dụng giảm giá ngay trong payload POST /api/orders/{id}/pay", tc_076)
    runner.run("TC-P1-077", group, "Cộng dồn running_balance chính xác qua chuỗi hóa đơn hỗn hợp", tc_077)
    runner.run("TC-P1-078", group, "Concurrency: 6 hóa đơn tiền mặt song song không trùng mã & lệch quỹ", tc_078)
    runner.run("TC-P1-079", group, "Hủy đơn open bắt buộc lý do, giải phóng bàn, không ghi cash_ledger", tc_079)
    runner.run("TC-P1-080", group, "RBAC hoàn tiền: unauth 401, cashier & barista 403", tc_080)
    runner.run("TC-P1-081", group, "Hoàn tiền đơn thuần tiền mặt bởi manager sinh refund_cash âm", tc_081)
    runner.run("TC-P1-082", group, "Hoàn tiền đơn Split Payment chỉ đảo đúng phần tiền mặt", tc_082)
    runner.run("TC-P1-083", group, "Hoàn tiền đơn thuần bank_transfer không sinh refund_cash", tc_083)
    runner.run("TC-P1-084", group, "Chặn hoàn tiền 2 lần & hoàn tiền đơn open/cancelled (400)", tc_084)
    runner.run("TC-P1-085", group, "Lọc GET /api/cash-ledger theo ngày/loại/invoice/cashier/tiếng Việt", tc_085)
    runner.run("TC-P1-086", group, "RBAC GET /api/cash-ledger (barista 403, cashier/manager/admin 200)", tc_086)
    runner.run("TC-P1-087", group, "Bất biến DB SQLite & SUM(net_cash_delta) == running_balance", tc_087)
    runner.run("TC-P1-088", group, "Audit logs ghi nhận order.create/pay/cancel/refund", tc_088)
