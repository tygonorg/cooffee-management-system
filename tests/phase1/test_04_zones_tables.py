"""TC-P1-034..049: Zones & Tables CRUD, lifecycle, Transfer, Merge, and Split order."""

from __future__ import annotations

from common import (
    TestContext,
    TestRunner,
    alloc_name,
    assert_eq,
    assert_error_json,
    assert_status,
    assert_true,
    cancel_if_open,
    create_qa_table,
    create_qa_zone,
    find_modifier_group,
    find_option,
    find_product_by_sku,
    find_variant,
    get_pos_menu,
    iter_all_audit_logs,
)


def run(runner: TestRunner, ctx: TestContext) -> None:
    group = "Zones & Tables"
    state: dict = {}

    def _tokens() -> dict[str, str]:
        return ctx.ensure_demo_tokens()

    def _ensure_zone_and_tables() -> tuple[dict, dict, dict, dict]:
        if "zone" not in state:
            state["zone"] = create_qa_zone(ctx, "Khu QA")
        z = state["zone"]
        if "t1" not in state:
            state["t1"] = create_qa_table(ctx, z["id"], "Bàn QA-1", capacity=4)
            state["t2"] = create_qa_table(ctx, z["id"], "Bàn QA-2", capacity=4)
            state["t3"] = create_qa_table(ctx, z["id"], "Bàn QA-3", capacity=6)
        return z, state["t1"], state["t2"], state["t3"]

    def _open_order(table_id: str, items: list[dict]) -> dict:
        resp = ctx.client.request(
            "POST",
            "/api/orders",
            token=_tokens()["cashier"],
            json_body={"channel": "dine_in", "table_id": table_id, "items": items},
        )
        assert_status(resp, 201, f"open dine_in order on {table_id}")
        return resp.json_body

    def _table(table_id: str) -> dict:
        resp = ctx.client.request("GET", f"/api/tables/{table_id}", token=_tokens()["cashier"])
        assert_status(resp, 200, f"GET /api/tables/{table_id}")
        return resp.json_body

    def tc_034() -> None:
        for method, path in (
            ("GET", "/api/zones"),
            ("POST", "/api/zones"),
            ("GET", "/api/tables"),
            ("POST", "/api/tables"),
            ("PATCH", "/api/tables/dummy/status"),
            ("POST", "/api/tables/dummy/transfer"),
            ("POST", "/api/tables/dummy/merge"),
            ("POST", "/api/orders/dummy/split"),
        ):
            resp = ctx.client.request(method, path)
            assert_status(resp, 401, f"unauth {method} {path}")

    def tc_035() -> None:
        tokens = _tokens()
        c = ctx.client.request(
            "POST",
            "/api/zones",
            token=tokens["manager"],
            json_body={"name": alloc_name(ctx, "Zone Temp"), "sort_order": 99},
        )
        assert_status(c, 201, "manager POST /api/zones")
        zid = c.json_body["id"]

        bad = ctx.client.request("POST", "/api/zones", token=tokens["admin"], json_body={"name": "   "})
        assert_status(bad, 400, "empty zone name")

        u = ctx.client.request(
            "PUT",
            f"/api/zones/{zid}",
            token=tokens["admin"],
            json_body={"name": alloc_name(ctx, "Zone Temp Updated")},
        )
        assert_status(u, 200, "PUT /api/zones/{id}")

        p = ctx.client.request(
            "PATCH",
            f"/api/zones/{zid}",
            token=tokens["manager"],
            json_body={"sort_order": 100},
        )
        assert_status(p, 200, "PATCH /api/zones/{id}")
        assert_eq(p.json_body["sort_order"], 100)

        nf = ctx.client.request(
            "PUT",
            "/api/zones/00000000-0000-0000-0000-000000000000",
            token=tokens["admin"],
            json_body={"name": "Ghost"},
        )
        assert_status(nf, 404, "PUT unknown zone")

        d = ctx.client.request("DELETE", f"/api/zones/{zid}", token=tokens["admin"])
        assert_status(d, 204, "DELETE empty zone")

    def tc_036() -> None:
        zone, *_ = _ensure_zone_and_tables()
        resp = ctx.client.request("DELETE", f"/api/zones/{zone['id']}", token=_tokens()["admin"])
        assert_status(resp, 409, "delete zone with tables")
        assert_error_json(resp)

    def tc_037() -> None:
        zone, t1, *_ = _ensure_zone_and_tables()
        tok = _tokens()["admin"]
        cases = [
            ("empty name", {"zone_id": zone["id"], "name": "   ", "capacity": 4}),
            ("capacity 0", {"zone_id": zone["id"], "name": "Cap0", "capacity": 0}),
            ("capacity negative", {"zone_id": zone["id"], "name": "CapNeg", "capacity": -2}),
            ("invalid status", {"zone_id": zone["id"], "name": "BadSt", "capacity": 4, "status": "broken"}),
            ("missing zone", {"zone_id": "missing-zone", "name": "NoZone", "capacity": 4}),
        ]
        for label, payload in cases:
            resp = ctx.client.request("POST", "/api/tables", token=tok, json_body=payload)
            assert_status(resp, 400, label)

        upd = ctx.client.request(
            "PUT",
            f"/api/tables/{t1['id']}",
            token=_tokens()["manager"],
            json_body={"capacity": 6},
        )
        assert_status(upd, 200, "PUT /api/tables/{id}")
        assert_eq(upd.json_body["capacity"], 6)

        pat = ctx.client.request(
            "PATCH",
            f"/api/tables/{t1['id']}",
            token=tok,
            json_body={"sort_order": 91},
        )
        assert_status(pat, 200, "PATCH /api/tables/{id}")
        assert_eq(pat.json_body["sort_order"], 91)

        nf = ctx.client.request("GET", "/api/tables/00000000-0000-0000-0000-000000000000", token=tok)
        assert_status(nf, 404, "GET unknown table")

    def tc_038() -> None:
        zone, t1, *_ = _ensure_zone_and_tables()
        inactive_tbl = create_qa_table(ctx, zone["id"], "Bàn Ẩn", is_active=False)
        state["inactive_tbl"] = inactive_tbl
        tok = _tokens()["cashier"]

        filtered = ctx.client.request(
            "GET",
            "/api/tables",
            token=tok,
            query={"zone_id": zone["id"], "status": "available"},
        )
        assert_status(filtered, 200)
        ids = {t["id"] for t in filtered.json_body}
        assert_true(t1["id"] in ids, "Lọc theo zone_id & status phải chứa bàn QA-1")
        assert_true(inactive_tbl["id"] not in ids, "Mặc định không trả bàn inactive")

        with_inactive = ctx.client.request(
            "GET",
            "/api/tables",
            token=tok,
            query={"zone_id": zone["id"], "include_inactive": "true"},
        )
        assert_status(with_inactive, 200)
        assert_true(
            any(t["id"] == inactive_tbl["id"] for t in with_inactive.json_body),
            "include_inactive=true phải trả bàn inactive",
        )

        bad = ctx.client.request("GET", "/api/tables", token=tok, query={"status": "unknown"})
        assert_status(bad, 400, "invalid table status filter")

    def tc_039() -> None:
        zone, t1, t2, _ = _ensure_zone_and_tables()
        tokens = _tokens()
        # Cashier & barista blocked from CRUD zones/tables
        for role in ("cashier", "barista"):
            for method, path, body in (
                ("POST", "/api/zones", {"name": "Fail"}),
                ("PUT", f"/api/zones/{zone['id']}", {"name": "Fail"}),
                ("DELETE", f"/api/zones/{zone['id']}", None),
                ("POST", "/api/tables", {"zone_id": zone["id"], "name": "Fail", "capacity": 2}),
                ("PUT", f"/api/tables/{t1['id']}", {"capacity": 2}),
            ):
                resp = ctx.client.request(method, path, token=tokens[role], json_body=body)
                assert_status(resp, 403, f"{role} {method} {path}")

        # Barista blocked from status/transfer/merge/split
        for path, body in (
            (f"/api/tables/{t1['id']}/status", {"status": "reserved"}),
            (f"/api/tables/{t1['id']}/transfer", {"target_table_id": t2["id"]}),
            (f"/api/tables/{t1['id']}/merge", {"target_table_id": t2["id"]}),
            ("/api/orders/dummy/split", {"items": []}),
        ):
            method = "PATCH" if path.endswith("/status") else "POST"
            resp = ctx.client.request(method, path, token=tokens["barista"], json_body=body)
            assert_status(resp, 403, f"barista {method} {path}")

        # Cashier allowed to toggle reserved <-> available
        r1 = ctx.client.request(
            "PATCH",
            f"/api/tables/{t1['id']}/status",
            token=tokens["cashier"],
            json_body={"status": "reserved"},
        )
        assert_status(r1, 200, "cashier reserve table")
        assert_eq(r1.json_body["status"], "reserved")

        r2 = ctx.client.request(
            "PATCH",
            f"/api/tables/{t1['id']}/status",
            token=tokens["cashier"],
            json_body={"status": "available"},
        )
        assert_status(r2, 200, "cashier release table")
        assert_eq(r2.json_body["status"], "available")

    def tc_040() -> None:
        _, t1, *_ = _ensure_zone_and_tables()
        menu = get_pos_menu(ctx)
        cf02 = find_product_by_sku(menu, "CF02")
        order = _open_order(t1["id"], [{"product_id": cf02["id"], "quantity": 1}])
        try:
            t_busy = _table(t1["id"])
            assert_eq(t_busy["status"], "occupied")
            assert_eq(t_busy["active_order_id"], order["id"])
            assert_eq(t_busy["active_invoice_number"], order["invoice_number"])
            assert_eq(t_busy["active_order_count"], 1)
            assert_true(t_busy["opened_at"] is not None, "opened_at không được null khi bàn occupied")
            assert_eq(t_busy["current_total"], order["total_amount"])
        finally:
            cancel_if_open(ctx, order["id"])
        t_free = _table(t1["id"])
        assert_eq(t_free["status"], "available")
        assert_eq(t_free["active_order_id"], None)
        assert_eq(t_free["active_order_count"], 0)

    def tc_041() -> None:
        _, t1, *_ = _ensure_zone_and_tables()
        menu = get_pos_menu(ctx)
        cf01 = find_product_by_sku(menu, "CF01")
        o1 = _open_order(t1["id"], [{"product_id": cf01["id"], "quantity": 1}])
        o2 = _open_order(t1["id"], [{"product_id": cf01["id"], "quantity": 2}])
        try:
            t_two = _table(t1["id"])
            assert_eq(t_two["status"], "occupied")
            assert_eq(t_two["active_order_count"], 2)
            assert_eq(t_two["current_total"], o1["total_amount"] + o2["total_amount"])

            cancel_if_open(ctx, o1["id"])
            t_one = _table(t1["id"])
            assert_eq(t_one["status"], "occupied", "Còn 1 đơn mở thì bàn vẫn phải occupied")
            assert_eq(t_one["active_order_count"], 1)
        finally:
            cancel_if_open(ctx, o1["id"])
            cancel_if_open(ctx, o2["id"])
        assert_eq(_table(t1["id"])["status"], "available")

    def tc_042() -> None:
        _, t1, t2, _ = _ensure_zone_and_tables()
        menu = get_pos_menu(ctx)
        tr01 = find_product_by_sku(menu, "TR01")
        order = _open_order(t1["id"], [{"product_id": tr01["id"], "quantity": 2}])
        try:
            resp = ctx.client.request(
                "POST",
                f"/api/tables/{t1['id']}/transfer",
                token=_tokens()["cashier"],
                json_body={"target_table_id": t2["id"]},
            )
            assert_status(resp, 200, "POST /api/tables/{id}/transfer")
            assert_eq(resp.json_body["moved_order_ids"], [order["id"]])
            assert_eq(_table(t1["id"])["status"], "available")
            t2_after = _table(t2["id"])
            assert_eq(t2_after["status"], "occupied")
            assert_eq(t2_after["active_order_id"], order["id"])
            assert_eq(t2_after["current_total"], order["total_amount"])
        finally:
            cancel_if_open(ctx, order["id"])

    def tc_043() -> None:
        zone, t1, t2, _ = _ensure_zone_and_tables()
        inactive_tbl = state.get("inactive_tbl") or create_qa_table(ctx, zone["id"], "Bàn Ẩn 2", is_active=False)
        tok = _tokens()["cashier"]

        # Same table
        r_same = ctx.client.request("POST", f"/api/tables/{t1['id']}/transfer", token=tok, json_body={"target_table_id": t1["id"]})
        assert_status(r_same, 400, "transfer to same table")
        # Empty source
        r_empty = ctx.client.request("POST", f"/api/tables/{t1['id']}/transfer", token=tok, json_body={"target_table_id": t2["id"]})
        assert_status(r_empty, 400, "transfer from empty table")
        # Non-existent target
        r_nf = ctx.client.request("POST", f"/api/tables/{t1['id']}/transfer", token=tok, json_body={"target_table_id": "missing-table"})
        assert_status(r_nf, 404, "transfer to missing table")

        menu = get_pos_menu(ctx)
        cf01 = find_product_by_sku(menu, "CF01")
        order = _open_order(t1["id"], [{"product_id": cf01["id"], "quantity": 1}])
        try:
            # Inactive target
            r_inact = ctx.client.request(
                "POST",
                f"/api/tables/{t1['id']}/transfer",
                token=tok,
                json_body={"target_table_id": inactive_tbl["id"]},
            )
            assert_status(r_inact, 400, "transfer to inactive table")
            # Wrong order_id
            r_bad_oid = ctx.client.request(
                "POST",
                f"/api/tables/{t1['id']}/transfer",
                token=tok,
                json_body={"target_table_id": t2["id"], "order_id": "wrong-order-id"},
            )
            assert_status(r_bad_oid, 400, "transfer with mismatched order_id")
        finally:
            cancel_if_open(ctx, order["id"])

    def tc_044() -> None:
        _, t1, t2, _ = _ensure_zone_and_tables()
        menu = get_pos_menu(ctx)
        cf02 = find_product_by_sku(menu, "CF02")
        bk01 = find_product_by_sku(menu, "BK01")
        o_src = _open_order(t1["id"], [{"product_id": cf02["id"], "quantity": 2}])
        o_tgt = _open_order(t2["id"], [{"product_id": bk01["id"], "quantity": 1}])
        expected_total = o_src["total_amount"] + o_tgt["total_amount"]
        try:
            resp = ctx.client.request(
                "POST",
                f"/api/tables/{t1['id']}/merge",
                token=_tokens()["cashier"],
                json_body={"target_table_id": t2["id"]},
            )
            assert_status(resp, 200, "POST /api/tables/{id}/merge")
            body = resp.json_body
            assert_eq(body["source_order_id"], o_src["id"])
            assert_eq(body["target_order_id"], o_tgt["id"])
            assert_eq(body["merged_item_count"], 1)
            assert_eq(body["order"]["total_amount"], expected_total)
            assert_eq(len(body["order"]["items"]), 2)

            src_after = ctx.client.request("GET", f"/api/orders/{o_src['id']}", token=_tokens()["cashier"])
            assert_status(src_after, 200)
            assert_eq(src_after.json_body["status"], "cancelled")
            assert_eq(src_after.json_body["total_amount"], 0)
            assert_true(
                "Đã ghép từ" in (src_after.json_body.get("cancelled_reason") or ""),
                "Lý do hủy đơn nguồn phải ghi nhận 'Đã ghép từ ...'",
            )
            assert_eq(_table(t1["id"])["status"], "available")
            assert_eq(_table(t2["id"])["status"], "occupied")
        finally:
            cancel_if_open(ctx, o_src["id"])
            cancel_if_open(ctx, o_tgt["id"])

    def tc_045() -> None:
        _, t1, t2, _ = _ensure_zone_and_tables()
        tok = _tokens()["cashier"]
        r_same = ctx.client.request("POST", f"/api/tables/{t1['id']}/merge", token=tok, json_body={"target_table_id": t1["id"]})
        assert_status(r_same, 400, "merge same table")

        r_empty_src = ctx.client.request("POST", f"/api/tables/{t1['id']}/merge", token=tok, json_body={"target_table_id": t2["id"]})
        assert_status(r_empty_src, 400, "merge empty source")

        menu = get_pos_menu(ctx)
        cf01 = find_product_by_sku(menu, "CF01")
        o1 = _open_order(t1["id"], [{"product_id": cf01["id"], "quantity": 1}])
        try:
            r_empty_tgt = ctx.client.request("POST", f"/api/tables/{t1['id']}/merge", token=tok, json_body={"target_table_id": t2["id"]})
            assert_status(r_empty_tgt, 400, "merge into empty target table")
        finally:
            cancel_if_open(ctx, o1["id"])

    def tc_046() -> None:
        _, t1, t2, _ = _ensure_zone_and_tables()
        menu = get_pos_menu(ctx)
        cf02 = find_product_by_sku(menu, "CF02")
        size_l = find_variant(cf02, "Size L")
        topping = find_modifier_group(menu, "Topping")
        cheese = find_option(topping, "Kem cheese")
        o1 = _open_order(
            t1["id"],
            [
                {
                    "product_id": cf02["id"],
                    "variant_id": size_l["id"],
                    "modifier_option_ids": [cheese["id"]],
                    "quantity": 3,
                }
            ],
        )
        orig_total = o1["total_amount"]
        item_id = o1["items"][0]["id"]
        o2_id = None
        try:
            resp = ctx.client.request(
                "POST",
                f"/api/orders/{o1['id']}/split",
                token=_tokens()["cashier"],
                json_body={
                    "target_table_id": t2["id"],
                    "items": [{"order_item_id": item_id, "quantity": 1}],
                },
            )
            assert_status(resp, 201, "split partial item with modifiers")
            src = resp.json_body["source_order"]
            new_o = resp.json_body["new_order"]
            o2_id = new_o["id"]
            assert_eq(src["items"][0]["quantity"], 2)
            assert_eq(new_o["items"][0]["quantity"], 1)
            assert_eq(new_o["items"][0]["variant_name_snapshot"], "Size L")
            assert_eq(len(new_o["items"][0]["modifiers"]), 1)
            assert_eq(new_o["items"][0]["modifiers"][0]["option_name_snapshot"], "Kem cheese")
            assert_eq(src["total_amount"] + new_o["total_amount"], orig_total, "Tổng tiền sau tách phải bảo toàn")
            assert_eq(_table(t1["id"])["status"], "occupied")
            assert_eq(_table(t2["id"])["status"], "occupied")
        finally:
            cancel_if_open(ctx, o1["id"])
            if o2_id:
                cancel_if_open(ctx, o2_id)

    def tc_047() -> None:
        _, t1, *_ = _ensure_zone_and_tables()
        menu = get_pos_menu(ctx)
        cf01 = find_product_by_sku(menu, "CF01")
        tr01 = find_product_by_sku(menu, "TR01")
        o1 = _open_order(
            t1["id"],
            [
                {"product_id": cf01["id"], "quantity": 1},
                {"product_id": tr01["id"], "quantity": 1},
            ],
        )
        tr_item = next(i for i in o1["items"] if i["product_id"] == tr01["id"])
        o2_id = None
        try:
            resp = ctx.client.request(
                "POST",
                f"/api/orders/{o1['id']}/split",
                token=_tokens()["cashier"],
                json_body={"items": [{"order_item_id": tr_item["id"], "quantity": 1}]},
            )
            assert_status(resp, 201, "split full item line to same table")
            o2_id = resp.json_body["new_order"]["id"]
            assert_eq(resp.json_body["new_order"]["table_id"], t1["id"])
            assert_eq(_table(t1["id"])["active_order_count"], 2)
        finally:
            cancel_if_open(ctx, o1["id"])
            if o2_id:
                cancel_if_open(ctx, o2_id)

    def tc_048() -> None:
        zone, t1, _t2, t3 = _ensure_zone_and_tables()
        inactive_tbl = state.get("inactive_tbl") or create_qa_table(ctx, zone["id"], "Bàn Ẩn 3", is_active=False)
        menu = get_pos_menu(ctx)
        cf01 = find_product_by_sku(menu, "CF01")
        o1 = _open_order(t1["id"], [{"product_id": cf01["id"], "quantity": 2}])
        item_id = o1["items"][0]["id"]
        tok = _tokens()["cashier"]
        try:
            cases = [
                ("empty items", {"items": []}),
                ("zero quantity", {"items": [{"order_item_id": item_id, "quantity": 0}]}),
                ("exceed quantity", {"items": [{"order_item_id": item_id, "quantity": 3}]}),
                ("all items", {"items": [{"order_item_id": item_id, "quantity": 2}]}),
                ("unknown item", {"items": [{"order_item_id": "missing-item", "quantity": 1}]}),
                ("inactive target", {"target_table_id": inactive_tbl["id"], "items": [{"order_item_id": item_id, "quantity": 1}]}),
                ("missing target", {"target_table_id": "missing-table", "items": [{"order_item_id": item_id, "quantity": 1}]}),
            ]
            for label, payload in cases:
                r = ctx.client.request("POST", f"/api/orders/{o1['id']}/split", token=tok, json_body=payload)
                assert_status(r, 400, f"split {label}")
        finally:
            cancel_if_open(ctx, o1["id"])

        # Splitting a cancelled/non-open order -> 400
        r_closed = ctx.client.request(
            "POST",
            f"/api/orders/{o1['id']}/split",
            token=tok,
            json_body={"target_table_id": t3["id"], "items": [{"order_item_id": item_id, "quantity": 1}]},
        )
        assert_status(r_closed, 400, "split cancelled order")

    def tc_049() -> None:
        actions = {log["action"] for log in iter_all_audit_logs(ctx.client, _tokens()["admin"])}
        for required in (
            "zone.create",
            "zone.update",
            "zone.delete",
            "table.create",
            "table.update",
            "table.transfer",
            "table.merge",
            "order.split",
        ):
            assert_true(required in actions, f"Thiếu audit action '{required}'")

    runner.run("TC-P1-034", group, "Chặn unauthenticated (401) trên API Zones/Tables/Split", tc_034)
    runner.run("TC-P1-035", group, "CRUD Zone (POST/PUT/PATCH/DELETE) & validation/404", tc_035)
    runner.run("TC-P1-036", group, "Chặn xóa khu vực còn bàn trực thuộc (409 Conflict)", tc_036)
    runner.run("TC-P1-037", group, "CRUD Table & validation capacity/status/zone_id", tc_037)
    runner.run("TC-P1-038", group, "Lọc tables theo zone_id/status/include_inactive", tc_038)
    runner.run("TC-P1-039", group, "RBAC Zones & Tables cho cashier và barista", tc_039)
    runner.run("TC-P1-040", group, "Tự đổi trạng thái bàn available ↔ occupied khi mở/hủy đơn", tc_040)
    runner.run("TC-P1-041", group, "Bàn có 2 đơn mở chỉ về available khi đóng hết đơn cuối", tc_041)
    runner.run("TC-P1-042", group, "Transfer (chuyển bàn) giữ nguyên đơn & cập nhật bàn nguồn/đích", tc_042)
    runner.run("TC-P1-043", group, "Chặn Transfer không hợp lệ (chính nó/trống/inactive/lệch đơn)", tc_043)
    runner.run("TC-P1-044", group, "Merge (ghép bàn) cộng dồn tiền & hủy đơn nguồn có lý do", tc_044)
    runner.run("TC-P1-045", group, "Chặn Merge không hợp lệ (bàn đích trống/chính nó/nguồn trống)", tc_045)
    runner.run("TC-P1-046", group, "Split (tách 1 phần món kèm Size/Topping) bảo toàn tiền & modifier", tc_046)
    runner.run("TC-P1-047", group, "Split nguyên dòng món sang cùng bàn nguồn", tc_047)
    runner.run("TC-P1-048", group, "Chặn Split không hợp lệ (hết món/vượt SL/đơn đóng/bàn sai)", tc_048)
    runner.run("TC-P1-049", group, "Audit logs ghi nhận đầy đủ zone/table/transfer/merge/split", tc_049)
