"""TC-P2-057..074: Close shift, VND denominations (500k->1k), 2-party PIN handover, Z-Report & history."""

from __future__ import annotations

import json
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
    decompose_vnd,
    ensure_qa_user,
    get_current_shift,
    iter_all_audit_logs,
    make_denominations,
    open_sqlite_readonly,
    parse_shift_seq,
    vn_shift_prefix,
    vn_today_str,
)


def run(runner: TestRunner, ctx: TestContext) -> None:
    group = "Close Shift & Handover"
    state: Dict[str, Any] = {}

    def tc_057() -> None:
        cur = get_current_shift(ctx, "admin")
        if cur.get("active_shift") is not None:
            raise SkipTest("Server external đang có ca mở; bỏ qua test chốt ca rỗng.")
        cashier_tok = ctx.ensure_demo_tokens()["cashier"]
        r = ctx.client.request(
            "POST",
            "/api/shifts/current/close",
            token=cashier_tok,
            json_body={"actual_cash": 0, "cash_dropped_to_safe": 0, "next_shift_float": 0},
        )
        assert_status(r, 400, "Chốt ca khi không có ca mở phải trả 400")
        assert_error_json(r, "close without active shift")

    def _open_shift_for_close() -> Dict[str, Any]:
        if "shift_a" in state:
            return state["shift_a"]
        cur = get_current_shift(ctx, "admin")
        if cur.get("active_shift") is not None:
            raise SkipTest("Server external đang có ca mở sẵn.")
        cashier_tok = ctx.ensure_demo_tokens()["cashier"]
        r = ctx.client.request(
            "POST",
            "/api/shifts/open",
            token=cashier_tok,
            json_body={"opening_float": 888_000, "opening_note": alloc_name(ctx, "CLOSE-A")},
        )
        assert_status(r, 201, "open shift A for close tests")
        state["shift_a"] = r.json_body
        return state["shift_a"]

    def tc_058() -> None:
        # 500k*1 + 200k*1 + 100k*1 + 50k*1 + 20k*1 + 10k*1 + 5k*1 + 2k*1 + 1k*1 = 888,000 VNĐ!
        denoms, total = make_denominations(
            {
                500_000: 1,
                200_000: 1,
                100_000: 1,
                50_000: 1,
                20_000: 1,
                10_000: 1,
                5_000: 1,
                2_000: 1,
                1_000: 1,
            }
        )
        assert_eq(total, 888_000, "Tổng 9 mệnh giá VNĐ từ 500k->1k")
        state["denoms_9"] = denoms
        state["denoms_9_total"] = total

    def tc_059() -> None:
        _open_shift_for_close()
        cashier_tok = ctx.ensure_demo_tokens()["cashier"]
        for bad_key in ("30000", "abc", "0"):
            r = ctx.client.request(
                "POST",
                "/api/shifts/current/close",
                token=cashier_tok,
                json_body={
                    "denominations": {bad_key: 1},
                    "variance_reason": "Test",
                    "cash_dropped_to_safe": 0,
                    "next_shift_float": 0,
                },
            )
            assert_status(r, 400, f"Mệnh giá {bad_key!r} phải trả 400")
            assert_error_json(r, f"bad denom {bad_key}")

    def tc_060() -> None:
        _open_shift_for_close()
        cashier_tok = ctx.ensure_demo_tokens()["cashier"]
        r = ctx.client.request(
            "POST",
            "/api/shifts/current/close",
            token=cashier_tok,
            json_body={
                "denominations": {"500000": -1, "100000": 1},
                "variance_reason": "Test",
                "cash_dropped_to_safe": 0,
                "next_shift_float": 0,
            },
        )
        assert_status(r, 400, "Số lượng tờ tiền âm phải trả 400")
        assert_error_json(r, "negative denom count")

    def tc_061() -> None:
        _open_shift_for_close()
        cashier_tok = ctx.ensure_demo_tokens()["cashier"]
        r = ctx.client.request(
            "POST",
            "/api/shifts/current/close",
            token=cashier_tok,
            json_body={
                "denominations": state["denoms_9"],  # 888,000
                "actual_cash": 880_000,
                "variance_reason": "Lệch mệnh giá",
                "cash_dropped_to_safe": 80_000,
                "next_shift_float": 800_000,
            },
        )
        assert_status(r, 400, "actual_cash lệch tổng denominations phải trả 400")
        assert_error_json(r, "actual mismatch denom sum")

    def tc_062() -> None:
        _open_shift_for_close()
        cashier_tok = ctx.ensure_demo_tokens()["cashier"]
        r_missing = ctx.client.request(
            "POST",
            "/api/shifts/current/close",
            token=cashier_tok,
            json_body={
                "cash_dropped_to_safe": 0,
                "next_shift_float": 0,
            },
        )
        assert_status(r_missing, 400, "Thiếu cả denominations lẫn actual_cash phải trả 400")

        r_neg = ctx.client.request(
            "POST",
            "/api/shifts/current/close",
            token=cashier_tok,
            json_body={
                "actual_cash": -1_000,
                "cash_dropped_to_safe": 0,
                "next_shift_float": -1_000,
            },
        )
        assert_status(r_neg, 400, "actual_cash < 0 phải trả 400")

    def tc_063() -> None:
        _open_shift_for_close()
        cashier_tok = ctx.ensure_demo_tokens()["cashier"]
        # expected_cash = 888,000; submit 890,000 (+2,000) without reason
        denoms, _t = make_denominations({500_000: 1, 200_000: 1, 100_000: 1, 50_000: 1, 20_000: 2})
        r = ctx.client.request(
            "POST",
            "/api/shifts/current/close",
            token=cashier_tok,
            json_body={
                "denominations": denoms,
                "variance_reason": "   ",
                "cash_dropped_to_safe": 90_000,
                "next_shift_float": 800_000,
            },
        )
        assert_status(r, 400, "cash_variance != 0 thiếu variance_reason phải trả 400")
        assert_error_json(r, "missing variance_reason")

    def tc_064() -> None:
        _open_shift_for_close()
        cashier_tok = ctx.ensure_demo_tokens()["cashier"]
        r1 = ctx.client.request(
            "POST",
            "/api/shifts/current/close",
            token=cashier_tok,
            json_body={
                "denominations": state["denoms_9"],
                "cash_dropped_to_safe": -10_000,
                "next_shift_float": 898_000,
            },
        )
        assert_status(r1, 400, "cash_dropped_to_safe < 0 phải trả 400")

        r2 = ctx.client.request(
            "POST",
            "/api/shifts/current/close",
            token=cashier_tok,
            json_body={
                "denominations": state["denoms_9"],
                "cash_dropped_to_safe": 898_000,
                "next_shift_float": -10_000,
            },
        )
        assert_status(r2, 400, "next_shift_float < 0 phải trả 400")

    def tc_065() -> None:
        _open_shift_for_close()
        cashier_tok = ctx.ensure_demo_tokens()["cashier"]
        r = ctx.client.request(
            "POST",
            "/api/shifts/current/close",
            token=cashier_tok,
            json_body={
                "denominations": state["denoms_9"],  # 888,000
                "cash_dropped_to_safe": 100_000,
                "next_shift_float": 700_000,  # sum 800,000 != 888,000
            },
        )
        assert_status(r, 400, "dropped + next_float != actual_cash phải trả 400")
        assert_error_json(r, "split mismatch")

    def tc_066() -> None:
        _open_shift_for_close()
        cashier_tok = ctx.ensure_demo_tokens()["cashier"]
        for bad_pin in ("987654", "12xy"):
            r = ctx.client.request(
                "POST",
                "/api/shifts/current/close",
                token=cashier_tok,
                json_body={
                    "denominations": state["denoms_9"],
                    "cash_dropped_to_safe": 88_000,
                    "next_shift_float": 800_000,
                    "handover_to_pin": bad_pin,
                },
            )
            assert_status(r, 400, f"handover_to_pin={bad_pin!r} phải trả 400 (KHÔNG 401)")
            assert_error_json(r, f"bad handover pin {bad_pin}")

    def tc_067() -> None:
        _open_shift_for_close()
        cashier_tok = ctx.ensure_demo_tokens()["cashier"]
        admin_tok = ctx.ensure_demo_tokens()["admin"]
        # Barista PIN -> 403 (NOT 401)
        r_bar = ctx.client.request(
            "POST",
            "/api/shifts/current/close",
            token=cashier_tok,
            json_body={
                "denominations": state["denoms_9"],
                "cash_dropped_to_safe": 88_000,
                "next_shift_float": 800_000,
                "handover_to_pin": "4444",
            },
        )
        assert_status(r_bar, 403, "handover_to_pin của barista phải trả 403 (KHÔNG 401)")

        # Locked cashier PIN -> 400 (NOT 401)
        locked_cashier = ensure_qa_user(
            ctx,
            "hdvlock",
            role="cashier",
            pin="618304",
            full_name="Thu ngân QA Khóa",
        )
        r_lock = ctx.client.request(
            "PATCH",
            f"/api/users/{locked_cashier['id']}/status",
            token=admin_tok,
            json_body={"is_active": False},
        )
        assert_status(r_lock, 200, "lock QA cashier")
        r_lpin = ctx.client.request(
            "POST",
            "/api/shifts/current/close",
            token=cashier_tok,
            json_body={
                "denominations": state["denoms_9"],
                "cash_dropped_to_safe": 88_000,
                "next_shift_float": 800_000,
                "handover_to_pin": locked_cashier["pin"],
            },
        )
        assert_status(r_lpin, 400, "handover_to_pin user khóa phải trả 400 (KHÔNG 401)")

    def tc_068() -> None:
        _open_shift_for_close()
        cashier_tok = ctx.ensure_demo_tokens()["cashier"]
        qa_cashier = ensure_qa_user(
            ctx,
            "hdvcash",
            role="cashier",
            pin="592741",
            full_name="Thu ngân Nhận Ca QA",
        )
        state["qa_cashier"] = qa_cashier

        r_close = ctx.client.request(
            "POST",
            "/api/shifts/current/close",
            token=cashier_tok,
            json_body={
                "denominations": state["denoms_9"],  # 888,000 exact match!
                "actual_cash": 888_000,
                "cash_dropped_to_safe": 288_000,
                "next_shift_float": 600_000,
                "handover_to_pin": qa_cashier["pin"],
                "closing_note": "Chốt ca khớp 100% đủ 9 mệnh giá",
            },
        )
        assert_status(r_close, 200, "close shift A exact match with 9 denoms & cashier PIN")
        closed_a = r_close.json_body
        state["closed_a"] = closed_a
        assert_eq(closed_a["status"], "closed", "status=closed")
        assert_eq(closed_a["expected_cash"], 888_000, "expected_cash=888k")
        assert_eq(closed_a["actual_cash"], 888_000, "actual_cash=888k")
        assert_eq(closed_a["cash_variance"], 0, "cash_variance=0")
        assert_eq(closed_a["cash_dropped_to_safe"], 288_000, "cash_dropped_to_safe")
        assert_eq(closed_a["next_shift_float"], 600_000, "next_shift_float")
        assert_eq(closed_a["handover_to_user_id"], qa_cashier["id"], "handover_to_user_id")
        assert_true(bool(closed_a["handover_verified_at"]), "handover_verified_at phải được lưu")
        for k in ("500000", "200000", "100000", "50000", "20000", "10000", "5000", "2000", "1000"):
            assert_eq(closed_a["denominations"].get(k), 1, f"Thiếu mệnh giá {k} trong snapshot")

    def tc_069() -> None:
        if "closed_a" not in state:
            raise SkipTest("Chưa có closed_a.")
        mgr_tok = ctx.ensure_demo_tokens()["manager"]
        qa_mgr = ensure_qa_user(
            ctx,
            "hdvmgr",
            role="manager",
            pin="930417",
            full_name="Quản lý Nhận Ca QA",
        )
        state["qa_mgr"] = qa_mgr

        # Verify suggested_opening_float before opening Shift B
        cur_before = get_current_shift(ctx, "manager")
        assert_true(cur_before["active_shift"] is None, "active_shift phải null sau khi chốt A")
        assert_eq(cur_before["suggested_opening_float"], 600_000, "suggested_opening_float = next_shift_float của A")

        # Open Shift B (re-used by tc_071 check too)
        r_open_b = ctx.client.request(
            "POST",
            "/api/shifts/open",
            token=mgr_tok,
            json_body={"opening_float": 600_000, "opening_note": alloc_name(ctx, "CLOSE-B")},
        )
        assert_status(r_open_b, 201, "open shift B")
        shift_b = r_open_b.json_body
        state["shift_b"] = shift_b

        # Close Shift B with +20,000 variance (620,000) + variance_reason + manager handover PIN
        denoms_b = decompose_vnd(620_000)
        r_close_b = ctx.client.request(
            "POST",
            "/api/shifts/current/close",
            token=mgr_tok,
            json_body={
                "denominations": denoms_b,
                "variance_reason": "Khách gửi thừa tiền lẻ không lấy lại",
                "cash_dropped_to_safe": 120_000,
                "next_shift_float": 500_000,
                "handover_to_pin": qa_mgr["pin"],
                "closing_note": "Chốt ca B có chênh lệch",
            },
        )
        assert_status(r_close_b, 200, "close shift B with variance & manager PIN")
        closed_b = r_close_b.json_body
        state["closed_b"] = closed_b
        assert_eq(closed_b["cash_variance"], 20_000, "cash_variance=+20,000")
        assert_eq(closed_b["handover_to_user_id"], qa_mgr["id"], "handover_to_user_id=qa_mgr")
        assert_true(bool(closed_b["handover_verified_at"]), "handover_verified_at B")

    def tc_070() -> None:
        if "closed_a" not in state or "closed_b" not in state:
            raise SkipTest("Chưa có dữ liệu chốt ca A/B.")
        admin_tok = ctx.ensure_demo_tokens()["admin"]
        forbidden_pins = [state["qa_cashier"]["pin"], state["qa_mgr"]["pin"]]

        # API audit_logs scan
        logs = list(iter_all_audit_logs(ctx.client, admin_tok))
        logs_json = json.dumps(logs, ensure_ascii=False)
        for pin in forbidden_pins:
            assert_true(pin not in logs_json, f"RÒ RỈ PLAINTEXT PIN {pin} trong audit_logs API!")
        assert_true("handover_to_pin" not in logs_json, "Rò rỉ key handover_to_pin trong audit_logs API!")

        # API shift detail scan
        for sid in (state["closed_a"]["id"], state["closed_b"]["id"]):
            r = ctx.client.request("GET", f"/api/shifts/{sid}", token=admin_tok)
            assert_status(r, 200, "GET /api/shifts/{id}")
            shift_json = json.dumps(r.json_body, ensure_ascii=False)
            for pin in forbidden_pins:
                assert_true(pin not in shift_json, f"RÒ RỈ PLAINTEXT PIN {pin} trong API shift {sid}!")

        # Raw SQLite scan in spawned mode
        if ctx.mode == "spawned" and ctx.db_path is not None:
            conn = open_sqlite_readonly(ctx.db_path)
            try:
                for tbl in ("shifts", "cash_movements", "audit_logs", "users"):
                    rows = conn.execute(f"SELECT * FROM {tbl}").fetchall()
                    dump = "\n".join(str(tuple(r)) for r in rows)
                    for pin in forbidden_pins:
                        assert_true(pin not in dump, f"RÒ RỈ PLAINTEXT PIN {pin} trong raw SQLite bảng {tbl}!")
            finally:
                conn.close()

    def tc_071() -> None:
        if "closed_a" not in state or "shift_b" not in state:
            raise SkipTest("Chưa có cặp ca A->B.")
        shift_a = state["closed_a"]
        shift_b = state["shift_b"]
        seq_a = parse_shift_seq(shift_a["shift_code"])
        seq_b = parse_shift_seq(shift_b["shift_code"])
        assert_eq(shift_b["previous_shift_id"], shift_a["id"], "Ca B phải kế thừa previous_shift_id = Ca A")
        if shift_a["shift_code"].startswith(vn_shift_prefix()) and shift_b["shift_code"].startswith(vn_shift_prefix()):
            assert_eq(seq_b, seq_a + 1, "Số thứ tự mã ca B phải = A + 1")

        # Also check current suggested_opening_float after closing B
        cur = get_current_shift(ctx, "cashier")
        assert_eq(cur["suggested_opening_float"], 500_000, "Sau ca B, suggested_opening_float = 500,000")

    def tc_072() -> None:
        admin_tok = ctx.ensure_demo_tokens()["admin"]
        r_all = ctx.client.request("GET", "/api/shifts", token=admin_tok, query={"page": 0, "page_size": 500})
        assert_status(r_all, 200, "GET /api/shifts clamp")
        body = r_all.json_body
        assert_eq(body["page"], 1, "page clamp về 1")
        assert_eq(body["page_size"], 100, "page_size clamp về 100")
        assert_true(body["total"] >= 2, "Phải có ít nhất 2 ca trong lịch sử")

        r_closed = ctx.client.request(
            "GET",
            "/api/shifts",
            token=admin_tok,
            query={"status": "closed", "date": vn_today_str(), "page": 1, "page_size": 1},
        )
        assert_status(r_closed, 200, "GET /api/shifts filter closed/today")
        assert_eq(len(r_closed.json_body["items"]), 1, "page_size=1 trả 1 dòng")
        assert_eq(r_closed.json_body["items"][0]["status"], "closed", "status filter khớp")

        r_range = ctx.client.request(
            "GET",
            "/api/shifts",
            token=admin_tok,
            query={"from_date": vn_today_str(), "to_date": vn_today_str()},
        )
        assert_status(r_range, 200, "GET /api/shifts from/to date")

        if "closed_a" in state:
            r_by = ctx.client.request(
                "GET",
                "/api/shifts",
                token=admin_tok,
                query={"opened_by": state["closed_a"]["opened_by"]},
            )
            assert_status(r_by, 200, "GET /api/shifts filter opened_by")
            assert_true(
                all(s["opened_by"] == state["closed_a"]["opened_by"] for s in r_by.json_body["items"]),
                "Mọi dòng filter opened_by phải khớp",
            )

        r_bad_status = ctx.client.request("GET", "/api/shifts", token=admin_tok, query={"status": "archived"})
        assert_status(r_bad_status, 400, "status filter sai -> 400")
        r_bad_date = ctx.client.request("GET", "/api/shifts", token=admin_tok, query={"date": "27-12-2026"})
        assert_status(r_bad_date, 400, "date filter sai format -> 400")

    def tc_073() -> None:
        if "closed_a" not in state:
            raise SkipTest("Chưa có closed_a.")
        cashier_tok = ctx.ensure_demo_tokens()["cashier"]
        r = ctx.client.request("GET", f"/api/shifts/{state['closed_a']['id']}", token=cashier_tok)
        assert_status(r, 200, "GET /api/shifts/{id} Z-Report")
        detail = r.json_body
        for key in (
            "shift_code",
            "expected_cash",
            "actual_cash",
            "cash_variance",
            "cash_dropped_to_safe",
            "next_shift_float",
            "handover_to_user_id",
            "handover_verified_at",
            "denominations",
            "cash_ledger_entries",
            "cash_movements",
        ):
            assert_true(key in detail, f"Biên bản Z-Report thiếu trường {key!r}")

        r_404 = ctx.client.request(
            "GET",
            "/api/shifts/00000000-0000-0000-0000-000000000000",
            token=cashier_tok,
        )
        assert_status(r_404, 404, "GET shift lạ -> 404")

    def tc_074() -> None:
        admin_tok = ctx.ensure_demo_tokens()["admin"]
        logs = list(iter_all_audit_logs(ctx.client, admin_tok))
        actions = {entry["action"] for entry in logs}
        for required in ("shift.open", "shift.cash_movement", "shift.close"):
            assert_true(required in actions, f"Thiếu audit log action {required!r}")
        close_log = next(e for e in logs if e["action"] == "shift.close")
        details = json.loads(close_log.get("details_json") or "{}")
        for k in ("shift_code", "expected_cash", "actual_cash", "cash_variance", "handover_verified"):
            assert_true(k in details, f"audit shift.close thiếu details_json.{k}")

    runner.run("TC-P2-057", group, "Chặn chốt ca khi không có ca đang mở (400)", tc_057)
    runner.run("TC-P2-058", group, "Tính tổng đủ 9 mệnh giá VNĐ (500k -> 1k)", tc_058)
    runner.run("TC-P2-059", group, "Từ chối mệnh giá VNĐ không hợp lệ (30000, abc, 0)", tc_059)
    runner.run("TC-P2-060", group, "Từ chối số lượng tờ tiền âm (-1)", tc_060)
    runner.run("TC-P2-061", group, "Từ chối actual_cash lệch tổng denominations (400)", tc_061)
    runner.run("TC-P2-062", group, "Từ chối thiếu cả denominations & actual_cash hoặc giá trị âm", tc_062)
    runner.run("TC-P2-063", group, "Chênh lệch variance != 0 thiếu variance_reason -> 400", tc_063)
    runner.run("TC-P2-064", group, "Từ chối cash_dropped_to_safe / next_shift_float âm", tc_064)
    runner.run("TC-P2-065", group, "Từ chối dropped + next_shift_float != actual_cash", tc_065)
    runner.run("TC-P2-066", group, "handover_to_pin sai/format lỗi -> 400 (KHÔNG 401)", tc_066)
    runner.run("TC-P2-067", group, "handover_to_pin barista -> 403, user khóa -> 400 (KHÔNG 401)", tc_067)
    runner.run("TC-P2-068", group, "Chốt ca khớp đủ 9 mệnh giá & PIN cashier active", tc_068)
    runner.run("TC-P2-069", group, "Chốt ca lệch kèm variance_reason & PIN manager", tc_069)
    runner.run("TC-P2-070", group, "Không lưu plaintext PIN trong API, audit_logs & raw SQLite", tc_070)
    runner.run("TC-P2-071", group, "Ca sau kế thừa previous_shift_id, gợi ý float & mã ca kế tiếp", tc_071)
    runner.run("TC-P2-072", group, "GET /api/shifts phân trang, clamp, lọc & chặn tham số sai", tc_072)
    runner.run("TC-P2-073", group, "GET /api/shifts/{id} biên bản Z-Report đủ chi tiết & 404", tc_073)
    runner.run("TC-P2-074", group, "Audit logs đầy đủ shift.open, shift.cash_movement, shift.close", tc_074)
