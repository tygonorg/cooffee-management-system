"""TC-P0-069..080: Store settings, VietQR validation & dashboard overview KPIs."""

from __future__ import annotations

from typing import Any, Dict

from common import (
    TestContext,
    TestRunner,
    assert_eq,
    assert_no_secret_keys,
    assert_status,
    assert_true,
)


def _settings_payload_from(current: Dict[str, Any], **overrides: Any) -> Dict[str, Any]:
    payload = {
        "store_name": current["store_name"],
        "address": current["address"],
        "phone": current["phone"],
        "bank_bin": current["bank_bin"],
        "bank_account_no": current["bank_account_no"],
        "bank_account_name": current["bank_account_name"],
        "vat_percent": current["vat_percent"],
        "receipt_paper_width": current["receipt_paper_width"],
        "receipt_footer": current["receipt_footer"],
        "timezone": current["timezone"],
    }
    payload.update(overrides)
    return payload


def run(runner: TestRunner, ctx: TestContext) -> None:
    group_settings = "Settings & VietQR"
    group_overview = "Dashboard Overview"

    original_settings: Dict[str, Any] = {}

    def _capture_original(admin_token: str) -> Dict[str, Any]:
        if not original_settings:
            resp = ctx.client.request("GET", "/api/settings", token=admin_token)
            assert_status(resp, 200, "capture original settings")
            original_settings.update(resp.json_body)
        return original_settings

    def _restore_original(admin_token: str) -> None:
        if original_settings:
            ctx.client.request(
                "PUT",
                "/api/settings",
                token=admin_token,
                json_body=_settings_payload_from(original_settings),
            )

    def tc_069() -> None:
        tokens = ctx.ensure_demo_tokens()
        _capture_original(tokens["admin"])
        required_keys = (
            "id",
            "store_name",
            "address",
            "phone",
            "bank_bin",
            "bank_account_no",
            "bank_account_name",
            "vat_percent",
            "receipt_paper_width",
            "receipt_footer",
            "timezone",
            "updated_at",
        )
        for role, tok in tokens.items():
            resp = ctx.client.request("GET", "/api/settings", token=tok)
            assert_status(resp, 200, f"{role} GET /api/settings")
            body = resp.json_body
            for k in required_keys:
                assert_true(k in body, f"{role} thiếu trường settings.{k}")
            assert_eq(body["id"], 1, f"{role} settings.id")

    def tc_070() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        orig = _capture_original(tok)
        try:
            payload = _settings_payload_from(
                orig,
                store_name="Cà Phê Test QA",
                address="99 Pasteur, Quận 1, TP.HCM",
                phone="0909 111 222",
                vat_percent=8,
                receipt_paper_width="58mm",
            )
            upd = ctx.client.request("PUT", "/api/settings", token=tok, json_body=payload)
            assert_status(upd, 200, "PUT /api/settings valid")
            got = ctx.client.request("GET", "/api/settings", token=tok)
            assert_status(got, 200, "GET /api/settings after PUT")
            assert_eq(got.json_body["store_name"], "Cà Phê Test QA", "persisted store_name")
            assert_eq(got.json_body["vat_percent"], 8, "persisted vat_percent")
            assert_eq(got.json_body["receipt_paper_width"], "58mm", "persisted receipt_paper_width")
        finally:
            _restore_original(tok)

    def tc_071() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        orig = _capture_original(tok)
        try:
            payload = _settings_payload_from(
                orig,
                store_name="  Cà Phê Trim  ",
                address="  45 Lê Lợi  ",
                phone="  0909 888 777  ",
                bank_bin="  970436  ",
                bank_account_no=" 1234 5678 90 ",
                bank_account_name="  nguyen minh quan  ",
                receipt_footer="  Hẹn gặp lại!  ",
                timezone="  Asia/Ho_Chi_Minh  ",
            )
            upd = ctx.client.request("PUT", "/api/settings", token=tok, json_body=payload)
            assert_status(upd, 200, "PUT normalization")
            body = upd.json_body
            assert_eq(body["store_name"], "Cà Phê Trim", "store_name trimmed")
            assert_eq(body["address"], "45 Lê Lợi", "address trimmed")
            assert_eq(body["phone"], "0909 888 777", "phone trimmed")
            assert_eq(body["bank_bin"], "970436", "bank_bin trimmed")
            assert_eq(body["bank_account_no"], "1234567890", "bank_account_no spaces stripped")
            assert_eq(body["bank_account_name"], "NGUYEN MINH QUAN", "bank_account_name uppercased")
            assert_eq(body["receipt_footer"], "Hẹn gặp lại!", "receipt_footer trimmed")
            assert_eq(body["timezone"], "Asia/Ho_Chi_Minh", "timezone trimmed")
        finally:
            _restore_original(tok)

    def tc_072() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        orig = _capture_original(tok)
        try:
            for bad_vat in (-1, 101, 150):
                resp = ctx.client.request(
                    "PUT", "/api/settings", token=tok, json_body=_settings_payload_from(orig, vat_percent=bad_vat)
                )
                assert_status(resp, 400, f"invalid vat_percent={bad_vat}")
            for good_vat in (0, 8, 100):
                resp = ctx.client.request(
                    "PUT", "/api/settings", token=tok, json_body=_settings_payload_from(orig, vat_percent=good_vat)
                )
                assert_status(resp, 200, f"valid vat_percent={good_vat}")
                assert_eq(resp.json_body["vat_percent"], good_vat, "vat_percent")
        finally:
            _restore_original(tok)

    def tc_073() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        orig = _capture_original(tok)
        try:
            for bad_width in ("100mm", "76mm", ""):
                resp = ctx.client.request(
                    "PUT",
                    "/api/settings",
                    token=tok,
                    json_body=_settings_payload_from(orig, receipt_paper_width=bad_width),
                )
                assert_status(resp, 400, f"invalid paper width {bad_width!r}")
            for good_width in ("58mm", "80mm"):
                resp = ctx.client.request(
                    "PUT",
                    "/api/settings",
                    token=tok,
                    json_body=_settings_payload_from(orig, receipt_paper_width=good_width),
                )
                assert_status(resp, 200, f"valid paper width {good_width!r}")
                assert_eq(resp.json_body["receipt_paper_width"], good_width, "receipt_paper_width")
        finally:
            _restore_original(tok)

    def tc_074() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        orig = _capture_original(tok)
        for overrides, label in (
            ({"store_name": "   "}, "blank store_name"),
            ({"timezone": "   "}, "blank timezone"),
        ):
            resp = ctx.client.request(
                "PUT", "/api/settings", token=tok, json_body=_settings_payload_from(orig, **overrides)
            )
            assert_status(resp, 400, label)

    def tc_075() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        orig = _capture_original(tok)
        try:
            bad = ctx.client.request(
                "PUT", "/api/settings", token=tok, json_body=_settings_payload_from(orig, bank_bin="97AB22")
            )
            assert_status(bad, 400, "non-digit bank_bin")
            for good_bin in ("", "970436"):
                ok = ctx.client.request(
                    "PUT", "/api/settings", token=tok, json_body=_settings_payload_from(orig, bank_bin=good_bin)
                )
                assert_status(ok, 200, f"valid bank_bin {good_bin!r}")
        finally:
            _restore_original(tok)

    def tc_076() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        orig = _capture_original(tok)
        try:
            assert_status(
                ctx.client.request(
                    "PUT",
                    "/api/settings",
                    token=tok,
                    json_body=_settings_payload_from(orig, bank_bin="", bank_account_no=""),
                ),
                200,
                "clear VietQR fields",
            )
            ov_off = ctx.client.request("GET", "/api/dashboard/overview", token=tok)
            assert_status(ov_off, 200, "overview VietQR off")
            assert_eq(ov_off.json_body["vietqr_configured"], False, "vietqr_configured=false")

            assert_status(
                ctx.client.request(
                    "PUT",
                    "/api/settings",
                    token=tok,
                    json_body=_settings_payload_from(orig, bank_bin="970422", bank_account_no="0901234567"),
                ),
                200,
                "restore VietQR fields",
            )
            ov_on = ctx.client.request("GET", "/api/dashboard/overview", token=tok)
            assert_status(ov_on, 200, "overview VietQR on")
            assert_eq(ov_on.json_body["vietqr_configured"], True, "vietqr_configured=true")
        finally:
            _restore_original(tok)

    def tc_077() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        orig = _capture_original(tok)
        try:
            vn_name = "Cà Phê Sài Gòn — Đậm Đà!"
            vn_addr = "Số 12 Nguyễn Thị Minh Khai, Phường Bến Nghé, TP. Hồ Chí Minh"
            vn_footer = "Cảm ơn quý khách đã ủng hộ quán! Chúc một ngày tốt lành."
            upd = ctx.client.request(
                "PUT",
                "/api/settings",
                token=tok,
                json_body=_settings_payload_from(
                    orig,
                    store_name=vn_name,
                    address=vn_addr,
                    receipt_footer=vn_footer,
                    receipt_paper_width="58mm",
                ),
            )
            assert_status(upd, 200, "save UTF-8 Vietnamese settings")
            got = ctx.client.request("GET", "/api/settings", token=tok)
            assert_status(got, 200, "read back UTF-8 Vietnamese settings")
            assert_eq(got.json_body["store_name"], vn_name, "store_name UTF-8")
            assert_eq(got.json_body["address"], vn_addr, "address UTF-8")
            assert_eq(got.json_body["receipt_footer"], vn_footer, "receipt_footer UTF-8")
        finally:
            _restore_original(tok)

    def tc_078() -> None:
        tokens = ctx.ensure_demo_tokens()
        users_resp = ctx.client.request("GET", "/api/users", token=tokens["admin"])
        assert_status(users_resp, 200, "list users for KPI cross-check")
        users = users_resp.json_body
        expected_total = len(users)
        expected_active = sum(1 for u in users if u["is_active"])
        expected_pin = sum(1 for u in users if u["has_pin"])

        for role in ("admin", "manager"):
            resp = ctx.client.request("GET", "/api/dashboard/overview", token=tokens[role])
            assert_status(resp, 200, f"{role} overview")
            body = resp.json_body
            assert_eq(body["total_users"], expected_total, f"{role}.total_users")
            assert_eq(body["active_users"], expected_active, f"{role}.active_users")
            assert_eq(body["pin_enabled_users"], expected_pin, f"{role}.pin_enabled_users")
            assert_true(
                isinstance(body["recent_audit_count"], int) and body["recent_audit_count"] >= 1,
                f"{role}.recent_audit_count phải >= 1",
            )

    def tc_079() -> None:
        tokens = ctx.ensure_demo_tokens()
        for role in ("cashier", "barista"):
            resp = ctx.client.request("GET", "/api/dashboard/overview", token=tokens[role])
            assert_status(resp, 200, f"{role} overview")
            body = resp.json_body
            for k in ("total_users", "active_users", "pin_enabled_users", "recent_audit_count"):
                assert_eq(body.get(k), None, f"{role}.{k} phải bị ẩn (null)")

    def tc_080() -> None:
        tokens = ctx.ensure_demo_tokens()
        resp = ctx.client.request("GET", "/api/dashboard/overview", token=tokens["cashier"])
        assert_status(resp, 200, "overview metadata")
        body = resp.json_body
        for k in ("current_user", "store", "db_driver", "version", "vietqr_configured"):
            assert_true(k in body, f"Thiếu trường overview.{k}")
        assert_no_secret_keys(body, "GET /api/dashboard/overview")

    runner.run("TC-P0-069", group_settings, "GET /api/settings mở cho cả 4 vai trò", tc_069)
    runner.run("TC-P0-070", group_settings, "PUT /api/settings (admin) cập nhật & lưu bền vững", tc_070)
    runner.run("TC-P0-071", group_settings, "Chuẩn hóa bank_account_no & bank_account_name khi lưu", tc_071)
    runner.run("TC-P0-072", group_settings, "Validation vat_percent (0..100, chặn âm & >100)", tc_072)
    runner.run("TC-P0-073", group_settings, "Validation receipt_paper_width (80mm/58mm)", tc_073)
    runner.run("TC-P0-074", group_settings, "Validation store_name & timezone không được rỗng", tc_074)
    runner.run("TC-P0-075", group_settings, "Validation bank_bin chỉ nhận chữ số hoặc rỗng", tc_075)
    runner.run("TC-P0-076", group_settings, "Cờ vietqr_configured cập nhật đúng trên Overview", tc_076)
    runner.run("TC-P0-077", group_settings, "Lưu & đọc nguyên vẹn UTF-8 tiếng Việt", tc_077)

    runner.run("TC-P0-078", group_overview, "admin & manager thấy đủ KPI khớp số liệu thực", tc_078)
    runner.run("TC-P0-079", group_overview, "cashier & barista bị ẩn toàn bộ KPI quản trị", tc_079)
    runner.run("TC-P0-080", group_overview, "Overview trả đủ metadata & không rò rỉ hash", tc_080)
