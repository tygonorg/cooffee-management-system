"""TC-P2-023..034: Realtime SSE stream authentication, headers & < 2s event delivery."""

from __future__ import annotations

import time
from typing import Any, Dict

from common import (
    SkipTest,
    SseStreamClient,
    TestContext,
    TestRunner,
    alloc_name,
    assert_eq,
    assert_status,
    assert_true,
    cancel_if_open,
    close_shift_safely,
    ensure_qa_user,
    get_pos_menu,
    get_product_min_order_item,
    pick_simple_product,
    sign_hs256_jwt,
    tamper_jwt_payload,
)


def run(runner: TestRunner, ctx: TestContext) -> None:
    group = "Realtime SSE"
    state: Dict[str, Any] = {}

    def tc_023() -> None:
        with SseStreamClient(ctx.base_url) as s_none:
            assert_eq(s_none.status, 401, "SSE thiếu token phải trả 401")
        with SseStreamClient(ctx.base_url, query_token="   ") as s_empty:
            assert_eq(s_empty.status, 401, "SSE query token rỗng phải trả 401")
        with SseStreamClient(ctx.base_url, bearer_token="not.a.valid.jwt") as s_bad:
            assert_eq(s_bad.status, 401, "SSE Bearer token rác phải trả 401")
        barista_tok = ctx.ensure_demo_tokens()["barista"]
        tampered = tamper_jwt_payload(barista_tok, {"role": "admin"})
        with SseStreamClient(ctx.base_url, query_token=tampered) as s_tamp:
            assert_eq(s_tamp.status, 401, "SSE query token bị sửa chữ ký phải trả 401")

    def tc_024() -> None:
        if not ctx.jwt_secret:
            raise SkipTest("Cần --jwt-secret (hoặc chế độ spawned) để ký JWT hết hạn.")
        me_resp = ctx.client.request("GET", "/api/auth/me", token=ctx.ensure_demo_tokens()["barista"])
        assert_status(me_resp, 200, "GET /api/auth/me")
        now = int(time.time())
        expired_tok = sign_hs256_jwt(
            {
                "sub": me_resp.json_body["id"],
                "role": "barista",
                "iat": now - 7200,
                "exp": now - 3600,
            },
            ctx.jwt_secret,
        )
        with SseStreamClient(ctx.base_url, bearer_token=expired_tok) as s_exp:
            assert_eq(s_exp.status, 401, "SSE JWT hết hạn phải trả 401")
        with SseStreamClient(ctx.base_url, query_token=expired_tok) as s_exp_q:
            assert_eq(s_exp_q.status, 401, "SSE ?token= JWT hết hạn phải trả 401")

    def tc_025() -> None:
        admin_tok = ctx.ensure_demo_tokens()["admin"]
        locked_user = ensure_qa_user(
            ctx,
            "sselock",
            role="barista",
            pin="864219",
            full_name="Nhân viên QA Khóa SSE",
        )
        # Lock user
        r_lock = ctx.client.request(
            "PATCH",
            f"/api/users/{locked_user['id']}/status",
            token=admin_tok,
            json_body={"is_active": False},
        )
        assert_status(r_lock, 200, "lock QA user for SSE")
        with SseStreamClient(ctx.base_url, bearer_token=locked_user["token"]) as s_hdr:
            assert_eq(s_hdr.status, 401, "SSE Header với user bị khóa phải trả 401")
        with SseStreamClient(ctx.base_url, query_token=locked_user["token"]) as s_qry:
            assert_eq(s_qry.status, 401, "SSE ?token= với user bị khóa phải trả 401")

    def tc_026() -> None:
        barista_tok = ctx.ensure_demo_tokens()["barista"]
        with SseStreamClient(ctx.base_url, bearer_token=barista_tok) as sse:
            assert_eq(sse.status, 200, "SSE Bearer hợp lệ phải trả 200")
            ctype = (sse.header("Content-Type") or "").lower()
            assert_true("text/event-stream" in ctype, f"Content-Type phải là text/event-stream, got {ctype!r}")
            cache_ctrl = (sse.header("Cache-Control") or "").lower()
            assert_true("no-cache" in cache_ctrl, f"Cache-Control phải chứa no-cache, got {cache_ctrl!r}")
            x_accel = (sse.header("x-accel-buffering") or "").lower()
            assert_eq(x_accel, "no", "x-accel-buffering phải là 'no'")
            evt = sse.wait_for_event("connected", timeout=2.0)
            assert_true(isinstance(evt.json, dict), "connected payload phải là JSON object")
            assert_eq(evt.json.get("role"), "barista", "connected event phải chứa role='barista'")

    def tc_027() -> None:
        cashier_tok = ctx.ensure_demo_tokens()["cashier"]
        with SseStreamClient(ctx.base_url, query_token=cashier_tok) as sse:
            assert_eq(sse.status, 200, "SSE ?token= hợp lệ phải trả 200")
            evt = sse.wait_for_event("connected", timeout=2.0)
            assert_eq(evt.json.get("role"), "cashier", "connected event phải chứa role='cashier'")

    def tc_028() -> None:
        barista_tok = ctx.ensure_demo_tokens()["barista"]
        cashier_tok = ctx.ensure_demo_tokens()["cashier"]
        menu = get_pos_menu(ctx, "cashier")
        prod = pick_simple_product(menu)
        item_payload, _unit = get_product_min_order_item(menu, prod, qty=1)

        with SseStreamClient(ctx.base_url, bearer_token=barista_tok) as sse:
            assert_eq(sse.status, 200, "SSE connect")
            sse.wait_for_event("connected", timeout=2.0)
            t0 = time.monotonic()
            resp = ctx.client.request(
                "POST",
                "/api/orders",
                token=cashier_tok,
                json_body={
                    "channel": "take_away",
                    "notes": alloc_name(ctx, "SSE-ORDER"),
                    "items": [item_payload],
                    "payments": [],
                },
            )
            assert_status(resp, 201, "POST /api/orders for SSE")
            order = resp.json_body
            state["sse_order"] = order

            evt = sse.wait_for_event(
                "order.created",
                timeout=2.0,
                predicate=lambda e: isinstance(e.json, dict) and e.json.get("data", {}).get("order_id") == order["id"],
            )
            latency = evt.received_at - t0
            assert_true(latency < 2.0, f"order.created đến trễ: {latency:.3f}s")
            assert_eq(evt.json["event"], "order.created", "event name khớp")
            assert_eq(evt.json["data"]["invoice_number"], order["invoice_number"], "invoice_number khớp")

    def tc_029() -> None:
        barista_tok = ctx.ensure_demo_tokens()["barista"]
        order = state["sse_order"]
        item_id = order["items"][0]["id"]
        try:
            with SseStreamClient(ctx.base_url, query_token=barista_tok) as sse:
                assert_eq(sse.status, 200, "SSE connect")
                sse.wait_for_event("connected", timeout=2.0)

                t0 = time.monotonic()
                r_item = ctx.client.request(
                    "PATCH",
                    f"/api/kds/items/{item_id}/status",
                    token=barista_tok,
                    json_body={"kitchen_status": "preparing"},
                )
                assert_status(r_item, 200, "item -> preparing")
                evt_item = sse.wait_for_event(
                    "kds.item_status_changed",
                    timeout=2.0,
                    predicate=lambda e: isinstance(e.json, dict) and e.json.get("data", {}).get("item_id") == item_id,
                )
                assert_true(evt_item.received_at - t0 < 2.0, "kds.item_status_changed phải < 2s")
                assert_eq(evt_item.json["data"]["previous_status"], "pending", "previous_status khớp")
                assert_eq(evt_item.json["data"]["kitchen_status"], "preparing", "kitchen_status khớp")

                t1 = time.monotonic()
                r_ord = ctx.client.request(
                    "PATCH",
                    f"/api/kds/orders/{order['id']}/status",
                    token=barista_tok,
                    json_body={"kitchen_status": "ready"},
                )
                assert_status(r_ord, 200, "order -> ready")
                evt_ord = sse.wait_for_event(
                    "kds.order_status_changed",
                    timeout=2.0,
                    predicate=lambda e: isinstance(e.json, dict) and e.json.get("data", {}).get("order_id") == order["id"],
                )
                assert_true(evt_ord.received_at - t1 < 2.0, "kds.order_status_changed phải < 2s")
                assert_eq(evt_ord.json["data"]["kitchen_status"], "ready", "kitchen_status order khớp")
        finally:
            cancel_if_open(ctx, order["id"])

    def tc_030() -> None:
        barista_tok = ctx.ensure_demo_tokens()["barista"]
        cashier_tok = ctx.ensure_demo_tokens()["cashier"]
        menu = get_pos_menu(ctx, "barista")
        # Pick the last available product to minimize interference with later order tests
        prod = [p for p in menu["products"] if p["status"] == "available"][-1]
        pid = prod["id"]

        with SseStreamClient(ctx.base_url, bearer_token=cashier_tok) as sse:
            assert_eq(sse.status, 200, "SSE connect cashier")
            sse.wait_for_event("connected", timeout=2.0)
            try:
                t0 = time.monotonic()
                r_86 = ctx.client.request(
                    "PATCH",
                    f"/api/products/{pid}/status",
                    token=barista_tok,
                    json_body={"status": "out_of_stock"},
                )
                assert_status(r_86, 200, "86 item -> out_of_stock")
                evt_86 = sse.wait_for_event(
                    "product.status_changed",
                    timeout=2.0,
                    predicate=lambda e: isinstance(e.json, dict)
                    and e.json.get("data", {}).get("product_id") == pid
                    and e.json.get("data", {}).get("status") == "out_of_stock",
                )
                assert_true(evt_86.received_at - t0 < 2.0, "product.status_changed (86) phải < 2s")
            finally:
                r_restore = ctx.client.request(
                    "PATCH",
                    f"/api/products/{pid}/status",
                    token=barista_tok,
                    json_body={"status": "available"},
                )
                assert_status(r_restore, 200, "restore product -> available")
            evt_on = sse.wait_for_event(
                "product.status_changed",
                timeout=2.0,
                predicate=lambda e: isinstance(e.json, dict)
                and e.json.get("data", {}).get("product_id") == pid
                and e.json.get("data", {}).get("status") == "available",
            )
            assert_eq(evt_on.json["data"]["status"], "available", "product mở bán lại khớp")

    def tc_031() -> None:
        # Ensure clean shift state in case of external rerun
        cur = ctx.client.request("GET", "/api/shifts/current", token=ctx.ensure_demo_tokens()["admin"])
        if cur.status == 200 and cur.json_body.get("active_shift"):
            raise SkipTest("Đã có ca đang mở trên server external; bỏ qua mở ca SSE.")

        cashier_tok = ctx.ensure_demo_tokens()["cashier"]
        barista_tok = ctx.ensure_demo_tokens()["barista"]
        with SseStreamClient(ctx.base_url, bearer_token=barista_tok) as sse:
            assert_eq(sse.status, 200, "SSE connect")
            sse.wait_for_event("connected", timeout=2.0)
            t0 = time.monotonic()
            r_open = ctx.client.request(
                "POST",
                "/api/shifts/open",
                token=cashier_tok,
                json_body={"opening_float": 500_000, "opening_note": alloc_name(ctx, "SSE-OPEN")},
            )
            assert_status(r_open, 201, "POST /api/shifts/open")
            shift = r_open.json_body
            state["sse_shift"] = shift
            evt = sse.wait_for_event(
                "shift.opened",
                timeout=2.0,
                predicate=lambda e: isinstance(e.json, dict) and e.json.get("data", {}).get("shift_id") == shift["id"],
            )
            assert_true(evt.received_at - t0 < 2.0, "shift.opened phải < 2s")
            assert_eq(evt.json["data"]["opening_float"], 500_000, "opening_float khớp")

    def tc_032() -> None:
        if "sse_shift" not in state:
            raise SkipTest("Không có ca do test SSE mở.")
        cashier_tok = ctx.ensure_demo_tokens()["cashier"]
        with SseStreamClient(ctx.base_url, query_token=cashier_tok) as sse:
            assert_eq(sse.status, 200, "SSE connect")
            sse.wait_for_event("connected", timeout=2.0)
            t0 = time.monotonic()
            r_mov = ctx.client.request(
                "POST",
                "/api/shifts/current/movements",
                token=cashier_tok,
                json_body={"movement_type": "cash_in", "amount": 50_000, "reason": "Test SSE cash_in"},
            )
            assert_status(r_mov, 201, "create movement for SSE")
            mov = r_mov.json_body["movement"]
            evt = sse.wait_for_event(
                "shift.movement_created",
                timeout=2.0,
                predicate=lambda e: isinstance(e.json, dict) and e.json.get("data", {}).get("movement_id") == mov["id"],
            )
            assert_true(evt.received_at - t0 < 2.0, "shift.movement_created phải < 2s")
            assert_eq(evt.json["data"]["expected_cash"], 550_000, "expected_cash trong SSE khớp")

    def tc_033() -> None:
        if "sse_shift" not in state:
            raise SkipTest("Không có ca do test SSE mở.")
        cashier_tok = ctx.ensure_demo_tokens()["cashier"]
        shift_id = state["sse_shift"]["id"]
        with SseStreamClient(ctx.base_url, bearer_token=cashier_tok) as sse:
            assert_eq(sse.status, 200, "SSE connect")
            sse.wait_for_event("connected", timeout=2.0)
            t0 = time.monotonic()
            r_close = ctx.client.request(
                "POST",
                "/api/shifts/current/close",
                token=cashier_tok,
                json_body={
                    "actual_cash": 550_000,
                    "cash_dropped_to_safe": 50_000,
                    "next_shift_float": 500_000,
                    "closing_note": "Đóng ca SSE",
                },
            )
            assert_status(r_close, 200, "close shift for SSE")
            evt = sse.wait_for_event(
                "shift.closed",
                timeout=2.0,
                predicate=lambda e: isinstance(e.json, dict) and e.json.get("data", {}).get("shift_id") == shift_id,
            )
            assert_true(evt.received_at - t0 < 2.0, "shift.closed phải < 2s")
            assert_eq(evt.json["data"]["cash_variance"], 0, "cash_variance khớp")
        # Reset safely if anything went wrong
        close_shift_safely(ctx)

    def tc_034() -> None:
        barista_tok = ctx.ensure_demo_tokens()["barista"]
        cashier_tok = ctx.ensure_demo_tokens()["cashier"]
        menu = get_pos_menu(ctx, "cashier")
        prod = pick_simple_product(menu)
        item_payload, _unit = get_product_min_order_item(menu, prod, qty=1)

        with SseStreamClient(ctx.base_url, bearer_token=barista_tok) as s1, SseStreamClient(
            ctx.base_url, query_token=cashier_tok
        ) as s2:
            assert_eq(s1.status, 200, "SSE client 1 connect")
            assert_eq(s2.status, 200, "SSE client 2 connect")
            s1.wait_for_event("connected", timeout=2.0)
            s2.wait_for_event("connected", timeout=2.0)

            t0 = time.monotonic()
            resp = ctx.client.request(
                "POST",
                "/api/orders",
                token=cashier_tok,
                json_body={
                    "channel": "take_away",
                    "notes": alloc_name(ctx, "SSE-FANOUT"),
                    "items": [item_payload],
                    "payments": [],
                },
            )
            assert_status(resp, 201, "create order fanout")
            oid = resp.json_body["id"]
            try:
                e1 = s1.wait_for_event(
                    "order.created",
                    timeout=2.0,
                    predicate=lambda e: isinstance(e.json, dict) and e.json.get("data", {}).get("order_id") == oid,
                )
                e2 = s2.wait_for_event(
                    "order.created",
                    timeout=2.0,
                    predicate=lambda e: isinstance(e.json, dict) and e.json.get("data", {}).get("order_id") == oid,
                )
                assert_true(e1.received_at - t0 < 2.0 and e2.received_at - t0 < 2.0, "Cả 2 client phải nhận < 2s")
            finally:
                cancel_if_open(ctx, oid)

    runner.run("TC-P2-023", group, "Từ chối 401 khi thiếu/rỗng/sai/tamper token SSE", tc_023)
    runner.run("TC-P2-024", group, "Từ chối 401 trên SSE với JWT hết hạn", tc_024)
    runner.run("TC-P2-025", group, "Từ chối 401 trên SSE khi user đã bị khóa", tc_025)
    runner.run("TC-P2-026", group, "Xác thực SSE bằng Authorization: Bearer & kiểm tra headers", tc_026)
    runner.run("TC-P2-027", group, "Xác thực SSE bằng query ?token=<jwt> cho EventSource", tc_027)
    runner.run("TC-P2-028", group, "Nhận realtime < 2s sự kiện order.created", tc_028)
    runner.run("TC-P2-029", group, "Nhận realtime < 2s kds.item_status_changed & order_status_changed", tc_029)
    runner.run("TC-P2-030", group, "Nhận realtime < 2s product.status_changed (86 item)", tc_030)
    runner.run("TC-P2-031", group, "Nhận realtime < 2s sự kiện shift.opened", tc_031)
    runner.run("TC-P2-032", group, "Nhận realtime < 2s sự kiện shift.movement_created", tc_032)
    runner.run("TC-P2-033", group, "Nhận realtime < 2s sự kiện shift.closed", tc_033)
    runner.run("TC-P2-034", group, "Fan-out đồng thời tới nhiều kết nối SSE (< 2s)", tc_034)
