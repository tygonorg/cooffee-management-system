"""TC-P2-009..022: Barista KDS queue (FIFO/completed), status transitions, RBAC & validation."""

from __future__ import annotations

import time
from typing import Any, Dict, List

from common import (
    TestContext,
    TestRunner,
    alloc_name,
    assert_eq,
    assert_error_json,
    assert_status,
    assert_true,
    cancel_if_open,
    get_pos_menu,
    get_product_min_order_item,
    pick_simple_product,
)


def _create_order_with_modifiers(ctx: TestContext, note_label: str) -> Dict[str, Any]:
    cashier_tok = ctx.ensure_demo_tokens()["cashier"]
    menu = get_pos_menu(ctx, "cashier")
    # Prefer product with variants and modifiers (e.g. CF02) so modifier snapshot is verified.
    prod = next(
        (p for p in menu["products"] if p["status"] == "available" and p.get("modifier_group_ids")),
        pick_simple_product(menu),
    )
    item_payload, _unit = get_product_min_order_item(menu, prod, qty=2)
    item_payload["notes"] = f"Ít đá {note_label}"
    # Attach one extra optional topping if available
    attached = set(prod.get("modifier_group_ids") or [])
    for g in menu.get("modifier_groups", []):
        if g["id"] in attached and not g.get("is_required"):
            opts = [o for o in g.get("options", []) if o.get("is_available", True)]
            if opts:
                item_payload["modifier_option_ids"].append(opts[0]["id"])
                break

    simple = pick_simple_product(menu)
    second_item, _u2 = get_product_min_order_item(menu, simple, qty=1)

    resp = ctx.client.request(
        "POST",
        "/api/orders",
        token=cashier_tok,
        json_body={
            "channel": "take_away",
            "notes": alloc_name(ctx, note_label),
            "items": [item_payload, second_item],
            "payments": [],
        },
    )
    assert_status(resp, 201, f"create KDS order {note_label}")
    return resp.json_body


def _create_simple_order(ctx: TestContext, note_label: str, *, pay_cash: bool = False) -> Dict[str, Any]:
    cashier_tok = ctx.ensure_demo_tokens()["cashier"]
    menu = get_pos_menu(ctx, "cashier")
    prod = pick_simple_product(menu)
    item_payload, unit = get_product_min_order_item(menu, prod, qty=1)
    body: Dict[str, Any] = {
        "channel": "take_away",
        "notes": alloc_name(ctx, note_label),
        "items": [item_payload],
        "payments": [],
    }
    resp = ctx.client.request("POST", "/api/orders", token=cashier_tok, json_body=body)
    assert_status(resp, 201, f"create simple KDS order {note_label}")
    order = resp.json_body
    if pay_cash:
        pay_resp = ctx.client.request(
            "POST",
            f"/api/orders/{order['id']}/pay",
            token=cashier_tok,
            json_body={
                "payments": [
                    {
                        "method": "cash",
                        "amount": order["total_amount"],
                        "cash_received": order["total_amount"],
                    }
                ]
            },
        )
        assert_status(pay_resp, 200, f"pay KDS order {note_label}")
        order = pay_resp.json_body
    _ = unit
    return order


def run(runner: TestRunner, ctx: TestContext) -> None:
    group = "KDS Queue & RBAC"
    state: Dict[str, Any] = {}

    def tc_009() -> None:
        r_q = ctx.client.request("GET", "/api/kds/queue")
        assert_status(r_q, 401, "unauth GET /api/kds/queue")
        r_i = ctx.client.request(
            "PATCH",
            "/api/kds/items/non-existent/status",
            json_body={"kitchen_status": "preparing"},
        )
        assert_status(r_i, 401, "unauth PATCH /api/kds/items/{id}/status")
        r_o = ctx.client.request(
            "PATCH",
            "/api/kds/orders/non-existent/status",
            json_body={"kitchen_status": "preparing"},
        )
        assert_status(r_o, 401, "unauth PATCH /api/kds/orders/{id}/status")

    def tc_010() -> None:
        order1 = _create_order_with_modifiers(ctx, "FIFO-1")
        time.sleep(0.05)
        order2 = _create_simple_order(ctx, "FIFO-2")
        state["order1"] = order1
        state["order2"] = order2

        barista_tok = ctx.ensure_demo_tokens()["barista"]
        resp = ctx.client.request("GET", "/api/kds/queue", token=barista_tok, query={"status": "active"})
        assert_status(resp, 200, "GET /api/kds/queue?status=active")
        cards: List[Dict[str, Any]] = resp.json_body
        ids = [c["id"] for c in cards]
        assert_true(order1["id"] in ids, "Thiếu order1 trong hàng đợi active")
        assert_true(order2["id"] in ids, "Thiếu order2 trong hàng đợi active")
        idx1, idx2 = ids.index(order1["id"]), ids.index(order2["id"])
        assert_true(idx1 < idx2, f"Hàng đợi active phải sắp xếp FIFO: idx1={idx1}, idx2={idx2}")

        card1 = cards[idx1]
        assert_eq(card1["overall_status"], "pending", "overall_status ban đầu phải là pending")
        assert_true(isinstance(card1["elapsed_seconds"], int) and card1["elapsed_seconds"] >= 0, "elapsed_seconds phải >= 0")
        assert_true(len(card1["items"]) == 2, "order1 phải có 2 món trong KDS card")
        first_item = card1["items"][0]
        assert_true(isinstance(first_item["modifiers"], list), "modifiers phải là danh sách")
        if order1["items"][0].get("modifiers"):
            assert_true(len(first_item["modifiers"]) >= 1, "KDS phải trả đầy đủ modifiers đã chọn")
            mod = first_item["modifiers"][0]
            assert_true(bool(mod.get("option_name_snapshot")), "modifier thiếu option_name_snapshot")
        assert_eq(first_item["kitchen_status"], "pending", "Món mới phải ở trạng thái pending")
        assert_true(first_item["kitchen_updated_at"] is None, "kitchen_updated_at ban đầu phải null")

    def tc_011() -> None:
        tok = ctx.ensure_demo_tokens()["barista"]
        r_default = ctx.client.request("GET", "/api/kds/queue", token=tok)
        assert_status(r_default, 200, "GET /api/kds/queue (mặc định)")
        assert_true(isinstance(r_default.json_body, list), "Response mặc định phải là list")
        r_bad = ctx.client.request("GET", "/api/kds/queue", token=tok, query={"status": "cooking"})
        assert_status(r_bad, 400, "status không hợp lệ")
        assert_error_json(r_bad, "bad queue status")

    def tc_012() -> None:
        barista_tok = ctx.ensure_demo_tokens()["barista"]
        order1 = state["order1"]
        item_a = order1["items"][0]["id"]
        item_b = order1["items"][1]["id"]

        r_prep = ctx.client.request(
            "PATCH",
            f"/api/kds/items/{item_a}/status",
            token=barista_tok,
            json_body={"kitchen_status": "preparing"},
        )
        assert_status(r_prep, 200, "barista pending -> preparing")
        card = r_prep.json_body
        assert_eq(card["overall_status"], "preparing", "1 món preparing -> overall preparing")
        updated_a = next(i for i in card["items"] if i["id"] == item_a)
        assert_eq(updated_a["kitchen_status"], "preparing", "item_a phải là preparing")
        assert_true(bool(updated_a["kitchen_updated_at"]), "kitchen_updated_at phải được cập nhật")

        r_ready = ctx.client.request(
            "PATCH",
            f"/api/kds/items/{item_a}/status",
            token=barista_tok,
            json_body={"kitchen_status": "ready"},
        )
        assert_status(r_ready, 200, "barista preparing -> ready")
        assert_eq(r_ready.json_body["overall_status"], "preparing", "item_b vẫn pending -> overall preparing")

        # Mark item_b ready too -> overall becomes ready
        r_ready_b = ctx.client.request(
            "PATCH",
            f"/api/kds/items/{item_b}/status",
            token=barista_tok,
            json_body={"kitchen_status": "ready"},
        )
        assert_status(r_ready_b, 200, "barista item_b -> ready")
        assert_eq(r_ready_b.json_body["overall_status"], "ready", "cả 2 món ready -> overall ready")

        r_served_a = ctx.client.request(
            "PATCH",
            f"/api/kds/items/{item_a}/status",
            token=barista_tok,
            json_body={"kitchen_status": "served"},
        )
        assert_status(r_served_a, 200, "barista ready -> served")
        assert_eq(r_served_a.json_body["overall_status"], "ready", "1 served + 1 ready -> overall ready")

        r_served_b = ctx.client.request(
            "PATCH",
            f"/api/kds/items/{item_b}/status",
            token=barista_tok,
            json_body={"kitchen_status": "served"},
        )
        assert_status(r_served_b, 200, "barista item_b -> served")
        assert_eq(r_served_b.json_body["overall_status"], "served", "100% served -> overall served")

    def tc_013() -> None:
        order = _create_simple_order(ctx, "MGR-ADM")
        state["mgr_adm_order"] = order
        item_id = order["items"][0]["id"]
        mgr_tok = ctx.ensure_demo_tokens()["manager"]
        adm_tok = ctx.ensure_demo_tokens()["admin"]

        for st in ("preparing", "ready", "pending"):
            r = ctx.client.request(
                "PATCH",
                f"/api/kds/items/{item_id}/status",
                token=mgr_tok,
                json_body={"kitchen_status": st},
            )
            assert_status(r, 200, f"manager set {st}")
            assert_eq(r.json_body["items"][0]["kitchen_status"], st, f"manager status {st}")

        for st in ("preparing", "ready", "served", "pending"):
            r = ctx.client.request(
                "PATCH",
                f"/api/kds/items/{item_id}/status",
                token=adm_tok,
                json_body={"kitchen_status": st},
            )
            assert_status(r, 200, f"admin set {st}")
            assert_eq(r.json_body["items"][0]["kitchen_status"], st, f"admin status {st}")

    def tc_014() -> None:
        cashier_tok = ctx.ensure_demo_tokens()["cashier"]
        item_id = state["order2"]["items"][0]["id"]
        for forbidden_status in ("pending", "preparing", "ready"):
            r = ctx.client.request(
                "PATCH",
                f"/api/kds/items/{item_id}/status",
                token=cashier_tok,
                json_body={"kitchen_status": forbidden_status},
            )
            assert_status(r, 403, f"cashier bị chặn đổi sang {forbidden_status}")
            assert_error_json(r, f"cashier 403 {forbidden_status}")

    def tc_015() -> None:
        cashier_tok = ctx.ensure_demo_tokens()["cashier"]
        barista_tok = ctx.ensure_demo_tokens()["barista"]
        item_id = state["order2"]["items"][0]["id"]

        # Item is still pending -> cashier marking served MUST return 400
        r_early = ctx.client.request(
            "PATCH",
            f"/api/kds/items/{item_id}/status",
            token=cashier_tok,
            json_body={"kitchen_status": "served"},
        )
        assert_status(r_early, 400, "cashier served khi món chưa ready")
        assert_error_json(r_early, "cashier served pending")

        # Move to preparing -> still 400 for cashier
        r_prep = ctx.client.request(
            "PATCH",
            f"/api/kds/items/{item_id}/status",
            token=barista_tok,
            json_body={"kitchen_status": "preparing"},
        )
        assert_status(r_prep, 200, "barista set preparing")
        r_early2 = ctx.client.request(
            "PATCH",
            f"/api/kds/items/{item_id}/status",
            token=cashier_tok,
            json_body={"kitchen_status": "served"},
        )
        assert_status(r_early2, 400, "cashier served khi món đang preparing")

        # Barista marks ready -> cashier marks served -> 200 OK
        r_rdy = ctx.client.request(
            "PATCH",
            f"/api/kds/items/{item_id}/status",
            token=barista_tok,
            json_body={"kitchen_status": "ready"},
        )
        assert_status(r_rdy, 200, "barista set ready")
        r_srv = ctx.client.request(
            "PATCH",
            f"/api/kds/items/{item_id}/status",
            token=cashier_tok,
            json_body={"kitchen_status": "served"},
        )
        assert_status(r_srv, 200, "cashier ready -> served")
        assert_eq(r_srv.json_body["overall_status"], "served", "order2 phải sang served")

    def tc_016() -> None:
        barista_tok = ctx.ensure_demo_tokens()["barista"]
        item_id = state["order2"]["items"][0]["id"]
        r_bad = ctx.client.request(
            "PATCH",
            f"/api/kds/items/{item_id}/status",
            token=barista_tok,
            json_body={"kitchen_status": "burned"},
        )
        assert_status(r_bad, 400, "invalid kitchen_status")
        assert_error_json(r_bad, "invalid kitchen_status")

        r_404 = ctx.client.request(
            "PATCH",
            "/api/kds/items/00000000-0000-0000-0000-000000000000/status",
            token=barista_tok,
            json_body={"kitchen_status": "ready"},
        )
        assert_status(r_404, 404, "item không tồn tại")

    def tc_017() -> None:
        barista_tok = ctx.ensure_demo_tokens()["barista"]
        cashier_tok = ctx.ensure_demo_tokens()["cashier"]
        mgr_tok = ctx.ensure_demo_tokens()["manager"]

        # Cancelled order
        o_cancel = _create_simple_order(ctx, "CANCEL-KDS")
        r_c = ctx.client.request(
            "POST",
            f"/api/orders/{o_cancel['id']}/cancel",
            token=cashier_tok,
            json_body={"reason": "Khách hủy đơn test KDS"},
        )
        assert_status(r_c, 200, "cancel order for KDS test")
        r_i1 = ctx.client.request(
            "PATCH",
            f"/api/kds/items/{o_cancel['items'][0]['id']}/status",
            token=barista_tok,
            json_body={"kitchen_status": "preparing"},
        )
        assert_status(r_i1, 400, "KDS item trên đơn cancelled")
        r_o1 = ctx.client.request(
            "PATCH",
            f"/api/kds/orders/{o_cancel['id']}/status",
            token=barista_tok,
            json_body={"kitchen_status": "preparing"},
        )
        assert_status(r_o1, 400, "KDS order trên đơn cancelled")

        # Refunded order
        o_ref = _create_simple_order(ctx, "REFUND-KDS", pay_cash=True)
        r_ref = ctx.client.request(
            "POST",
            f"/api/orders/{o_ref['id']}/refund",
            token=mgr_tok,
            json_body={"reason": "Hoàn tiền test KDS"},
        )
        assert_status(r_ref, 200, "refund order for KDS test")
        r_i2 = ctx.client.request(
            "PATCH",
            f"/api/kds/items/{o_ref['items'][0]['id']}/status",
            token=barista_tok,
            json_body={"kitchen_status": "preparing"},
        )
        assert_status(r_i2, 400, "KDS item trên đơn refunded")

    def tc_018() -> None:
        barista_tok = ctx.ensure_demo_tokens()["barista"]
        order = _create_order_with_modifiers(ctx, "BULK-ORDER")
        state["bulk_order"] = order
        oid = order["id"]

        r_prep = ctx.client.request(
            "PATCH",
            f"/api/kds/orders/{oid}/status",
            token=barista_tok,
            json_body={"kitchen_status": "preparing"},
        )
        assert_status(r_prep, 200, "bulk -> preparing")
        assert_eq(r_prep.json_body["overall_status"], "preparing", "overall phải preparing")
        assert_true(
            all(i["kitchen_status"] == "preparing" and i["kitchen_updated_at"] for i in r_prep.json_body["items"]),
            "Mọi món phải chuyển preparing & có kitchen_updated_at",
        )

        r_rdy = ctx.client.request(
            "PATCH",
            f"/api/kds/orders/{oid}/status",
            token=barista_tok,
            json_body={"kitchen_status": "ready"},
        )
        assert_status(r_rdy, 200, "bulk -> ready")
        assert_eq(r_rdy.json_body["overall_status"], "ready", "overall phải ready")

        # Still active before served
        q_act = ctx.client.request("GET", "/api/kds/queue", token=barista_tok, query={"status": "active"})
        assert_status(q_act, 200, "queue active")
        assert_true(any(c["id"] == oid for c in q_act.json_body), "Đơn ready vẫn phải ở tab active")

    def tc_019() -> None:
        cashier_tok = ctx.ensure_demo_tokens()["cashier"]
        barista_tok = ctx.ensure_demo_tokens()["barista"]
        # Use mgr_adm_order (currently pending) for negative checks
        pending_oid = state["mgr_adm_order"]["id"]
        for st in ("pending", "preparing", "ready"):
            r_forb = ctx.client.request(
                "PATCH",
                f"/api/kds/orders/{pending_oid}/status",
                token=cashier_tok,
                json_body={"kitchen_status": st},
            )
            assert_status(r_forb, 403, f"cashier bulk {st}")

        r_not_ready = ctx.client.request(
            "PATCH",
            f"/api/kds/orders/{pending_oid}/status",
            token=cashier_tok,
            json_body={"kitchen_status": "served"},
        )
        assert_status(r_not_ready, 400, "cashier bulk served khi còn món pending")

        # bulk_order has all items ready -> cashier can mark whole order served
        bulk_oid = state["bulk_order"]["id"]
        r_srv = ctx.client.request(
            "PATCH",
            f"/api/kds/orders/{bulk_oid}/status",
            token=cashier_tok,
            json_body={"kitchen_status": "served"},
        )
        assert_status(r_srv, 200, "cashier bulk served khi mọi món ready")
        assert_eq(r_srv.json_body["overall_status"], "served", "bulk_order phải sang served")

        # Clean up pending helper order
        r_done = ctx.client.request(
            "PATCH",
            f"/api/kds/orders/{pending_oid}/status",
            token=barista_tok,
            json_body={"kitchen_status": "served"},
        )
        assert_status(r_done, 200, "cleanup mgr_adm_order")

    def tc_020() -> None:
        barista_tok = ctx.ensure_demo_tokens()["barista"]
        r_bad = ctx.client.request(
            "PATCH",
            f"/api/kds/orders/{state['bulk_order']['id']}/status",
            token=barista_tok,
            json_body={"kitchen_status": "done"},
        )
        assert_status(r_bad, 400, "bulk order invalid status")
        r_404 = ctx.client.request(
            "PATCH",
            "/api/kds/orders/00000000-0000-0000-0000-000000000000/status",
            token=barista_tok,
            json_body={"kitchen_status": "ready"},
        )
        assert_status(r_404, 404, "bulk order not found")

    def tc_021() -> None:
        barista_tok = ctx.ensure_demo_tokens()["barista"]
        r_act = ctx.client.request("GET", "/api/kds/queue", token=barista_tok, query={"status": "active"})
        assert_status(r_act, 200, "queue active")
        act_ids = {c["id"] for c in r_act.json_body}
        assert_true(state["order1"]["id"] not in act_ids, "order1 đã served không được nằm ở active")
        assert_true(state["bulk_order"]["id"] not in act_ids, "bulk_order đã served không được nằm ở active")

        r_comp = ctx.client.request("GET", "/api/kds/queue", token=barista_tok, query={"status": "completed"})
        assert_status(r_comp, 200, "queue completed")
        comp_cards = r_comp.json_body
        comp_ids = [c["id"] for c in comp_cards]
        assert_true(state["order1"]["id"] in comp_ids, "order1 phải nằm ở completed")
        assert_true(state["bulk_order"]["id"] in comp_ids, "bulk_order phải nằm ở completed")
        assert_true(
            all(c["overall_status"] == "served" for c in comp_cards),
            "Tab completed chỉ chứa đơn 100% served",
        )
        # Most recently updated first: bulk_order/mgr_adm_order served after order1
        assert_true(
            comp_ids.index(state["bulk_order"]["id"]) < comp_ids.index(state["order1"]["id"]),
            "Tab completed phải sắp xếp mới nhất trước (updated_at DESC)",
        )

    def tc_022() -> None:
        barista_tok = ctx.ensure_demo_tokens()["barista"]
        order = _create_simple_order(ctx, "ALIAS-FIELD")
        try:
            item_id = order["items"][0]["id"]
            r = ctx.client.request(
                "PATCH",
                f"/api/kds/items/{item_id}/status",
                token=barista_tok,
                json_body={"status": "preparing"},
            )
            assert_status(r, 200, "serde alias 'status'")
            assert_eq(r.json_body["items"][0]["kitchen_status"], "preparing", "alias status phải hoạt động")
        finally:
            cancel_if_open(ctx, order["id"])

    runner.run("TC-P2-009", group, "Chặn unauthenticated (401) trên REST KDS endpoints", tc_009)
    runner.run("TC-P2-010", group, "Queue active sắp xếp FIFO, đủ modifiers & elapsed_seconds", tc_010)
    runner.run("TC-P2-011", group, "Queue status mặc định active & từ chối status sai (400)", tc_011)
    runner.run("TC-P2-012", group, "Barista chuyển trạng thái món pending->preparing->ready->served", tc_012)
    runner.run("TC-P2-013", group, "Manager & Admin thao tác đủ 4 trạng thái pha chế", tc_013)
    runner.run("TC-P2-014", group, "RBAC cashier bị 403 khi đổi món sang pending/preparing/ready", tc_014)
    runner.run("TC-P2-015", group, "RBAC cashier bị 400 khi served sớm & 200 khi món đã ready", tc_015)
    runner.run("TC-P2-016", group, "Trạng thái sai (400) & item không tồn tại (404)", tc_016)
    runner.run("TC-P2-017", group, "Chặn cập nhật KDS trên đơn cancelled/refunded (400)", tc_017)
    runner.run("TC-P2-018", group, "PATCH /api/kds/orders/{id}/status đổi trạng thái hàng loạt", tc_018)
    runner.run("TC-P2-019", group, "RBAC cashier trên cả đơn (403/400/200)", tc_019)
    runner.run("TC-P2-020", group, "Cập nhật cả đơn: trạng thái sai (400) & order lạ (404)", tc_020)
    runner.run("TC-P2-021", group, "Queue completed chỉ chứa 100% served & mới nhất trước", tc_021)
    runner.run("TC-P2-022", group, "Hỗ trợ alias JSON field 'status' tương đương 'kitchen_status'", tc_022)
