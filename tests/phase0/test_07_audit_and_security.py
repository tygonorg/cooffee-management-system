"""TC-P0-081..087: Audit logs integrity, filtering, pagination, FK & secret scan."""

from __future__ import annotations

import contextlib
import json
import math
import sqlite3
from typing import Any, List, Set

from common import (
    SkipTest,
    TestContext,
    TestRunner,
    assert_eq,
    assert_status,
    assert_true,
    iter_all_audit_logs,
)


EXPECTED_ACTIONS = {
    "auth.login",
    "auth.pin_login",
    "user.create",
    "user.update",
    "user.status",
    "user.password",
    "user.pin",
    "settings.update",
}


def _scan_details_for_secrets(details_json: str, secrets: Set[str], context: str) -> None:
    for marker in ("password_hash", "pin_hash", "$argon2"):
        assert_true(marker not in details_json, f"[{context}] phát hiện '{marker}' trong details_json")

    try:
        parsed = json.loads(details_json)
    except json.JSONDecodeError:
        parsed = details_json

    password_secrets = {s for s in secrets if not s.isdigit() and len(s) >= 6}
    pin_secrets = {s for s in secrets if s.isdigit() and 4 <= len(s) <= 6}

    def walk(node: Any, key_name: str = "") -> None:
        if isinstance(node, dict):
            for k, v in node.items():
                assert_true(
                    k not in ("password", "pin", "password_hash", "pin_hash"),
                    f"[{context}] không được lưu key nhạy cảm '{k}' trong details_json",
                )
                walk(v, str(k))
        elif isinstance(node, list):
            for item in node:
                walk(item, key_name)
        elif isinstance(node, str):
            for pw in password_secrets:
                assert_true(pw not in node, f"[{context}] phát hiện plaintext password trong details_json[{key_name}]")
            assert_true(node.strip() not in pin_secrets, f"[{context}] phát hiện plaintext PIN trong details_json[{key_name}]")
        elif isinstance(node, int) and not isinstance(node, bool):
            assert_true(str(node) not in pin_secrets, f"[{context}] phát hiện plaintext numeric PIN trong details_json[{key_name}]")

    walk(parsed)


def run(runner: TestRunner, ctx: TestContext) -> None:
    group = "Audit & Security"

    def tc_081() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        seen_actions = {entry["action"] for entry in iter_all_audit_logs(ctx.client, tok)}
        missing = sorted(EXPECTED_ACTIONS - seen_actions)
        assert_true(not missing, f"Thiếu các action bắt buộc trong audit_logs: {missing}")

    def tc_082() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        count = 0
        for entry in iter_all_audit_logs(ctx.client, tok):
            count += 1
            _scan_details_for_secrets(
                entry.get("details_json", "{}"),
                ctx.known_secrets,
                f"API audit id={entry.get('id')} action={entry.get('action')}",
            )
        assert_true(count >= 1, "Cần ít nhất 1 bản ghi audit_logs để quét")

    def tc_083() -> None:
        if ctx.mode != "spawned" or ctx.db_path is None or not ctx.db_path.exists():
            raise SkipTest("Chỉ chạy ở chế độ Spawned (cần truy cập file SQLite tạm)")
        with contextlib.closing(sqlite3.connect(str(ctx.db_path))) as conn:
            rows = conn.execute("SELECT id, action, details_json FROM audit_logs").fetchall()
        assert_true(len(rows) >= 1, "Bảng audit_logs trống")
        for row_id, action, details_json in rows:
            _scan_details_for_secrets(
                details_json or "{}",
                ctx.known_secrets,
                f"SQLite audit id={row_id} action={action}",
            )

    def tc_084() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        admin_id = ctx.demo_users["admin"]["id"]

        by_action = ctx.client.request(
            "GET", "/api/audit-logs", token=tok, query={"action": "settings.update", "page_size": 50}
        )
        assert_status(by_action, 200, "filter action=settings.update")
        assert_true(by_action.json_body["total"] >= 1, "Cần ít nhất 1 log settings.update")
        assert_true(
            all(x["action"] == "settings.update" for x in by_action.json_body["items"]),
            "Mọi item phải có action=settings.update",
        )

        by_entity = ctx.client.request(
            "GET", "/api/audit-logs", token=tok, query={"entity_type": "user", "page_size": 50}
        )
        assert_status(by_entity, 200, "filter entity_type=user")
        assert_true(by_entity.json_body["total"] >= 1, "Cần ít nhất 1 log entity_type=user")
        assert_true(
            all(x["entity_type"] == "user" for x in by_entity.json_body["items"]),
            "Mọi item phải có entity_type=user",
        )

        by_user = ctx.client.request(
            "GET", "/api/audit-logs", token=tok, query={"user_id": admin_id, "page_size": 50}
        )
        assert_status(by_user, 200, "filter user_id=admin")
        assert_true(by_user.json_body["total"] >= 1, "Cần ít nhất 1 log do admin thực hiện")
        assert_true(
            all(x["user_id"] == admin_id for x in by_user.json_body["items"]),
            "Mọi item phải thuộc về admin_id",
        )

        by_search = ctx.client.request(
            "GET", "/api/audit-logs", token=tok, query={"search": "SETTINGS.UPDATE", "page_size": 50}
        )
        assert_status(by_search, 200, "filter search case-insensitive")
        assert_true(by_search.json_body["total"] >= 1, "search 'SETTINGS.UPDATE' phải có kết quả")

    def tc_085() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        p1 = ctx.client.request("GET", "/api/audit-logs", token=tok, query={"page": 1, "page_size": 2})
        p2 = ctx.client.request("GET", "/api/audit-logs", token=tok, query={"page": 2, "page_size": 2})
        assert_status(p1, 200, "page 1")
        assert_status(p2, 200, "page 2")
        b1, b2 = p1.json_body, p2.json_body
        assert_true(b1["total"] >= 3, "Cần ≥ 3 log để test phân trang")
        assert_eq(b1["page"], 1, "p1.page")
        assert_eq(b2["page"], 2, "p2.page")
        assert_eq(b1["total_pages"], math.ceil(b1["total"] / 2), "total_pages formula")
        ids1 = {x["id"] for x in b1["items"]}
        ids2 = {x["id"] for x in b2["items"]}
        assert_true(ids1.isdisjoint(ids2), "Trang 1 và trang 2 không được trùng bản ghi")

        timestamps: List[str] = [x["created_at"] for x in b1["items"] + b2["items"]]
        assert_eq(timestamps, sorted(timestamps, reverse=True), "Thứ tự created_at phải giảm dần")

    def tc_086() -> None:
        tok = ctx.ensure_demo_tokens()["admin"]
        clamped = ctx.client.request("GET", "/api/audit-logs", token=tok, query={"page": 0, "page_size": 500})
        assert_status(clamped, 200, "clamp page & page_size")
        assert_eq(clamped.json_body["page"], 1, "page=0 clamp về 1")
        assert_eq(clamped.json_body["page_size"], 100, "page_size=500 clamp về 100")

        beyond = ctx.client.request("GET", "/api/audit-logs", token=tok, query={"page": 9999, "page_size": 20})
        assert_status(beyond, 200, "page beyond total_pages")
        assert_eq(beyond.json_body["items"], [], "Trang vượt giới hạn trả danh sách rỗng")

    def tc_087() -> None:
        if ctx.mode != "spawned" or ctx.db_path is None or not ctx.db_path.exists():
            raise SkipTest("Chỉ chạy ở chế độ Spawned (cần thao tác SQLite tạm)")
        tok = ctx.ensure_demo_tokens()["admin"]
        pw = "FkDeleteTest#123"
        ctx.register_secret(pw)
        created = ctx.client.request(
            "POST",
            "/api/users",
            token=tok,
            json_body={
                "username": ctx.alloc_username("fkdel"),
                "full_name": "Disposable FK User",
                "role": "barista",
                "password": pw,
            },
        )
        assert_status(created, 201, "create disposable user")
        uid = created.json_body["id"]

        # Login as disposable user so audit_logs has at least one row referencing uid
        login_resp = ctx.client.request(
            "POST",
            "/api/auth/login",
            json_body={"username": created.json_body["username"], "password": pw},
        )
        assert_status(login_resp, 200, "disposable user login")

        with contextlib.closing(sqlite3.connect(str(ctx.db_path))) as conn:
            conn.execute("PRAGMA foreign_keys = ON")
            before_ids = [
                r[0]
                for r in conn.execute("SELECT id FROM audit_logs WHERE user_id = ?", (uid,)).fetchall()
            ]
            assert_true(len(before_ids) >= 1, "Cần ít nhất 1 audit log gắn user_id sắp xóa")
            conn.execute("DELETE FROM users WHERE id = ?", (uid,))
            conn.commit()
            for log_id in before_ids:
                row = conn.execute(
                    "SELECT user_id FROM audit_logs WHERE id = ?", (log_id,)
                ).fetchone()
                assert_true(row is not None, f"Audit log {log_id} bị xóa theo user!")
                assert_eq(row[0], None, f"audit_logs.user_id của {log_id} phải chuyển thành NULL")

    runner.run("TC-P0-081", group, "Tự động ghi đủ 8 action chuẩn vào audit_logs", tc_081)
    runner.run("TC-P0-082", group, "Không rò rỉ plaintext password/PIN/hash qua API audit-logs", tc_082)
    runner.run("TC-P0-083", group, "Không rò rỉ secret trực tiếp trong bảng SQLite audit_logs", tc_083)
    runner.run("TC-P0-084", group, "Lọc audit-logs theo action/entity_type/user_id/search", tc_084)
    runner.run("TC-P0-085", group, "Phân trang audit-logs & thứ tự created_at DESC", tc_085)
    runner.run("TC-P0-086", group, "Biên phân trang: clamp page=0->1, page_size=500->100, beyond=[]", tc_086)
    runner.run("TC-P0-087", group, "Toàn vẹn FK ON DELETE SET NULL trên audit_logs.user_id", tc_087)
