"""TC-P6-027..038: Staff QR approval/rejection, table merge/new order, KDS integration & SSE."""

from __future__ import annotations

import re
import time
from typing import Any, Dict

from common import (
    SseStreamClient,
    TestContext,
    TestRunner,
    assert_eq,
    assert_error_json,
    assert_status,
    assert_true,
    create_qa_category,
    create_qa_product,
    create_qa_table,
    create_qa_zone,
    get_table_by_id,
    vn_invoice_prefix,
)


def _submit_qr(ctx: TestContext, qr_token: str, product_id: str, qty: int = 1, customer_name: str = "Khách QA6") -> Dict[str, Any]:
    r = ctx.client.request(
        "POST",
        f"/api/public/qr/{qr_token}/orders",
        json_body={
            "customer_name": customer_name,
            "customer_phone": "0912345678",
            "notes": "Ghi chú QA6",
            "items": [{"product_id": product_id, "quantity": qty}],
        },
    )
    assert_status(r, 201, "submit QR order helper")
    return r.json_body


def run(runner: TestRunner, ctx: TestContext) -> None:
    group = "QR Approval & POS/KDS"
    state: Dict[str, Any] = {}

    def _ensure_fixtures() -> Dict[str, Any]:
        if state.get("ready"):
            return state
        zone = create_qa_zone(ctx, "Approve")
        table_new = create_qa_table(ctx, zone["id"], "NewOrd", capacity=4)
        table_merge = create_qa_table(ctx, zone["id"], "MergeOrd", capacity=4)
        table_reject = create_qa_table(ctx, zone["id"], "RejectOrd", capacity=4)
        table_oos = create_qa_table(ctx, zone["id"], "OosOrd", capacity=4)
        cat = create_qa_category(ctx, "Appr")
        prod_a = create_qa_product(ctx, cat["id"], "A1", name=f"Cà Phê Đá QA6 {ctx.run_id[:4]}", base_price=30_000)
        prod_b = create_qa_product(ctx, cat["id"], "B1", name=f"Bánh Croissant QA6 {ctx.run_id[:4]}", base_price=45_000)
        prod_oos = create_qa_product(ctx, cat["id"], "O1", name=f"Trà Hết Sau QA6 {ctx.run_id[:4]}", base_price=25_000)
        state.update(
            {
                "ready": True,
                "zone": zone,
                "table_new": table_new,
                "table_merge": table_merge,
                "table_reject": table_reject,
                "table_oos": table_oos,
                "prod_a": prod_a,
                "prod_b": prod_b,
                "prod_oos": prod_oos,
            }
        )
        return state

    def tc_027() -> None:
        f = _ensure_fixtures()
        req = _submit_qr(ctx, f["table_new"]["qr_token"], f["prod_a"]["id"], qty=2, customer_name="Khách A")
        f["req_new"] = req
        tokens = ctx.ensure_demo_tokens()

        # Unauthenticated -> 401
        assert_status(ctx.client.request("GET", "/api/qr-orders"), 401, "list unauth")
        assert_status(ctx.client.request("POST", f"/api/qr-orders/{req['id']}/approve"), 401, "approve unauth")
        assert_status(
            ctx.client.request("POST", f"/api/qr-orders/{req['id']}/reject", json_body={"reason": "x"}),
            401,
            "reject unauth",
        )
        # Barista -> 403 on all staff QR routes
        assert_status(ctx.client.request("GET", "/api/qr-orders", token=tokens["barista"]), 403, "list barista")
        assert_status(
            ctx.client.request("POST", f"/api/qr-orders/{req['id']}/approve", token=tokens["barista"]),
            403,
            "approve barista",
        )
        assert_status(
            ctx.client.request(
                "POST",
                f"/api/qr-orders/{req['id']}/reject",
                token=tokens["barista"],
                json_body={"reason": "Không có quyền"},
            ),
            403,
            "reject barista",
        )
        # Admin, manager, cashier -> 200 on list
        for role in ("admin", "manager", "cashier"):
            r = ctx.client.request("GET", "/api/qr-orders", token=tokens[role], query={"status": "pending"})
            assert_status(r, 200, f"list {role}")

    def tc_028() -> None:
        f = _ensure_fixtures()
        cashier_tok = ctx.ensure_demo_tokens()["cashier"]
        r_bad = ctx.client.request("GET", "/api/qr-orders", token=cashier_tok, query={"status": "unknown"})
        assert_status(r_bad, 400, "invalid status filter")
        assert_error_json(r_bad, "invalid status filter")

        # Create a second pending request on table_reject so we can verify FIFO order
        req_rej = _submit_qr(ctx, f["table_reject"]["qr_token"], f["prod_b"]["id"], qty=1, customer_name="Khách Reject")
        f["req_reject"] = req_rej
        r_pend = ctx.client.request("GET", "/api/qr-orders", token=cashier_tok, query={"status": "pending"})
        assert_status(r_pend, 200, "list pending FIFO")
        items = r_pend.json_body
        created_times = [x["created_at"] for x in items]
        assert_eq(created_times, sorted(created_times), "Danh sách pending phải sắp xếp FIFO (ASC)")
        ids = [x["id"] for x in items]
        assert_true(f["req_new"]["id"] in ids and req_rej["id"] in ids, "Thiếu request mới trong queue pending")

    def tc_029() -> None:
        f = _ensure_fixtures()
        cashier_tok = ctx.ensure_demo_tokens()["cashier"]
        req_new = f["req_new"]
        assert_eq(get_table_by_id(ctx, f["table_new"]["id"])["status"], "available", "Bàn phải ban đầu available")

        # Listen SSE for TC-P6-031 concurrently in same action so we don't duplicate
        with SseStreamClient(ctx.base_url, bearer_token=ctx.ensure_demo_tokens()["barista"]) as sse:
            assert_eq(sse.status, 200, "SSE connect")
            sse.wait_for_event("connected", timeout=2.0)
            t0 = time.monotonic()
            r_app = ctx.client.request("POST", f"/api/qr-orders/{req_new['id']}/approve", token=cashier_tok)
            assert_status(r_app, 200, "approve Scenario A (empty table)")
            body = r_app.json_body
            f["approve_a_resp"] = body
            evt_rev = sse.wait_for_event(
                "qr_order.reviewed",
                timeout=2.5,
                predicate=lambda e: isinstance(e.json, dict)
                and e.json.get("data", {}).get("request_id") == req_new["id"],
            )
            evt_ord = sse.wait_for_event(
                "order.created",
                timeout=2.5,
                predicate=lambda e: isinstance(e.json, dict)
                and e.json.get("data", {}).get("order_id") == body["order"]["order"]["id"],
            )
            f["approve_a_sse"] = (evt_rev, evt_ord, time.monotonic() - t0)

        assert_eq(body["created_new_order"], True, "Kịch bản A phải created_new_order=true")
        ord_hdr = body["order"]["order"]
        inv_prefix = vn_invoice_prefix()
        assert_true(
            re.match(rf"^{re.escape(inv_prefix)}\d{{4}}$", ord_hdr["invoice_number"]) is not None,
            f"Sai định dạng mã hóa đơn {inv_prefix}xxxx: {ord_hdr['invoice_number']!r}",
        )
        assert_eq(ord_hdr["channel"], "dine_in", "Đơn duyệt QR phải dine_in")
        assert_eq(ord_hdr["status"], "open", "Đơn mới duyệt phải status=open")
        assert_eq(ord_hdr["table_id"], f["table_new"]["id"], "Sai table_id trên đơn")
        assert_eq(ord_hdr["subtotal"], 60_000, "Subtotal phải = 2 * 30,000 = 60,000")
        assert_eq(body["request"]["status"], "approved", "request.status phải approved")
        assert_eq(body["request"]["approved_order_id"], ord_hdr["id"], "approved_order_id phải trỏ đúng đơn mới")
        assert_eq(get_table_by_id(ctx, f["table_new"]["id"])["status"], "occupied", "Bàn phải chuyển occupied")

    def tc_030() -> None:
        f = _ensure_fixtures()
        barista_tok = ctx.ensure_demo_tokens()["barista"]
        ord_id = f["approve_a_resp"]["order"]["order"]["id"]
        inv_no = f["approve_a_resp"]["order"]["order"]["invoice_number"]
        req_id = f["req_new"]["id"]

        r_kds = ctx.client.request("GET", "/api/kds/queue", token=barista_tok)
        assert_status(r_kds, 200, "GET /api/kds/queue")
        kds_ids = [c["id"] for c in r_kds.json_body]
        assert_true(ord_id in kds_ids, "Đơn duyệt từ QR phải xuất hiện trên KDS queue")

        r_poll = ctx.client.request("GET", f"/api/public/qr/{f['table_new']['qr_token']}/requests/{req_id}")
        assert_status(r_poll, 200, "Khách poll sau duyệt A")
        assert_eq(r_poll.json_body["status"], "approved", "Khách poll phải thấy approved")
        assert_eq(r_poll.json_body["invoice_number"], inv_no, "Khách poll phải thấy đúng invoice_number")

    def tc_031() -> None:
        f = _ensure_fixtures()
        evt_rev, evt_ord, elapsed = f["approve_a_sse"]
        ord_id = f["approve_a_resp"]["order"]["order"]["id"]
        inv_no = f["approve_a_resp"]["order"]["order"]["invoice_number"]
        assert_true(elapsed < 2.5, f"SSE duyệt A trễ quá lâu: {elapsed:.2f}s")
        assert_eq(evt_rev.json["data"].get("status"), "approved", "qr_order.reviewed status sai")
        assert_eq(evt_rev.json["data"].get("created_new_order"), True, "created_new_order sai")
        assert_eq(evt_rev.json["data"].get("approved_order_id"), ord_id, "approved_order_id SSE sai")
        assert_eq(evt_rev.json["data"].get("invoice_number"), inv_no, "invoice_number SSE sai")
        assert_eq(evt_ord.json["data"].get("invoice_number"), inv_no, "order.created invoice_number sai")

    def tc_032() -> None:
        f = _ensure_fixtures()
        cashier_tok = ctx.ensure_demo_tokens()["cashier"]
        tid = f["table_merge"]["id"]
        # Open an initial dine-in order on table_merge
        r_init = ctx.client.request(
            "POST",
            "/api/orders",
            token=cashier_tok,
            json_body={
                "channel": "dine_in",
                "table_id": tid,
                "items": [{"product_id": f["prod_a"]["id"], "quantity": 1}],
            },
        )
        assert_status(r_init, 201, "create open order on table_merge")
        open_order_id = r_init.json_body["order"]["id"]
        open_invoice = r_init.json_body["order"]["invoice_number"]
        initial_subtotal = r_init.json_body["order"]["subtotal"]
        assert_eq(initial_subtotal, 30_000, "Initial subtotal phải 30,000")

        req_m = _submit_qr(ctx, f["table_merge"]["qr_token"], f["prod_b"]["id"], qty=2, customer_name="Khách Gọi Thêm")
        f["req_merge"] = req_m

        with SseStreamClient(ctx.base_url, bearer_token=ctx.ensure_demo_tokens()["barista"]) as sse:
            assert_eq(sse.status, 200, "SSE connect")
            sse.wait_for_event("connected", timeout=2.0)
            t0 = time.monotonic()
            r_app = ctx.client.request("POST", f"/api/qr-orders/{req_m['id']}/approve", token=cashier_tok)
            assert_status(r_app, 200, "approve Scenario B (merge into open order)")
            body = r_app.json_body
            f["approve_b_resp"] = body
            evt_rev = sse.wait_for_event(
                "qr_order.reviewed",
                timeout=2.5,
                predicate=lambda e: isinstance(e.json, dict)
                and e.json.get("data", {}).get("request_id") == req_m["id"],
            )
            evt_upd = sse.wait_for_event(
                "order.items_updated",
                timeout=2.5,
                predicate=lambda e: isinstance(e.json, dict)
                and e.json.get("data", {}).get("order_id") == open_order_id,
            )
            f["approve_b_sse"] = (evt_rev, evt_upd, time.monotonic() - t0)

        assert_eq(body["created_new_order"], False, "Kịch bản B phải created_new_order=false (gộp đơn)")
        assert_eq(body["order"]["order"]["id"], open_order_id, "Phải gộp vào chính đơn open cũ")
        assert_eq(body["order"]["order"]["invoice_number"], open_invoice, "Không được tạo mã hóa đơn thứ 2")
        assert_eq(body["order"]["order"]["subtotal"], 30_000 + 90_000, "Subtotal sau gộp phải = 120,000")
        assert_eq(body["request"]["approved_order_id"], open_order_id, "approved_order_id phải trỏ đúng đơn cũ")

        # Confirm only 1 open order exists on table_merge
        r_list = ctx.client.request(
            "GET",
            "/api/orders",
            token=cashier_tok,
            query={"table_id": tid, "status": "open"},
        )
        assert_status(r_list, 200, "list open orders on table_merge")
        assert_eq(r_list.json_body["total"], 1, "Bàn gộp chỉ được có đúng 1 đơn open")

    def tc_033() -> None:
        f = _ensure_fixtures()
        evt_rev, evt_upd, elapsed = f["approve_b_sse"]
        open_order_id = f["approve_b_resp"]["order"]["order"]["id"]
        assert_true(elapsed < 2.5, f"SSE duyệt B trễ quá lâu: {elapsed:.2f}s")
        assert_eq(evt_rev.json["data"].get("status"), "approved", "qr_order.reviewed status sai")
        assert_eq(evt_rev.json["data"].get("created_new_order"), False, "created_new_order phải false")
        assert_eq(evt_upd.json["data"].get("order_id"), open_order_id, "order.items_updated order_id sai")
        assert_eq(evt_upd.json["data"].get("item_count"), 2, "item_count sau gộp phải là 2")

    def tc_034() -> None:
        f = _ensure_fixtures()
        mgr_tok = ctx.ensure_demo_tokens()["manager"]
        req_id = f["req_new"]["id"]
        r_dup_app = ctx.client.request("POST", f"/api/qr-orders/{req_id}/approve", token=mgr_tok)
        assert_status(r_dup_app, 409, "Duyệt lại yêu cầu đã approved phải 409")
        assert_error_json(r_dup_app, "duplicate approve")

        r_dup_rej = ctx.client.request(
            "POST",
            f"/api/qr-orders/{req_id}/reject",
            token=mgr_tok,
            json_body={"reason": "Cố từ chối sau khi đã duyệt"},
        )
        assert_status(r_dup_rej, 409, "Từ chối yêu cầu đã approved phải 409")
        assert_status(
            ctx.client.request("POST", "/api/qr-orders/nonexistent-qr-qa6/approve", token=mgr_tok),
            404,
            "approve ID lạ phải 404",
        )

    def tc_035() -> None:
        f = _ensure_fixtures()
        mgr_tok = ctx.ensure_demo_tokens()["manager"]
        req_rej = f["req_reject"]

        for bad_reason in ("", "   "):
            r_bad = ctx.client.request(
                "POST",
                f"/api/qr-orders/{req_rej['id']}/reject",
                token=mgr_tok,
                json_body={"reason": bad_reason},
            )
            assert_status(r_bad, 400, f"reject reason trống ({bad_reason!r}) phải 400")
            assert_error_json(r_bad, "empty reject reason")

        reason_txt = "Bàn này đã có khách đặt trước"
        with SseStreamClient(ctx.base_url, bearer_token=ctx.ensure_demo_tokens()["cashier"]) as sse:
            assert_eq(sse.status, 200, "SSE connect")
            sse.wait_for_event("connected", timeout=2.0)
            t0 = time.monotonic()
            r_rej = ctx.client.request(
                "POST",
                f"/api/qr-orders/{req_rej['id']}/reject",
                token=mgr_tok,
                json_body={"reason": reason_txt},
            )
            assert_status(r_rej, 200, "reject valid reason")
            evt_rev = sse.wait_for_event(
                "qr_order.reviewed",
                timeout=2.5,
                predicate=lambda e: isinstance(e.json, dict)
                and e.json.get("data", {}).get("request_id") == req_rej["id"],
            )
            f["reject_sse"] = (evt_rev, time.monotonic() - t0, reason_txt)

        assert_eq(r_rej.json_body["status"], "rejected", "status phải rejected")
        assert_eq(r_rej.json_body["reject_reason"], reason_txt, "reject_reason sai")

        r_poll = ctx.client.request("GET", f"/api/public/qr/{f['table_reject']['qr_token']}/requests/{req_rej['id']}")
        assert_status(r_poll, 200, "Khách poll sau reject")
        assert_eq(r_poll.json_body["status"], "rejected", "Khách poll phải thấy rejected")
        assert_eq(r_poll.json_body["reject_reason"], reason_txt, "Khách poll phải thấy reject_reason")

    def tc_036() -> None:
        f = _ensure_fixtures()
        evt_rev, elapsed, reason_txt = f["reject_sse"]
        assert_true(elapsed < 2.5, f"SSE reject trễ quá lâu: {elapsed:.2f}s")
        data = evt_rev.json["data"]
        assert_eq(data.get("status"), "rejected", "SSE status phải rejected")
        assert_eq(data.get("reject_reason"), reason_txt, "SSE reject_reason sai")

    def tc_037() -> None:
        f = _ensure_fixtures()
        admin_tok = ctx.ensure_demo_tokens()["admin"]
        req_id = f["req_reject"]["id"]
        assert_status(
            ctx.client.request("POST", f"/api/qr-orders/{req_id}/approve", token=admin_tok),
            409,
            "Duyệt yêu cầu đã rejected phải 409",
        )
        assert_status(
            ctx.client.request(
                "POST",
                f"/api/qr-orders/{req_id}/reject",
                token=admin_tok,
                json_body={"reason": "Từ chối lần 2"},
            ),
            409,
            "Từ chối lại yêu cầu đã rejected phải 409",
        )

    def tc_038() -> None:
        f = _ensure_fixtures()
        admin_tok = ctx.ensure_demo_tokens()["admin"]
        req_oos = _submit_qr(ctx, f["table_oos"]["qr_token"], f["prod_oos"]["id"], qty=1, customer_name="Khách OOS Sau")
        r_upd = ctx.client.request(
            "PATCH",
            f"/api/products/{f['prod_oos']['id']}/status",
            token=admin_tok,
            json_body={"status": "out_of_stock"},
        )
        assert_status(r_upd, 200, "mark product out_of_stock after QR submit")
        r_app = ctx.client.request("POST", f"/api/qr-orders/{req_oos['id']}/approve", token=admin_tok)
        assert_status(r_app, 400, "approve phải 400 khi món đã out_of_stock")
        assert_error_json(r_app, "approve out_of_stock")

        r_poll = ctx.client.request("GET", f"/api/public/qr/{f['table_oos']['qr_token']}/requests/{req_oos['id']}")
        assert_status(r_poll, 200, "poll request OOS")
        assert_eq(r_poll.json_body["status"], "pending", "Request bị chặn do OOS phải vẫn giữ status=pending")

    runner.run("TC-P6-027", group, "RBAC /api/qr-orders* (barista 403; admin/manager/cashier OK)", tc_027)
    runner.run("TC-P6-028", group, "Lọc ?status=, FIFO pending & invalid filter 400", tc_028)
    runner.run("TC-P6-029", group, "Kịch bản A: duyệt QR bàn trống mở đơn dine_in mới & đổi occupied", tc_029)
    runner.run("TC-P6-030", group, "KDS queue & khách poll thấy approved + invoice_number (Kịch bản A)", tc_030)
    runner.run("TC-P6-031", group, "SSE qr_order.reviewed + order.created (Kịch bản A)", tc_031)
    runner.run("TC-P6-032", group, "Kịch bản B: duyệt QR trên bàn có đơn open gộp món không tạo đơn 2", tc_032)
    runner.run("TC-P6-033", group, "SSE qr_order.reviewed + order.items_updated (Kịch bản B)", tc_033)
    runner.run("TC-P6-034", group, "Chặn duyệt/từ chối lại yêu cầu đã approved (409) & ID lạ (404)", tc_034)
    runner.run("TC-P6-035", group, "Từ chối QR bắt buộc reason (400), khách poll thấy reject_reason", tc_035)
    runner.run("TC-P6-036", group, "SSE qr_order.reviewed (status=rejected, reject_reason)", tc_036)
    runner.run("TC-P6-037", group, "Chặn duyệt/từ chối lại yêu cầu đã rejected (409)", tc_037)
    runner.run("TC-P6-038", group, "Tái xác minh tồn kho món khi duyệt (món OOS trả 400, giữ pending)", tc_038)
