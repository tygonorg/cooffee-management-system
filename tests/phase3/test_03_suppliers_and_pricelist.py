"""TC-P3-017..026: Suppliers CRUD, VietQR normalization, Unicode search & supplier price list."""

from __future__ import annotations

from common import (
    TestContext,
    TestRunner,
    assert_eq,
    assert_error_json,
    assert_status,
    assert_true,
    create_qa_ingredient,
    create_qa_supplier,
)


def run(runner: TestRunner, ctx: TestContext) -> None:
    group = "Suppliers & Price List"
    state: dict = {}

    def tc_017() -> None:
        toks = ctx.ensure_demo_tokens()
        endpoints = [
            ("GET", "/api/suppliers", None),
            ("POST", "/api/suppliers", {"code": "X", "name": "X"}),
            ("GET", "/api/suppliers/payables-summary", None),
            ("GET", "/api/suppliers/non-existent-id", None),
            ("PUT", "/api/suppliers/non-existent-id", {"name": "Y"}),
            ("PATCH", "/api/suppliers/non-existent-id", {"name": "Y"}),
            ("PUT", "/api/suppliers/non-existent-id/ingredients", {"items": []}),
        ]
        for method, path, body in endpoints:
            unauth = ctx.client.request(method, path, json_body=body)
            assert_status(unauth, 401, f"unauth {method} {path}")
            for role in ("cashier", "barista"):
                r = ctx.client.request(method, path, token=toks[role], json_body=body)
                assert_status(r, 403, f"{role} {method} {path}")

    def tc_018() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        code_raw = f"  ncc-norm-{ctx.run_id[:5].lower()}  "
        resp = ctx.client.request(
            "POST",
            "/api/suppliers",
            token=tok,
            json_body={
                "code": code_raw,
                "name": "  Nhà cung cấp Sữa Đặc Đà Lạt  ",
                "contact_name": "Chị Mai",
                "phone": "0909 123 456",
                "email": "mai@dalatmilk.vn",
                "address": "Đà Lạt, Lâm Đồng",
                "bank_bin": " 970436 ",
                "bank_account_no": "0071 0099 8877",
                "bank_account_name": "  cong ty sua da lat  ",
                "payment_term_days": 14,
                "notes": "Giao sáng thứ 3",
                "is_active": True,
            },
        )
        assert_status(resp, 201, "POST /api/suppliers normalize")
        s = resp.json_body
        state["norm_sup"] = s
        assert_eq(s["code"], code_raw.strip().upper(), "code phải được UPPERCASE & trim")
        assert_eq(s["name"], "Nhà cung cấp Sữa Đặc Đà Lạt", "name phải được trim")
        assert_eq(s["bank_bin"], "970436", "bank_bin phải trim")
        assert_eq(s["bank_account_no"], "007100998877", "bank_account_no phải bỏ khoảng trắng")
        assert_eq(
            s["bank_account_name"],
            "CONG TY SUA DA LAT",
            "bank_account_name phải UPPERCASE & trim",
        )
        assert_eq(s["payment_term_days"], 14, "payment_term_days phải khớp")

    def tc_019() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        bad_payloads = [
            {"code": "   ", "name": "Tên hợp lệ"},
            {"code": "QA-EMPTY-NAME", "name": "   "},
            {"code": "QA-NEG-TERM", "name": "Âm công nợ", "payment_term_days": -1},
        ]
        for payload in bad_payloads:
            r = ctx.client.request("POST", "/api/suppliers", token=tok, json_body=payload)
            assert_status(r, 400, f"POST /api/suppliers invalid {payload}")
            assert_error_json(r, f"POST /api/suppliers invalid {payload}")

    def tc_020() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        existing_code = state["norm_sup"]["code"]
        r = ctx.client.request(
            "POST",
            "/api/suppliers",
            token=tok,
            json_body={"code": existing_code.lower(), "name": "Trùng mã khác hoa thường"},
        )
        assert_status(r, 409, "POST /api/suppliers duplicate code")
        assert_error_json(r, "POST /api/suppliers duplicate code")

    def tc_021() -> None:
        mgr_tok = ctx.ensure_demo_tokens()["manager"]
        s2 = create_qa_supplier(ctx, "mgr", role="manager", name="NCC Quản lý tạo")
        state["mgr_sup"] = s2

        upd = ctx.client.request(
            "PATCH",
            f"/api/suppliers/{s2['id']}",
            token=mgr_tok,
            json_body={
                "bank_account_no": "1122 3344 55",
                "bank_account_name": "nguyen van quan ly",
                "payment_term_days": 21,
            },
        )
        assert_status(upd, 200, "PATCH /api/suppliers/{id} by manager")
        assert_eq(upd.json_body["bank_account_no"], "1122334455", "Update bỏ dấu cách STK")
        assert_eq(upd.json_body["bank_account_name"], "NGUYEN VAN QUAN LY", "Update UPPERCASE tên TK")
        assert_eq(upd.json_body["payment_term_days"], 21, "Update payment_term_days")

        # Update colliding with another supplier's code -> 409
        dup = ctx.client.request(
            "PUT",
            f"/api/suppliers/{s2['id']}",
            token=mgr_tok,
            json_body={"code": state["norm_sup"]["code"]},
        )
        assert_status(dup, 409, "PUT /api/suppliers duplicate code")

        # Non-existent ID -> 404
        nf = ctx.client.request(
            "PUT",
            "/api/suppliers/00000000-0000-0000-0000-000000000000",
            token=mgr_tok,
            json_body={"name": "Ghost"},
        )
        assert_status(nf, 404, "PUT /api/suppliers unknown id")

    def tc_022() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        # Vietnamese Unicode case-insensitive search (SQLite lowercase + PG ILIKE)
        r_sua = ctx.client.request("GET", "/api/suppliers", token=tok, query={"search": "sữa"})
        assert_status(r_sua, 200, "GET /api/suppliers?search=sữa")
        codes_sua = {s["code"] for s in r_sua.json_body}
        assert_true("NCC-002" in codes_sua, "Tìm 'sữa' phải ra NCC-002")
        assert_true(state["norm_sup"]["code"] in codes_sua, "Tìm 'sữa' phải ra NCC mới tạo")

        r_dl = ctx.client.request("GET", "/api/suppliers", token=tok, query={"search": "đà lạt"})
        assert_status(r_dl, 200, "GET /api/suppliers?search=đà lạt")
        assert_true(
            any(s["id"] == state["norm_sup"]["id"] for s in r_dl.json_body),
            "Tìm 'đà lạt' không phân biệt hoa/thường phải ra NCC Đà Lạt",
        )

        bad_bool = ctx.client.request("GET", "/api/suppliers", token=tok, query={"is_active": "maybe"})
        assert_status(bad_bool, 400, "GET /api/suppliers?is_active=maybe")

    def tc_023() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        sid = state["norm_sup"]["id"]
        resp = ctx.client.request("GET", f"/api/suppliers/{sid}", token=tok)
        assert_status(resp, 200, "GET /api/suppliers/{id}")
        d = resp.json_body
        assert_eq(d["total_orders_count"], 0, "NCC mới chưa có PO")
        assert_eq(d["unpaid_po_count"], 0, "NCC mới unpaid_po_count == 0")
        assert_eq(d["overdue_po_count"], 0, "NCC mới overdue_po_count == 0")
        assert_eq(d["outstanding_balance"], 0, "NCC mới outstanding_balance == 0")
        assert_eq(d["ingredients"], [], "NCC mới chưa có bảng giá nguyên liệu")

        nf = ctx.client.request("GET", "/api/suppliers/00000000-0000-0000-0000-000000000000", token=tok)
        assert_status(nf, 404, "GET /api/suppliers unknown id")

    def tc_024() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        ing1 = create_qa_ingredient(ctx, "sup-p1", name="Hạt điều rang QA", last_purchase_price=150_000)
        ing2 = create_qa_ingredient(ctx, "sup-p2", name="Đường nâu QA", last_purchase_price=40_000)
        state["ing1"] = ing1
        state["ing2"] = ing2
        sid = state["norm_sup"]["id"]

        put1 = ctx.client.request(
            "PUT",
            f"/api/suppliers/{sid}/ingredients",
            token=tok,
            json_body={
                "items": [
                    {
                        "ingredient_id": ing1["id"],
                        "last_unit_price": 155_000,
                        "lead_time_days": 2,
                        "notes": "Bao 1kg",
                    },
                    {
                        "ingredient_id": ing2["id"],
                        "last_unit_price": 42_000,
                        "lead_time_days": 3,
                        "notes": "Giao chiều",
                    },
                ]
            },
        )
        assert_status(put1, 200, "PUT /api/suppliers/{id}/ingredients (2 items)")
        rows1 = {r["ingredient_id"]: r for r in put1.json_body["ingredients"]}
        assert_eq(len(rows1), 2, "Phải có đúng 2 dòng bảng giá")
        assert_eq(rows1[ing1["id"]]["last_unit_price"], 155_000, "last_unit_price ing1 phải khớp")
        assert_eq(rows1[ing1["id"]]["lead_time_days"], 2, "lead_time_days ing1 phải khớp")

        # Replace with only 1 item and updated price
        put2 = ctx.client.request(
            "PUT",
            f"/api/suppliers/{sid}/ingredients",
            token=tok,
            json_body={
                "items": [
                    {
                        "ingredient_id": ing1["id"],
                        "last_unit_price": 160_000,
                        "lead_time_days": 1,
                        "notes": "Giá mới",
                    }
                ]
            },
        )
        assert_status(put2, 200, "PUT /api/suppliers/{id}/ingredients (replace 1 item)")
        rows2 = put2.json_body["ingredients"]
        assert_eq(len(rows2), 1, "PUT replace phải còn đúng 1 dòng")
        assert_eq(rows2[0]["last_unit_price"], 160_000, "Giá mới phải cập nhật")

    def tc_025() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        sid = state["norm_sup"]["id"]
        ing1_id = state["ing1"]["id"]
        bad_bodies = [
            {"items": [{"ingredient_id": ing1_id, "last_unit_price": -100, "lead_time_days": 1}]},
            {"items": [{"ingredient_id": ing1_id, "last_unit_price": 1000, "lead_time_days": -2}]},
            {"items": [{"ingredient_id": "unknown-ing-id", "last_unit_price": 1000, "lead_time_days": 1}]},
        ]
        for body in bad_bodies:
            r = ctx.client.request("PUT", f"/api/suppliers/{sid}/ingredients", token=tok, json_body=body)
            assert_status(r, 400, f"PUT /api/suppliers/ingredients invalid {body}")

    def tc_026() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        sid = state["mgr_sup"]["id"]
        off = ctx.client.request("PATCH", f"/api/suppliers/{sid}", token=tok, json_body={"is_active": False})
        assert_status(off, 200, "disable supplier")
        assert_eq(off.json_body["is_active"], False, "is_active phải là False")

        inactive_list = ctx.client.request("GET", "/api/suppliers", token=tok, query={"is_active": "false"})
        assert_status(inactive_list, 200, "list inactive suppliers")
        assert_true(
            any(s["id"] == sid for s in inactive_list.json_body),
            "Danh sách is_active=false phải chứa NCC đã tắt",
        )
        active_list = ctx.client.request("GET", "/api/suppliers", token=tok, query={"is_active": "true"})
        assert_status(active_list, 200, "list active suppliers")
        assert_true(
            all(s["id"] != sid for s in active_list.json_body),
            "Danh sách is_active=true không được chứa NCC đã tắt",
        )

    runner.run("TC-P3-017", group, "RBAC /api/suppliers*: unauth 401 & cashier/barista 403", tc_017)
    runner.run("TC-P3-018", group, "Tạo NCC & chuẩn hóa code/bank_account_name UPPERCASE + STK", tc_018)
    runner.run("TC-P3-019", group, "Validation tạo NCC (trống mã/tên, payment_term_days âm)", tc_019)
    runner.run("TC-P3-020", group, "Chặn trùng code NCC khác hoa/thường (409 Conflict)", tc_020)
    runner.run("TC-P3-021", group, "Manager tạo/sửa NCC, trùng code 409 & ID lạ 404", tc_021)
    runner.run("TC-P3-022", group, "Tìm kiếm NCC tiếng Việt khác hoa/thường & bool validation", tc_022)
    runner.run("TC-P3-023", group, "Chi tiết NCC mới kèm KPI công nợ bằng 0 & ID lạ 404", tc_023)
    runner.run("TC-P3-024", group, "PUT /api/suppliers/{id}/ingredients tạo & thay thế bảng giá", tc_024)
    runner.run("TC-P3-025", group, "Validation bảng giá NCC (giá âm, lead time âm, NL lạ)", tc_025)
    runner.run("TC-P3-026", group, "Ngưng hoạt động NCC & lọc ?is_active=true|false", tc_026)
