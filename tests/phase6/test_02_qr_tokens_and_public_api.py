"""TC-P6-013..026: QR Token backfill/rotate & Public Guest QR Order API (security, anti-IDOR, pricing, SSE)."""

from __future__ import annotations

import re
import time
from typing import Any, Dict

from common import (
    QR_TOKEN_RE,
    SkipTest,
    SseStreamClient,
    TestContext,
    TestRunner,
    assert_eq,
    assert_error_json,
    assert_no_public_leak,
    assert_status,
    assert_true,
    create_qa_category,
    create_qa_modifier_group,
    create_qa_product,
    create_qa_table,
    create_qa_zone,
    find_audit_logs,
    get_table_by_id,
    iter_all_audit_logs,
    list_all_tables,
    open_sqlite_rw_temp,
    parse_audit_details,
    vn_qr_prefix,
)


def run(runner: TestRunner, ctx: TestContext) -> None:
    group = "QR Token & Public Guest API"
    state: Dict[str, Any] = {}

    def _ensure_fixtures() -> Dict[str, Any]:
        if state.get("ready"):
            return state
        zone_active = create_qa_zone(ctx, "Active", is_active=True)
        zone_inactive = create_qa_zone(ctx, "Inactive", is_active=False)
        table_a = create_qa_table(ctx, zone_active["id"], "A", capacity=4)
        table_b = create_qa_table(ctx, zone_active["id"], "B", capacity=4)
        table_locked = create_qa_table(ctx, zone_active["id"], "Locked", capacity=2, is_active=False)
        table_in_dead_zone = create_qa_table(ctx, zone_inactive["id"], "DeadZone", capacity=2, is_active=True)

        cat = create_qa_category(ctx, "Menu")
        mod_req = create_qa_modifier_group(
            ctx,
            "SugarReq",
            selection_type="single",
            is_required=True,
            options=[
                {"name": "Ít đường", "price_adjustment": 0, "is_available": True, "sort_order": 1},
                {"name": "Ngọt bị tắt", "price_adjustment": 2_000, "is_available": False, "sort_order": 2},
            ],
        )
        mod_top = create_qa_modifier_group(
            ctx,
            "Topping",
            selection_type="multiple",
            is_required=False,
            options=[
                {"name": "Trân châu QA6", "price_adjustment": 10_000, "is_available": True, "sort_order": 1},
                {"name": "Thạch hết QA6", "price_adjustment": 8_000, "is_available": False, "sort_order": 2},
            ],
        )
        prod_priced = create_qa_product(
            ctx,
            cat["id"],
            "PRI",
            name=f"Trà Sữa QA6 {ctx.run_id[:4]}",
            base_price=40_000,
            status="available",
            variants=[
                {"name": "Size M", "price_adjustment": 0, "is_default": True, "sort_order": 1},
                {"name": "Size L", "price_adjustment": 10_000, "is_default": False, "sort_order": 2},
            ],
            modifier_group_ids=[mod_req["id"], mod_top["id"]],
        )
        prod_oos = create_qa_product(
            ctx,
            cat["id"],
            "OOS",
            name=f"Món Hết QA6 {ctx.run_id[:4]}",
            base_price=35_000,
            status="out_of_stock",
        )
        prod_inactive = create_qa_product(
            ctx,
            cat["id"],
            "INA",
            name=f"Món Ẩn QA6 {ctx.run_id[:4]}",
            base_price=30_000,
            status="inactive",
        )
        state.update(
            {
                "ready": True,
                "zone_active": zone_active,
                "zone_inactive": zone_inactive,
                "table_a": table_a,
                "table_b": table_b,
                "table_locked": table_locked,
                "table_in_dead_zone": table_in_dead_zone,
                "cat": cat,
                "mod_req": mod_req,
                "mod_top": mod_top,
                "prod_priced": prod_priced,
                "prod_oos": prod_oos,
                "prod_inactive": prod_inactive,
            }
        )
        return state

    def tc_013() -> None:
        tables = list_all_tables(ctx, role="admin", include_inactive=False)
        assert_true(len(tables) >= 12, f"Cần >= 12 bàn seed, thực tế {len(tables)}")
        tokens = []
        for t in tables:
            tok = t.get("qr_token")
            assert_true(
                isinstance(tok, str) and QR_TOKEN_RE.match(tok) is not None,
                f"Bàn '{t.get('name')}' có qr_token không hợp lệ (cần 32 hex chars): {tok!r}",
            )
            tokens.append(tok)
        assert_eq(len(set(tokens)), len(tokens), "Mọi bàn phải có qr_token duy nhất không trùng")

    def tc_014() -> None:
        f = _ensure_fixtures()
        all_tables = list_all_tables(ctx, role="admin", include_inactive=True)
        existing_tokens = {
            t["qr_token"] for t in all_tables if t["id"] != f["table_a"]["id"] and t.get("qr_token")
        }
        tok_a = f["table_a"].get("qr_token")
        assert_true(
            isinstance(tok_a, str) and QR_TOKEN_RE.match(tok_a) is not None,
            f"Bàn mới tạo phải tự sinh qr_token 32 hex chars, got {tok_a!r}",
        )
        assert_true(tok_a not in existing_tokens, "qr_token bàn mới phải khác toàn bộ bàn cũ")

    def tc_015() -> None:
        if ctx.mode != "spawned" or ctx.backend is None or ctx.db_path is None:
            raise SkipTest("Chỉ chạy ở chế độ spawned để kiểm tra backfill qr_token sau restart.")
        f = _ensure_fixtures()
        target_id = f["table_b"]["id"]
        old_tok = f["table_b"]["qr_token"]

        conn = open_sqlite_rw_temp(ctx.db_path)
        try:
            conn.execute("UPDATE cafe_tables SET qr_token = NULL WHERE id = ?", (target_id,))
            conn.commit()
        finally:
            conn.close()

        ctx.backend.restart()
        ctx.tokens.clear()

        refreshed = get_table_by_id(ctx, target_id, role="admin")
        new_tok = refreshed.get("qr_token")
        assert_true(
            isinstance(new_tok, str) and QR_TOKEN_RE.match(new_tok) is not None,
            f"Sau restart backend phải tự backfill qr_token 32 hex chars, got {new_tok!r}",
        )
        assert_true(new_tok != old_tok, "Token backfill mới nên khác token cũ đã xóa")
        f["table_b"] = refreshed

    def tc_016() -> None:
        f = _ensure_fixtures()
        tid = f["table_a"]["id"]
        tokens = ctx.ensure_demo_tokens()
        r_unauth = ctx.client.request("POST", f"/api/tables/{tid}/qr-token/rotate")
        assert_status(r_unauth, 401, "rotate unauth")
        for denied in ("barista", "cashier"):
            r_den = ctx.client.request("POST", f"/api/tables/{tid}/qr-token/rotate", token=tokens[denied])
            assert_status(r_den, 403, f"rotate {denied} phải 403")
        r_404 = ctx.client.request("POST", "/api/tables/nonexistent-table-qa6/qr-token/rotate", token=tokens["admin"])
        assert_status(r_404, 404, "rotate table lạ phải 404")
        r_mgr = ctx.client.request("POST", f"/api/tables/{tid}/qr-token/rotate", token=tokens["manager"])
        assert_status(r_mgr, 200, "rotate manager phải 200")
        assert_true(
            QR_TOKEN_RE.match(r_mgr.json_body.get("qr_token") or "") is not None,
            "manager rotate phải trả qr_token mới 32 hex chars",
        )
        f["table_a"] = r_mgr.json_body

    def tc_017() -> None:
        f = _ensure_fixtures()
        tid = f["table_a"]["id"]
        old_tok = f["table_a"]["qr_token"]
        admin_tok = ctx.ensure_demo_tokens()["admin"]

        r_rot = ctx.client.request("POST", f"/api/tables/{tid}/qr-token/rotate", token=admin_tok)
        assert_status(r_rot, 200, "admin rotate qr_token")
        new_tok = r_rot.json_body["qr_token"]
        assert_true(QR_TOKEN_RE.match(new_tok) is not None, f"new qr_token sai định dạng: {new_tok!r}")
        assert_true(new_tok != old_tok, "Token sau rotate phải khác token cũ")
        f["table_a"] = r_rot.json_body
        f["table_a_old_token"] = old_tok

        r_old = ctx.client.request("GET", f"/api/public/qr/{old_tok}/menu")
        assert_status(r_old, 404, "qr_token cũ sau rotate phải trả 404 ngay lập tức")
        r_new = ctx.client.request("GET", f"/api/public/qr/{new_tok}/menu")
        assert_status(r_new, 200, "qr_token mới sau rotate phải trả 200")

        logs = list(iter_all_audit_logs(ctx.client, admin_tok))
        rot_logs = find_audit_logs(logs, action="table.qr_token.rotate", entity_id=tid)
        assert_true(len(rot_logs) >= 1, "Thiếu audit_log table.qr_token.rotate")
        details = parse_audit_details(rot_logs[0])
        assert_eq(details.get("rotated"), True, "audit details rotated phải là true")
        assert_true(
            new_tok not in str(details) and old_tok not in str(details),
            "audit_log rotate không nên ghi raw qr_token",
        )

    def tc_018() -> None:
        f = _ensure_fixtures()
        tok_a = f["table_a"]["qr_token"]
        r = ctx.client.request("GET", f"/api/public/qr/{tok_a}/menu")
        assert_status(r, 200, "public menu không cần JWT")
        body = r.json_body
        for key in ("store", "table", "categories", "products", "modifier_groups"):
            assert_true(key in body, f"public menu thiếu trường '{key}'")
        assert_eq(body["table"]["id"], f["table_a"]["id"], "public menu sai table.id")
        prod_ids = {p["id"] for p in body["products"]}
        assert_true(f["prod_priced"]["id"] in prod_ids, "Thiếu món available trong public menu")
        assert_true(f["prod_oos"]["id"] not in prod_ids, "Public menu phải ẨN món out_of_stock")
        assert_true(f["prod_inactive"]["id"] not in prod_ids, "Public menu phải ẨN món inactive")

        groups_by_id = {g["id"]: g for g in body["modifier_groups"]}
        top_opts = [o["name"] for o in groups_by_id[f["mod_top"]["id"]]["options"]]
        assert_true("Trân châu QA6" in top_opts, "Thiếu topping available")
        assert_true("Thạch hết QA6" not in top_opts, "Public menu phải ẩn modifier option is_available=false")

    def tc_019() -> None:
        f = _ensure_fixtures()
        admin_tok = ctx.ensure_demo_tokens()["admin"]
        s_resp = ctx.client.request("GET", "/api/settings", token=admin_tok)
        assert_status(s_resp, 200, "GET /api/settings")
        bank_acc = str(s_resp.json_body.get("bank_account_no") or "").strip()

        tok_a = f["table_a"]["qr_token"]
        r = ctx.client.request("GET", f"/api/public/qr/{tok_a}/menu")
        assert_status(r, 200, "GET public menu for leak scan")
        forbidden_vals = [bank_acc] if len(bank_acc) >= 4 else []
        forbidden_vals.extend(["admin123", "manager123", "cashier123", "barista123", tok_a])
        assert_no_public_leak(
            r.json_body,
            "GET /api/public/qr/{tok}/menu",
            forbidden_values=forbidden_vals,
        )

    def tc_020() -> None:
        f = _ensure_fixtures()
        valid_item = {
            "product_id": f["prod_priced"]["id"],
            "quantity": 1,
            "modifier_option_ids": [f["mod_req"]["options"][0]["id"]],
        }
        bad_tokens = [
            "0" * 32,
            "invalid-token-qa6",
            "a" * 130,
            f["table_locked"]["qr_token"],
            f["table_in_dead_zone"]["qr_token"],
        ]
        for bad_tok in bad_tokens:
            r_menu = ctx.client.request("GET", f"/api/public/qr/{bad_tok}/menu")
            assert_status(r_menu, 404, f"menu bad/locked token={bad_tok[:12]}")
            r_ord = ctx.client.request(
                "POST",
                f"/api/public/qr/{bad_tok}/orders",
                json_body={"items": [valid_item]},
            )
            assert_status(r_ord, 404, f"order bad/locked token={bad_tok[:12]}")
            r_st = ctx.client.request("GET", f"/api/public/qr/{bad_tok}/requests/some-id")
            assert_status(r_st, 404, f"status bad/locked token={bad_tok[:12]}")

    def tc_021() -> None:
        f = _ensure_fixtures()
        tok_a = f["table_a"]["qr_token"]
        req_opt_id = f["mod_req"]["options"][0]["id"]
        good_item = {
            "product_id": f["prod_priced"]["id"],
            "quantity": 1,
            "modifier_option_ids": [req_opt_id],
        }
        invalid_payloads = [
            ("empty items", {"items": []}),
            ("items > 50", {"items": [good_item] * 51}),
            ("quantity = 0", {"items": [{**good_item, "quantity": 0}]}),
            ("quantity = -2", {"items": [{**good_item, "quantity": -2}]}),
            ("quantity = 100", {"items": [{**good_item, "quantity": 100}]}),
            ("out_of_stock product", {"items": [{"product_id": f["prod_oos"]["id"], "quantity": 1}]}),
            ("inactive product", {"items": [{"product_id": f["prod_inactive"]["id"], "quantity": 1}]}),
            ("missing required modifier", {"items": [{"product_id": f["prod_priced"]["id"], "quantity": 1}]}),
            ("customer_name > 100", {"customer_name": "A" * 101, "items": [good_item]}),
            ("customer_phone > 30", {"customer_phone": "0" * 31, "items": [good_item]}),
            ("notes > 500", {"notes": "N" * 501, "items": [good_item]}),
        ]
        for label, body in invalid_payloads:
            r = ctx.client.request("POST", f"/api/public/qr/{tok_a}/orders", json_body=body)
            assert_status(r, 400, f"validation {label}")
            assert_error_json(r, f"validation {label}")

    def tc_022() -> None:
        f = _ensure_fixtures()
        tok_a = f["table_a"]["qr_token"]
        size_l = next(v for v in f["prod_priced"]["variants"] if v["name"] == "Size L")
        req_opt = next(o for o in f["mod_req"]["options"] if o["is_available"])
        top_opt = next(o for o in f["mod_top"]["options"] if o["is_available"])
        # Expected: (40,000 + 10,000 Size L + 0 Sugar + 10,000 Topping) * 2 = 120,000
        expected_unit = 60_000
        expected_total = 120_000

        r = ctx.client.request(
            "POST",
            f"/api/public/qr/{tok_a}/orders",
            json_body={
                "customer_name": "Khách Giả Giá QA6",
                "customer_phone": "0909123456",
                "notes": "Ít đá nhé",
                "estimated_total": 0,
                "total_amount": 1,
                "items": [
                    {
                        "product_id": f["prod_priced"]["id"],
                        "variant_id": size_l["id"],
                        "quantity": 2,
                        "modifier_option_ids": [req_opt["id"], top_opt["id"]],
                        "unit_price": 1,
                        "line_total": 2,
                        "notes": "Ly riêng",
                    }
                ],
            },
        )
        assert_status(r, 201, "submit QR order with forged prices")
        view = r.json_body
        assert_eq(view["status"], "pending", "status phải pending")
        assert_eq(view["estimated_total"], expected_total, "Server phải tự tính estimated_total, bỏ qua giá giả")
        assert_eq(view["items"][0]["unit_price"], expected_unit, "Server phải tự tính unit_price")
        assert_eq(view["items"][0]["line_total"], expected_total, "Server phải tự tính line_total")
        f["req_1"] = view

    def tc_023() -> None:
        f = _ensure_fixtures()
        prefix = vn_qr_prefix()
        code1 = f["req_1"]["request_code"]
        assert_true(
            re.match(rf"^{re.escape(prefix)}\d{{4}}$", code1) is not None,
            f"request_code 1 sai định dạng {prefix}XXXX: {code1!r}",
        )
        seq1 = int(code1[len(prefix) :])

        tok_b = f["table_b"]["qr_token"]
        req_opt = next(o for o in f["mod_req"]["options"] if o["is_available"])
        r2 = ctx.client.request(
            "POST",
            f"/api/public/qr/{tok_b}/orders",
            json_body={
                "customer_name": "Khách Bàn B QA6",
                "items": [
                    {
                        "product_id": f["prod_priced"]["id"],
                        "quantity": 1,
                        "modifier_option_ids": [req_opt["id"]],
                    }
                ],
            },
        )
        assert_status(r2, 201, "submit QR order #2")
        code2 = r2.json_body["request_code"]
        assert_true(
            re.match(rf"^{re.escape(prefix)}\d{{4}}$", code2) is not None,
            f"request_code 2 sai định dạng {prefix}XXXX: {code2!r}",
        )
        seq2 = int(code2[len(prefix) :])
        assert_eq(seq2, seq1 + 1, "Mã QR request phải tăng tuần tự +1")
        f["req_2"] = r2.json_body

    def tc_024() -> None:
        f = _ensure_fixtures()
        cashier_tok = ctx.ensure_demo_tokens()["cashier"]
        tok_a = f["table_a"]["qr_token"]
        req_opt = next(o for o in f["mod_req"]["options"] if o["is_available"])

        with SseStreamClient(ctx.base_url, bearer_token=cashier_tok) as sse:
            assert_eq(sse.status, 200, "SSE connect")
            sse.wait_for_event("connected", timeout=2.0)
            t0 = time.monotonic()
            r = ctx.client.request(
                "POST",
                f"/api/public/qr/{tok_a}/orders",
                json_body={
                    "customer_name": "Khách SSE QA6",
                    "items": [
                        {
                            "product_id": f["prod_priced"]["id"],
                            "quantity": 1,
                            "modifier_option_ids": [req_opt["id"]],
                        }
                    ],
                },
            )
            assert_status(r, 201, "submit QR order for SSE")
            req_view = r.json_body
            evt = sse.wait_for_event(
                "qr_order.created",
                timeout=2.5,
                predicate=lambda e: isinstance(e.json, dict)
                and e.json.get("data", {}).get("request_id") == req_view["id"],
            )
            elapsed = evt.received_at - t0
            assert_true(elapsed < 2.0, f"SSE qr_order.created chậm quá 2s: {elapsed:.2f}s")
            data = evt.json["data"]
            assert_eq(data.get("request_code"), req_view["request_code"], "SSE sai request_code")
            assert_eq(data.get("table_id"), f["table_a"]["id"], "SSE sai table_id")
            assert_eq(data.get("item_count"), 1, "SSE sai item_count")
            assert_eq(data.get("estimated_total"), req_view["estimated_total"], "SSE sai estimated_total")

    def tc_025() -> None:
        f = _ensure_fixtures()
        tok_a = f["table_a"]["qr_token"]
        req_1 = f["req_1"]
        r = ctx.client.request("GET", f"/api/public/qr/{tok_a}/requests/{req_1['id']}")
        assert_status(r, 200, "public poll status đúng bàn")
        body = r.json_body
        assert_eq(body["id"], req_1["id"], "sai id")
        assert_eq(body["request_code"], req_1["request_code"], "sai request_code")
        assert_eq(body["status"], "pending", "status phải pending")
        assert_eq(body["estimated_total"], req_1["estimated_total"], "sai estimated_total")
        assert_true("table_id" not in body, "Public status không cần lộ table_id nội bộ")
        assert_true("approved_order_id" not in body, "Public status không được lộ approved_order_id nội bộ")
        assert_no_public_leak(body, "public qr request status")

    def tc_026() -> None:
        f = _ensure_fixtures()
        tok_b = f["table_b"]["qr_token"]
        tok_a = f["table_a"]["qr_token"]
        old_tok_a = f.get("table_a_old_token")
        req_1 = f["req_1"]
        req_2 = f["req_2"]

        # B đọc request của A -> 404
        r_b_read_a = ctx.client.request("GET", f"/api/public/qr/{tok_b}/requests/{req_1['id']}")
        assert_status(r_b_read_a, 404, "IDOR: bàn B đọc request bàn A phải 404")
        # A đọc request của B -> 404
        r_a_read_b = ctx.client.request("GET", f"/api/public/qr/{tok_a}/requests/{req_2['id']}")
        assert_status(r_a_read_b, 404, "IDOR: bàn A đọc request bàn B phải 404")
        # Token cũ sau rotate đọc request -> 404
        if old_tok_a:
            r_old = ctx.client.request("GET", f"/api/public/qr/{old_tok_a}/requests/{req_1['id']}")
            assert_status(r_old, 404, "qr_token cũ đọc request phải 404")
        # request_id lạ -> 404
        r_missing = ctx.client.request("GET", f"/api/public/qr/{tok_a}/requests/nonexistent-req-id")
        assert_status(r_missing, 404, "request_id lạ phải 404")

    runner.run("TC-P6-013", group, "12 bàn seed đều có qr_token duy nhất 32 hex chars", tc_013)
    runner.run("TC-P6-014", group, "Tạo bàn mới tự sinh qr_token 32 hex chars duy nhất", tc_014)
    runner.run("TC-P6-015", group, "Tự backfill qr_token còn thiếu khi restart server (Spawned)", tc_015)
    runner.run("TC-P6-016", group, "RBAC POST /api/tables/{id}/qr-token/rotate (admin/manager only)", tc_016)
    runner.run("TC-P6-017", group, "Rotate đổi mã mới, mã cũ trả 404 ngay & ghi audit_logs", tc_017)
    runner.run("TC-P6-018", group, "Public menu không JWT, chỉ trả món available & topping bật", tc_018)
    runner.run("TC-P6-019", group, "Public menu không rò rỉ giá vốn/bank/password_hash/pin_hash/qr_token", tc_019)
    runner.run("TC-P6-020", group, "Token sai / bàn inactive / khu vực inactive trả 404 toàn bộ public API", tc_020)
    runner.run("TC-P6-021", group, "Validation POST /api/public/qr/{tok}/orders (giỏ rỗng/OOS/qty/length)", tc_021)
    runner.run("TC-P6-022", group, "Server-side pricing bỏ qua unit_price/estimated_total giả từ client", tc_022)
    runner.run("TC-P6-023", group, "Sinh mã tuần tự QR-YYYYMMDD-0001 theo múi giờ VN", tc_023)
    runner.run("TC-P6-024", group, "Phát SSE qr_order.created (< 2s) khi khách gửi đơn QR", tc_024)
    runner.run("TC-P6-025", group, "GET trạng thái yêu cầu QR đúng bàn (không lộ ID nội bộ)", tc_025)
    runner.run("TC-P6-026", group, "Chống IDOR: qr_token bàn B đọc request bàn A trả 404", tc_026)
