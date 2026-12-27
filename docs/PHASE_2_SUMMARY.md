# Tài liệu Kỹ thuật & Hướng dẫn Review — Phase 2
# Quầy Pha chế Realtime (Barista KDS via SSE) & Quản lý Ca / Kiểm đếm Mệnh giá VNĐ / Bàn giao Ca 2 bên bằng PIN

> **Dự án:** Hệ thống Quản lý Quán Cà Phê (Cafe Management System)  
> **Commit nền tảng:** `fe39e1a` (`main`, Phase 0 `92/92 PASS`, Phase 1 `95/95 PASS`)  
> **Trạng thái:** Hoàn thành triển khai & kiểm tra kỹ thuật Phase 2 (**chưa commit/push** — chờ Coordinator review & QA độc lập Phase 2)  
> **Tài liệu gốc:** [CAFE_MANAGEMENT_PLAN.md](CAFE_MANAGEMENT_PLAN.md) · [PHASE_0_SUMMARY.md](PHASE_0_SUMMARY.md) · [PHASE_1_SUMMARY.md](PHASE_1_SUMMARY.md)  
> **Ngôn ngữ / Tiền tệ / Múi giờ mặc định:** Tiếng Việt · `VNĐ (₫)` (số nguyên `INTEGER` / `BIGINT`) · `Asia/Ho_Chi_Minh`

---

## 1. Tổng quan Mục tiêu & Phạm vi Phase 2

### Đã triển khai trong Phase 2
- **Database Migration song song SQLite & PostgreSQL (`20261227000003_phase2_kds_shifts.sql`):**
  - Giữ nguyên 100% 3 file migration cũ (`20260101000001_init.sql`, `20261227000001_phase0_foundation.sql`, `20261227000002_phase1_pos_core.sql`).
  - Tạo bảng `shifts` (mã ca tuần tự `CA-YYYYMMDD-01`, tiền đầu két, kế thừa `previous_shift_id`, snapshot Z-Report từng kênh, kiểm đếm mệnh giá `cash_denominations_json`, `cash_dropped_to_safe`, `next_shift_float`, xác nhận bàn giao 2 bên `handover_to_user_id` & `handover_verified_at`) kèm partial unique index `idx_shifts_single_open` bảo đảm tối đa 1 ca đang mở ở tầng DB.
  - Tạo bảng `cash_movements` (lưu riêng phiếu `cash_in`, `cash_out`, `cash_drop` trong ca — tách biệt khỏi bảng `cash_ledger` lưu vết hóa đơn của Phase 1).
  - Bổ sung cột `order_items.kitchen_updated_at` (nullable) và các chỉ mục cho `shifts`, `cash_movements`, `order_items(kitchen_status, kitchen_updated_at)`, `payments(shift_id)`, `cash_ledger(shift_id)`.
- **Backend Realtime Hub & REST APIs (`Axum 0.8` + `tokio::sync::broadcast` + `tokio-stream`):**
  - **Realtime SSE (`backend/src/realtime/mod.rs`):** kênh broadcast gắn trên `AppState`, endpoint `GET /api/kds/stream` (`text/event-stream`, keep-alive ping `15s`, hỗ trợ xác thực qua cả `Authorization: Bearer <token>` và `?token=<jwt>` cho browser `EventSource`), phát sự kiện `connected` ngay khi kết nối.
  - **KDS API (`backend/src/routes/kds.rs` & `backend/src/db/kds.rs`):** `GET /api/kds/queue?status=active|completed`, `PATCH /api/kds/items/{item_id}/status`, `PATCH /api/kds/orders/{order_id}/status` (đủ phân quyền RBAC: `barista`/`manager`/`admin` thao tác đủ 4 trạng thái; `cashier` chỉ đánh dấu `ready → served`).
  - **Shifts & Handover API (`backend/src/routes/shifts.rs` & `backend/src/db/shifts.rs`):** `GET /api/shifts/current`, `POST /api/shifts/open`, `POST /api/shifts/current/movements`, `POST /api/shifts/current/close`, `GET /api/shifts`, `GET /api/shifts/{id}`.
  - **Liên kết tự động `shift_id` trong `backend/src/db/orders.rs`:** Khi có ca đang mở (`status = 'open'`), mọi giao dịch `create_order` (khi có `payments`), `pay_order`, và `refund_order` tự động gắn `shift_id` vào `payments` và `cash_ledger`. Khi chưa có ca mở, backend vẫn cho phép giao dịch với `shift_id = NULL` để tương thích ngược 100% với Phase 1.
  - **Concurrency & Lock Ordering:** Toàn bộ write transaction mới trên SQLite dùng `pool.begin_with("BEGIN IMMEDIATE").await?`; nhánh PostgreSQL dùng `pg_advisory_xact_lock(...)` theo đúng thứ tự tăng dần nghiêm ngặt: **`71001` (orders invoice_number) < `71002` (cash_ledger) < `71003` (shifts) < `orders row FOR UPDATE`**.
  - **Audit Logs bảo mật:** Ghi nhận `shift.open`, `shift.cash_movement`, `shift.close` và tuyệt đối **không** lưu/ghi log plaintext PIN (`handover_to_pin`, `approved_by_pin`).
  - **Integration Tests (`backend/src/tests.rs`):** **12/12 PASS** (9 test Phase 0–1 + 2 test mới: `phase2_kds_queue_status_rbac_and_sse_work` và `phase2_shift_full_lifecycle_denominations_and_pin_handover_work`).
- **Frontend React 19 + TypeScript + Tailwind CSS v4:**
  - Mở khóa 2 route thật trên `AdminLayout.tsx` & `App.tsx` (chỉ giữ `/roadmap/:section` cho Phase 3–5):
    - **`/kds` (`KdsPage.tsx`):** SSE realtime qua hook `useRealtimeEvents.ts` (auto-reconnect exponential backoff + polling fallback), chuông beep Web Audio API (bật/tắt), đồng hồ đếm thời gian chờ đổi màu (`<5p` xanh / `5–10p` vàng / `>10p` đỏ), thao tác đổi trạng thái từng món & cả đơn (tôn trọng RBAC `cashier`), ngăn kéo **Báo hết món nhanh (86 item)** đồng bộ tức thì sang POS.
    - **`/shifts` (`ShiftsPage.tsx`):** Mở ca kế thừa `next_shift_float`, KPI trực quan theo thời gian thực + công thức két hiển thị minh bạch, lập phiếu `cash_in`/`cash_out`/`cash_drop` (có PIN duyệt tùy chọn), **bảng kê 100% hóa đơn tiền mặt trong ca**, modal Đóng ca với **bảng kiểm đếm mệnh giá VNĐ (`500.000₫` → `1.000₫`)**, bắt buộc lý do giải trình khi `cash_variance != 0`, phân bổ `cash_dropped_to_safe + next_shift_float == actual_cash`, xác nhận **bàn giao 2 bên bằng mã PIN**, in **Biên bản Z-Report / X-Report khổ `80mm`/`58mm`** (`ShiftZReportReceipt.tsx`), và tab Lịch sử Ca.
    - **Nâng cấp POS (`/pos` — `PosPage.tsx`):** Banner nhắc mở ca màu vàng (kèm nút mở nhanh `/shifts`) khi chưa có ca mở; thanh trạng thái xanh khi có ca đang mở; lắng nghe SSE `product.status_changed` cập nhật menu tức thì khi Barista báo hết/mở bán lại món, và lắng nghe `shift.*` cập nhật banner ca tức thì.

### Chưa triển khai (Ranh giới sang Phase 3–5)
- **Không** có kho nguyên liệu, công thức BOM, giá vốn WAC thực tế, nhà cung cấp & công nợ → **Phase 3**.
- **Không** có CRM, tích điểm, voucher/Happy Hour → **Phase 4**.
- **Không** có sổ quỹ đa tài khoản, chi phí vận hành, P&L, nhân sự/chấm công → **Phase 5**.

---

## 2. Kiến trúc Realtime SSE & Vòng đời Ca làm việc

```mermaid
sequenceDiagram
    actor Cashier as Thu ngân (POS / Shifts)
    actor Barista as Pha chế (KDS)
    participant API as Axum API + RealtimeHub
    participant DB as Atomic TX (SQLite / PG)

    Cashier->>API: POST /api/shifts/open (opening_float)
    API->>DB: BEGIN -> khóa 71003 -> tạo CA-YYYYMMDD-01
    API-->>Barista: SSE shift.opened

    Cashier->>API: POST /api/orders (cash / split / bank_transfer)
    API->>DB: BEGIN -> 71001 -> 71002 -> 71003 -> gắn shift_id vào payments & cash_ledger
    API-->>Barista: SSE order.created (âm báo beep + hiện thẻ FIFO)

    Barista->>API: PATCH /api/kds/items/{id}/status (preparing -> ready)
    API->>DB: Cập nhật kitchen_status & kitchen_updated_at
    API-->>Cashier: SSE kds.item_status_changed

    Cashier->>API: PATCH /api/kds/items/{id}/status (served)
    Barista->>API: PATCH /api/products/{id}/status (out_of_stock - 86 item)
    API-->>Cashier: SSE product.status_changed (cập nhật POS tức thì)

    Cashier->>API: POST /api/shifts/current/movements (cash_in/out/drop)
    API->>DB: BEGIN -> 71003 -> INSERT cash_movements
    API-->>Cashier: SSE shift.movement_created

    Cashier->>API: POST /api/shifts/current/close (denominations + split + handover_to_pin)
    API->>DB: BEGIN -> 71002 -> 71003 -> snapshot Z-Report & xác thực PIN Argon2 -> status='closed'
    API-->>Cashier: 200 ShiftDetail -> Mở modal in Z-Report 80mm/58mm
```

### Danh sách Sự kiện SSE (`GET /api/kds/stream`)
- `connected` (gửi ngay khi kết nối SSE thành công)
- `order.created` · `order.items_updated` · `order.paid` · `order.cancelled` · `order.refunded`
- `kds.item_status_changed` · `kds.order_status_changed`
- `product.status_changed`
- `shift.opened` · `shift.closed` · `shift.movement_created`

### Cấu trúc File Mới / Cập nhật ở Phase 2

```text
dashboard/
├── backend/
│   ├── Cargo.toml               # Thêm tokio-stream = { version = "0.1", features = ["sync"] }
│   ├── migrations/
│   │   ├── sqlite/20261227000003_phase2_kds_shifts.sql
│   │   └── postgres/20261227000003_phase2_kds_shifts.sql
│   └── src/
│       ├── main.rs              # Khai báo mod realtime
│       ├── auth/extractor.rs    # Tách helper authenticate_token dùng chung cho JWT & SSE
│       ├── realtime/mod.rs      # RealtimeHub (tokio::sync::broadcast::Sender<RealtimeEvent>)
│       ├── models/
│       │   ├── kds.rs           # KdsOrderCard, KdsOrderItem, DTOs & validators
│       │   ├── shift.rs         # ShiftRow, CashMovementEntry, CloseShiftRequest, mệnh giá VNĐ
│       │   └── mod.rs
│       ├── db/
│       │   ├── time.rs          # format_shift_date_prefix (CA-YYYYMMDD-)
│       │   ├── kds.rs           # Queue FIFO active/completed, item/order status + RBAC tx
│       │   ├── shifts.rs        # open/movement/close/get/list shifts + live formula
│       │   ├── orders.rs        # Tự động gắn shift_id khi có ca mở + lock order 71001<71002<71003
│       │   └── mod.rs
│       ├── routes/
│       │   ├── kds.rs           # SSE stream + KDS REST endpoints
│       │   ├── shifts.rs        # Shifts REST endpoints + audit logs (không log plaintext PIN)
│       │   ├── orders.rs        # Phát SSE sau khi commit
│       │   ├── menu.rs          # Phát SSE product.status_changed
│       │   ├── tables.rs        # Phát SSE khi transfer/merge bàn
│       │   └── mod.rs           # Gắn RealtimeHub vào AppState & mount routes
│       └── tests.rs             # +2 integration tests Phase 2 (tổng 12/12 PASS)
├── frontend/
│   └── src/
│       ├── types/index.ts       # KDS, Shift, CashMovement, RealtimeEventPayload
│       ├── utils/format.ts      # VND_DENOMINATIONS, KITCHEN_STATUS_META, MOVEMENT_TYPE_META, clock
│       ├── api/client.ts        # kdsStreamUrl, KDS & Shifts API methods
│       ├── hooks/
│       │   └── useRealtimeEvents.ts
│       ├── components/
│       │   └── ShiftZReportReceipt.tsx
│       ├── pages/
│       │   ├── KdsPage.tsx
│       │   ├── ShiftsPage.tsx
│       │   └── PosPage.tsx      # Banner ca + lắng nghe SSE product.status_changed & shift.*
│       ├── layouts/AdminLayout.tsx
│       └── App.tsx
└── docs/
    └── PHASE_2_SUMMARY.md
```

---

## 3. Database Schema (Migration `20261227000003_phase2_kds_shifts.sql`)

Viết song song cho **SQLite** (`INTEGER`, `TEXT`) và **PostgreSQL** (`BIGINT`, `TIMESTAMPTZ`):

| Bảng / Thay đổi | Cột & Ràng buộc chính |
| --- | --- |
| `shifts` | `id PK`, `shift_code UNIQUE`, `status IN ('open','closed')`, `opened_by FK RESTRICT`, `opened_at`, `opening_float >= 0`, `previous_shift_id FK SET NULL`, `closed_by`, `closed_at`, `expected_cash`, `actual_cash`, `cash_variance`, `variance_reason`, `cash_denominations_json`, `cash_dropped_to_safe >= 0`, `next_shift_float >= 0`, `handover_to_user_id FK SET NULL`, `handover_verified_at`, snapshot các kênh `total_orders_count`, `total_cash_sales`, `total_cash_refunds`, `total_bank_transfer`, `total_card_sales`, `total_ewallet_sales`, `total_cash_in`, `total_cash_out`, `total_cash_drop`, `closing_note` + unique partial index `idx_shifts_single_open` |
| `cash_movements` | `id PK`, `shift_id FK RESTRICT`, `movement_type IN ('cash_in','cash_out','cash_drop')`, `amount > 0`, `reason`, `created_by FK RESTRICT`, `approved_by FK SET NULL`, `created_at` |
| `order_items` | `ALTER TABLE order_items ADD COLUMN kitchen_updated_at TEXT / TIMESTAMPTZ` (nullable) |
| Indexes | `idx_shifts_status`, `idx_shifts_opened_at`, `idx_shifts_opened_by`, `idx_shifts_single_open`, `idx_cash_movements_shift_id`, `idx_cash_movements_type`, `idx_cash_movements_created_at`, `idx_order_items_kitchen_status`, `idx_order_items_kitchen_updated_at`, `idx_payments_shift_id`, `idx_cash_ledger_shift_id` |

**Công thức tiền mặt lý thuyết trong ca:**
$$\text{expected\_cash} = \text{opening\_float} + \sum \text{sale\_cash} - \sum \text{refund\_cash} + \sum \text{cash\_in} - \sum \text{cash\_out} - \sum \text{cash\_drop}$$

---

## 4. Danh sách API Endpoints Phase 2

### 4.1. Quầy Pha chế Realtime (KDS)
| HTTP | Endpoint | Role | Mô tả |
| --- | --- | --- | --- |
| `GET` | `/api/kds/stream` | Mọi user (Header `Bearer` hoặc `?token=`) | SSE `text/event-stream`, keep-alive ping 15s, phát tức thời `connected` & các sự kiện domain |
| `GET` | `/api/kds/queue` | Mọi user | Hàng đợi `?status=active` (FIFO `created_at ASC`) hoặc `?status=completed` (mới nhất trước) |
| `PATCH` | `/api/kds/items/{item_id}/status` | `barista`/`manager`/`admin` (đủ 4 trạng thái); `cashier` (`ready → served`) | Đổi trạng thái 1 món, cập nhật `kitchen_updated_at`, phát `kds.item_status_changed` |
| `PATCH` | `/api/kds/orders/{order_id}/status` | `barista`/`manager`/`admin`; `cashier` (khi tất cả món đã `ready`) | Đổi nhanh trạng thái toàn bộ món trong đơn, phát `kds.order_status_changed` |

### 4.2. Quản lý Ca & Bàn giao Ca 2 bên bằng PIN
| HTTP | Endpoint | Role | Mô tả |
| --- | --- | --- | --- |
| `GET` | `/api/shifts/current` | `admin`/`manager`/`cashier` | Trả `active_shift` (live summary + 100% `cash_ledger_entries` + `cash_movements`), `last_closed_shift`, `suggested_opening_float` |
| `POST` | `/api/shifts/open` | `admin`/`manager`/`cashier` | Mở ca mới (chặn `409 Conflict` nếu đang có ca mở), sinh `CA-YYYYMMDD-xx`, liên kết `previous_shift_id`, ghi audit `shift.open` |
| `POST` | `/api/shifts/current/movements` | `admin`/`manager`/`cashier` | Lập phiếu `cash_in`/`cash_out`/`cash_drop` (`amount > 0`, `reason` bắt buộc, `approved_by_pin` tùy chọn chỉ cho `admin`/`manager`) |
| `POST` | `/api/shifts/current/close` | `admin`/`manager`/`cashier` | Kiểm đếm mệnh giá VNĐ (`500k`→`1k`), bắt buộc `variance_reason` nếu lệch ≠ 0, kiểm `cash_dropped_to_safe + next_shift_float == actual_cash`, xác thực `handover_to_pin` Argon2 (`admin`/`manager`/`cashier`), lưu snapshot Z-Report & audit `shift.close` |
| `GET` | `/api/shifts` | `admin`/`manager`/`cashier` | Lịch sử ca phân trang (`?date=&from_date=&to_date=&opened_by=&status=&page=&page_size=`) |
| `GET` | `/api/shifts/{id}` | `admin`/`manager`/`cashier` | Chi tiết biên bản Z-Report của 1 ca (kèm 100% `cash_ledger_entries`, `cash_movements`, `denominations`) |

---

## 5. Quyết định Kỹ thuật Quan trọng & Trade-offs

| Quyết định | Lý do | Lưu ý cho QA / Phase sau |
| --- | --- | --- |
| **1. Thứ tự khóa PostgreSQL `71001 < 71002 < 71003 < orders row`** | Ngăn chặn tuyệt đối deadlock khi đồng thời tạo đơn (`71001`), ghi sổ cái tiền mặt (`71002`), gắn `shift_id` / đóng ca (`71003`) | `close_shift` khóa `71002 → 71003` nên snapshot `expected_cash` luôn nhất quán 100% với giao dịch `pay`/`refund` |
| **2. Lỗi PIN bàn giao / duyệt phiếu trả `400`/`403` thay vì `401`** | Interceptor frontend (`api/client.ts`) tự đăng xuất khi gặp `401`; dùng `400` (sai PIN) và `403` (PIN của `barista`) giúp không đánh văng phiên thu ngân đang chốt ca | An toàn UX tại quầy đông khách |
| **3. Hoàn tiền (`refund`) gắn `shift_id` của ca đang mở hiện tại** | Phản ánh đúng dòng tiền mặt vật lý rời khỏi két nào (VD hóa đơn bán ca sáng nhưng hoàn tiền mặt ở ca chiều → trừ vào `expected_cash` ca chiều) | Nếu chưa có ca mở, `shift_id = NULL` |
| **4. Giữ `shift_id = NULL` khi chưa mở ca** | Đảm bảo tương thích ngược 100% với Phase 1 (`95/95 PASS`) và không chặn đột ngột nếu quán quên bấm mở ca | Giao diện POS hiện banner vàng nổi bật nhắc mở ca |
| **5. `tokio-stream` `features = ["sync"]`** | Tái sử dụng `BroadcastStream` chuẩn của Tokio ecosystem để stream SSE; cần tải thêm 1 crate phụ trợ `tokio-util` (đã lock trong `Cargo.lock`) | Không cần thêm dependency Redis/WebSocket nặng |
| **6. In Z-Report tái dùng `@media print` `#thermal-receipt-print`** | Hỗ trợ chuyển khổ `80mm`/`58mm` và in trực tiếp không bị popup blocker | Cần lưu ý chỉ mở 1 modal in cùng lúc |
| **7. Partial unique index `idx_shifts_single_open`** | Bảo vệ kép ở tầng DB (cả SQLite & PostgreSQL) đảm bảo không thể có 2 ca `open` song song | Phối hợp với check `409 Conflict` trong transaction |

---

## 6. Kết quả Kiểm tra Đã Chạy Thực Tế

1. **`cd backend && cargo build && cargo test`:**
   - Biên dịch: **0 warnings**, 0 errors.
   - Kết quả: **12 passed; 0 failed** (gồm 6 test Phase 0 + 4 test Phase 1 + 2 test Phase 2 mới).
2. **`python3 tests/phase0/run_all.py` (Hồi quy Phase 0):**
   - Kết quả: **`TOTAL=92 | PASS=92 | FAIL=0 | SKIP=0`**.
3. **`python3 tests/phase1/run_all.py` (Hồi quy Phase 1):**
   - Kết quả: **`TOTAL=95 | PASS=95 | FAIL=0 | SKIP=0`**.
4. **`cd frontend && npm run build`:**
   - `tsc -b`: **0 errors**.
   - `vite build`: thành công (`dist/index.html` 0.78 kB, `dist/assets/index-CDBlzyOQ.css` 61.27 kB, `dist/assets/index-C7wC7rPW.js` 1,064.15 kB; giữ warning chunk > 500 kB do Recharts chung bundle).

---

## 7. Checklist Gợi ý cho QA Độc lập Phase 2
- [ ] Parity static & runtime trên **PostgreSQL thật** cho `20261227000003_phase2_kds_shifts.sql` (đặc biệt `idx_shifts_single_open`, `ALTER TABLE ... ADD COLUMN IF NOT EXISTS kitchen_updated_at TIMESTAMPTZ`, và advisory lock order `71001 < 71002 < 71003` dưới tải đồng thời).
- [ ] Kiểm thử SSE end-to-end: xác thực qua header `Bearer` & `?token=`, từ chối token hết hạn/user bị khóa (`401`), nhận keep-alive ping 15s, tự kết nối lại khi backend restart và polling fallback hoạt động trên `/kds`.
- [ ] Kiểm thử RBAC đầy đủ: `barista` bị chặn `403` trên `/api/shifts*`; `cashier` bị chặn `403` khi cố đổi món sang `preparing`/`ready` và `400` khi đánh dấu `served` cho món chưa `ready`; `barista` PIN bị chặn `403` làm `handover_to_pin`.
- [ ] Kiểm thử biên ca làm việc: `opening_float < 0`, mở 2 ca song song (`409`), thu/chi lẻ `amount <= 0` hoặc thiếu `reason`, mệnh giá lạ/số tờ âm, `actual_cash` lệch tổng mệnh giá, `cash_variance != 0` thiếu `variance_reason`, `cash_dropped_to_safe + next_shift_float != actual_cash`, xác nhận plaintext PIN không xuất hiện trong DB/audit logs.
- [ ] Kiểm thử UX trực quan trên trình duyệt: mở POS (thấy banner nhắc mở ca) → mở ca → bán đơn tiền mặt/VietQR/Split → xem đơn nhảy realtime trên `/kds` kèm chuông báo & đồng hồ đổi màu → báo hết món 86 trên KDS thấy POS khóa món tức thì → lập phiếu thu/chi lẻ → hoàn tiền mặt → đóng ca kiểm đếm mệnh giá & nhập PIN người nhận → in thử Z-Report `80mm`/`58mm` (`Cmd+P`) → mở ca kế tiếp thấy gợi ý kế thừa `next_shift_float`.
