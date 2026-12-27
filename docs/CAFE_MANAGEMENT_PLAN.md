# Tài liệu Phân tích Chức năng & Lộ trình Phát triển
# Hệ thống Quản lý Quán Cà Phê (Cafe Management System)

> **Trạng thái:** Đã cập nhật theo yêu cầu & sẵn sàng chốt triển khai (v2)  
> **Nền tảng kỹ thuật:** Rust (`Axum 0.8` + `SQLx 0.8` + `Tokio` — hỗ trợ song song `SQLite` & `PostgreSQL`) + React (`React 19` + `TypeScript` + `Vite 6` + **Tailwind CSS**) + Docker Compose.  
> **Ngôn ngữ & Tiền tệ mặc định:** Tiếng Việt — **VNĐ (`₫`)**.

---

## 1. Các Quyết định Đã Chốt

| Hạng mục | Quyết định đã thống nhất |
| --- | --- |
| **1. Lộ trình triển khai** | Triển khai cuốn chiếu tuần tự **Phase 0 → Phase 1 (MVP)** → kiểm thử xong từng phase mới chuyển sang phase kế tiếp. |
| **2. Mô hình Database** | Giữ kiến trúc dual-driver (`SQLite` gọn nhẹ cho quán local & `PostgreSQL` cho nhiều máy POS / mở rộng). Mọi migration luôn viết song song cho cả 2 driver. |
| **3. Ngôn ngữ & Tiền tệ** | Mặc định **Tiếng Việt** toàn bộ giao diện, định dạng tiền tệ **VNĐ (`₫`)**, múi giờ `Asia/Ho_Chi_Minh`. Toàn bộ số tiền lưu số nguyên (`INTEGER` / `BIGINT`). |
| **4. Thanh toán & In ấn (Phase 1)** | Tích hợp sẵn **mã VietQR động** (chuyển khoản tự điền số tiền + mã HĐ) và **mẫu in hóa đơn nhiệt khổ 80mm / 58mm** ngay ở Phase 1. |
| **5. CSS / UI Framework** | Sử dụng **Tailwind CSS** cho Frontend để xây dựng giao diện POS / KDS / Admin nhanh, đồng bộ và tối ưu màn hình cảm ứng. |
| **6. Trọng tâm nâng cao (Bổ sung)** | **(a)** Phân hệ **Nhà cung cấp & Công nợ NCC** chuyên biệt; **(b)** Tối ưu hóa **Giá vốn (COGS — WAC + Snapshot theo hóa đơn)** và **Quản lý Tài chính chuẩn quản trị (P&L + Sổ quỹ dòng tiền)**; **(c)** **Truy vết tiền mặt chi tiết theo từng hóa đơn** kết hợp kiểm đếm mệnh giá VNĐ & bàn giao ca 2 bên minh bạch. |

---

## 2. Tổng quan Kiến trúc Hệ thống

```mermaid
flowchart LR
    subgraph Frontend["Frontend (React 19 + TypeScript + Vite + Tailwind CSS)"]
        POS["Quầy Thu ngân (POS)"]
        KDS["Màn hình Pha chế (KDS)"]
        Admin["Trang Quản trị, Kho & Tài chính"]
    end

    subgraph Backend["Backend API (Rust + Axum 0.8 + SQLx 0.8)"]
        Auth["Auth & RBAC (JWT / PIN)"]
        CoreAPI["REST API Modules"]
        Realtime["Realtime Stream (SSE)"]
        Repo["DbPool Repository + Atomic Transactions"]
    end

    subgraph Storage["Database (Dual Driver)"]
        SQLite[("SQLite (Local / 1 Quán)")]
        Postgres[("PostgreSQL (Production / Nhiều POS)")]
    end

    POS -->|REST API| Auth
    Admin -->|REST API| Auth
    KDS -->|REST + SSE| Realtime
    POS -->|Gửi đơn / Thanh toán| Realtime
    Auth --> CoreAPI
    CoreAPI --> Repo
    Realtime --> Repo
    Repo --> SQLite
    Repo --> Postgres
```

### Nguyên tắc An toàn Dữ liệu Tài chính
1. **Tiền tệ dạng số nguyên (`INTEGER` / `BIGINT`)**: Lưu trực tiếp theo `VNĐ`, tuyệt đối không dùng `REAL`/`FLOAT` cho tiền để tránh sai số làm tròn.
2. **Transaction nguyên tử (Atomic)**: Thanh toán hóa đơn + ghi sổ cái tiền mặt (Cash Ledger) + cập nhật trạng thái bàn + trừ kho nguyên liệu luôn chạy trong 1 Database Transaction.
3. **Immutable Audit & Cost Snapshot**: Giá bán và **Giá vốn (COGS)** được chụp lại (`snapshot`) trên từng dòng `order_item` tại thời điểm bán để biến động giá nhập sau này không làm lệch báo cáo tài chính quá khứ. Hóa đơn đã thanh toán không bao giờ bị xóa vật lý, chỉ hủy/hoàn có lý do và sinh bút toán đảo.

---

## 3. Danh mục Chức năng Hệ thống (11 Phân hệ)

### 3.1. Xác thực, Phân quyền & Nhật ký Thao tác (Auth, RBAC & Audit)
- **4 Vai trò chuẩn**: `Admin (Chủ quán)`, `Manager (Quản lý ca)`, `Cashier (Thu ngân / Phục vụ)`, `Barista (Pha chế)`.
- **Đăng nhập linh hoạt**: Username + Password (Argon2 + JWT) và **đăng nhập / xác nhận thao tác nhanh bằng mã PIN 4–6 số** (đổi ca, xác nhận bàn giao két, duyệt hủy đơn).
- **Audit Log**: Lưu vết mọi thao tác nhạy cảm (hủy hóa đơn, hoàn tiền mặt, giảm giá tay, sửa tồn kho, chênh lệch két).

### 3.2. Thực đơn, Biến thể & Công thức Định mức (Menu, Modifiers & Recipe/BOM)
- **Danh mục & Món**: Quản lý danh mục, SKU, ảnh món, giá bán, trạng thái (`Đang bán`, `Tạm hết`, `Ngừng bán`).
- **Biến thể & Tùy chọn**: Size (`S/M/L`), Mức đường, Mức đá, Topping cộng thêm giá.
- **Công thức Pha chế (Recipe / BOM)**:
  - Khai báo định lượng nguyên liệu chi tiết theo từng **Món + Size** (kể cả bao bì: ly, nắp, ống hút, túi mang về).
  - Hiển thị tức thời **Giá vốn định mức (COGS)**, **Lợi nhuận gộp (VNĐ)** và **Biên lợi nhuận (%)** ngay trên màn hình cấu hình món (cảnh báo nếu tỷ lệ giá vốn > ngưỡng cài đặt, VD > 35%).

### 3.3. Khu vực & Sơ đồ Bàn (Zones & Tables)
- Quản lý khu vực (`Tầng 1`, `Tầng 2`, `Sân vườn`, `Quầy Bar`) và bàn (`Trống`, `Đang phục vụ`, `Chờ thanh toán`, `Đặt trước`).
- Nghiệp vụ: Chuyển bàn, Ghép bàn, Tách món / Tách hóa đơn.

### 3.4. Bán hàng tại quầy (POS), Hóa đơn & Cơ chế Lưu vết Tiền mặt Chuyên sâu
- **Kênh bán**: Tại quán (`Dine-in`), Mang về (`Take-away`), Giao hàng (`Delivery` — gắn nguồn GrabFood/ShopeeFood + ghi nhận % chiết khấu sàn để tính lợi nhuận thực).
- **Số hóa đơn tuần tự (Sequential Invoice Number)**: Tự sinh mã chuẩn không đứt quãng theo ngày (VD: `HD-20261227-0001`) giúp kiểm toán và đối soát dễ dàng.
- **Thanh toán đa phương thức**:
  - **Tiền mặt (Cash)** — lưu vết tuyệt đối (xem chi tiết bên dưới).
  - **Chuyển khoản ngân hàng (VietQR động)** — tự sinh mã QR chuẩn Napas/VietQR nhúng đúng số tiền và nội dung mã hóa đơn `HD-xxxx`.
  - **Thẻ / Ví điện tử** & **Thanh toán kết hợp (Split Payment)** (VD: khách trả 100.000₫ tiền mặt + 45.000₫ chuyển khoản -> chỉ phần 100.000₫ ghi nhận vào két tiền mặt).
- **In ấn chuẩn khổ 80mm / 58mm**: Phiếu tạm tính, Hóa đơn thanh toán (hiển thị rõ Tiền khách đưa & Tiền thối lại), Phiếu báo pha chế & Tem dán ly.

#### Cơ chế Lưu vết Tiền mặt theo Hóa đơn (Cash Audit Trail)
Mỗi hóa đơn thanh toán (một phần hoặc toàn phần) bằng tiền mặt sẽ tạo đồng thời bản ghi `payments` và bút toán bất biến trong **Sổ cái Tiền mặt Ca (`cash_ledger`)** gắn trực tiếp `invoice_number`, `order_id`, `shift_id`, `cashier_id`:
- `cash_due`: Số tiền mặt phải thu của hóa đơn.
- `cash_received`: Tiền mặt khách thực tế đưa cho thu ngân.
- `change_given`: Tiền mặt thu ngân thối lại cho khách (`cash_received - cash_due`).
- `net_cash_delta`: Biến động ròng thực tế vào két (`+cash_due` khi thu bán hàng; `-refund_amount` khi hoàn tiền mặt gắn `order_id` gốc).
- `running_balance`: Số dư tiền mặt lý thuyết trong két **ngay sau từng hóa đơn**, giúp tra cứu chênh lệch tới từng phút, từng hóa đơn nếu két có sai số.

### 3.5. Màn hình Quầy Pha chế (Barista KDS)
- Cập nhật **Realtime (SSE)** kèm âm thanh thông báo khi POS gửi đơn mới.
- Trạng thái từng món: `Chờ pha` → `Đang pha` → `Sẵn sàng` → `Đã giao khách`; cảnh báo màu khi món chờ lâu.
- Thao tác **Báo hết món nhanh (86 item)** đồng bộ tức thì sang POS.

### 3.6. Quản lý Ca làm việc, Kiểm đếm Mệnh giá & Bàn giao Ca (Shifts & Handover)
Quy trình chốt ca và chuyển ca được thiết kế chuẩn chuỗi F&B để thu ngân bàn giao nhanh, không sai sót:
1. **Mở ca (Open Shift)**:
   - Tự động kế thừa **tiền lẻ đầu két (`opening_float`)** từ biên bản bàn giao của ca trước (nếu có) và yêu cầu thu ngân nhận ca xác nhận khớp số tiền.
2. **Trong ca (In-Shift Cash Tracking)**:
   - Mọi hóa đơn tiền mặt tự động cộng vào `cash_ledger` kèm mã hóa đơn.
   - Mọi **Thu/Chi lẻ trong ca** (`cash_in` / `cash_out`: mua đá viên, mua sữa tươi gấp, trả tiền ship, hoặc **Nộp tiền giữa ca / Cash Drop** cho quản lý khi két quá đầy) đều phải lập phiếu có lý do & người duyệt.
3. **Đóng ca & Bàn giao ca (Close & Handover — Z-Report)**:
   - **Bảng kê đối soát chi tiết theo từng hóa đơn tiền mặt**: Hiển thị toàn bộ danh sách hóa đơn tiền mặt trong ca (`Mã HĐ | Giờ | Tổng HĐ | Khách đưa | Tiền thối | Thực vào két | Thu ngân`) + danh sách phiếu thu/chi lẻ.
   - **Công thức két tự động**:
     $$\text{Tiền mặt lý thuyết trong két} = \text{Tiền đầu ca} + \sum \text{Thu tiền mặt theo HĐ} - \sum \text{Hoàn tiền mặt theo HĐ} + \sum \text{Thu lẻ} - \sum \text{Chi lẻ / Nộp chủ}$$
   - **Kiểm đếm theo mệnh giá tờ tiền VNĐ**: Form nhập nhanh số lượng từng tờ (`500.000₫`, `200.000₫`, `100.000₫`, `50.000₫`, `20.000₫`, `10.000₫`, `5.000₫`, `2.000₫`, `1.000₫`) → Tự tính tổng tiền thực kiểm và **Chênh lệch (Thừa / Thiếu)** (bắt buộc nhập giải trình nếu chênh lệch ≠ 0).
   - **Phân bổ tiền bàn giao**: Tách rõ **Tiền rút nộp chủ (`cash_dropped_to_safe`)** và **Tiền giữ lại đầu két cho ca sau (`next_shift_float`)**.
   - **Xác nhận bàn giao 2 bên bằng mã PIN**: Thu ngân giao ca + Thu ngân nhận ca (hoặc Quản lý) nhập PIN xác nhận → Tự động sinh **Biên bản Bàn giao Ca (Z-Report)** có thể in khổ 80mm hoặc xuất PDF, đồng thời tự đẩy tiền đầu két sang ca mới.

### 3.7. Quản lý Kho Nguyên liệu & Tối ưu Giá vốn (Inventory & COGS Engine)
- **Nguyên liệu & Quy đổi đơn vị**: Đơn vị nhập (`Kg`, `Lít`, `Thùng`, `Hộp`) ↔ Đơn vị pha chế (`g`, `ml`, `cái`).
- **Tối ưu hóa Giá vốn (Weighted Average Cost — WAC)**:
  - Khi nhập kho lô hàng mới với đơn giá mới, hệ thống tự động tính lại **Giá vốn bình quân gia quyền**:
    $$\text{Giá vốn BQ mới} = \frac{(\text{Tồn cũ} \times \text{Giá vốn cũ}) + (\text{SL nhập} \times \text{Giá nhập mới})}{\text{Tồn cũ} + \text{SL nhập}}$$
  - Tự động cập nhật giá vốn dự kiến của mọi món có sử dụng nguyên liệu đó và ghi **Snapshot giá vốn (`cogs_amount`)** vào mỗi dòng hóa đơn khi bán.
  - Theo dõi **Lịch sử biến động giá nhập** để chủ quán nhận biết nguyên liệu nào đang tăng giá ăn mòn biên lợi nhuận.
- **Xuất kho tự động & Kiểm soát hao hụt (Variance)**:
  - Bán món → tự động trừ kho theo Recipe/BOM trong transaction.
  - Phiếu **Xuất hủy / Hao hụt** (hỏng, hết hạn, pha lỗi, test món, đồ uống nhân viên) được ghi nhận tách biệt để tính vào chi phí hao hụt thực tế.
  - **Kiểm kho định kỳ (Stocktake)**: So sánh `Tồn lý thuyết` vs `Tồn thực tế` → Tính **Tỷ lệ thất thoát nguyên liệu (Actual vs Theoretical COGS)**.
  - Cảnh báo nguyên liệu dưới ngưỡng `min_stock` & sắp hết hạn sử dụng (theo lô nhập).

### 3.8. Quản lý Nhà cung cấp & Công nợ (Suppliers & Payables) *(Phân hệ chuyên biệt)*
- **Hồ sơ Nhà cung cấp**: Mã NCC, tên công ty/cơ sở, người liên hệ, SĐT, email, địa chỉ, thông tin chuyển khoản ngân hàng (hỗ trợ tạo VietQR trả nợ NCC), điều khoản thanh toán (thanh toán ngay / công nợ 7–15–30 ngày), ghi chú chất lượng.
- **Bảng giá & Danh mục mặt hàng cung cấp (`supplier_ingredients`)**: Liên kết mỗi NCC cung cấp những nguyên liệu nào, giá gần nhất, thời gian giao hàng (lead time) để dễ so sánh giá giữa các NCC khi đặt hàng.
- **Quy trình Nhập hàng từ NCC (`purchase_orders` / `purchase_receipts`)**:
  - Tạo đơn đặt hàng / phiếu nhập hàng chọn NCC, danh sách nguyên liệu, số lượng, đơn giá, chiết khấu/VAT, ngày giao, số lô & hạn sử dụng.
  - Xác nhận nhập kho → Tự động cộng tồn kho, cập nhật giá vốn WAC và ghi nhận **Công nợ phải trả NCC**.
- **Quản lý Công nợ & Thanh toán NCC (`supplier_payments`)**:
  - Theo dõi trạng thái từng phiếu nhập: `Chưa thanh toán`, `Thanh toán một phần`, `Đã thanh toán đủ`, `Quá hạn`.
  - Hỗ trợ thanh toán gộp nhiều phiếu hoặc trả từng đợt, chọn nguồn chi từ **Quỹ tiền mặt tổng / Tài khoản ngân hàng / Két ca**, tự động đồng bộ sang **Sổ quỹ Dòng tiền**.
  - Báo cáo tổng công nợ phải trả theo từng NCC & cảnh báo công nợ sắp đến hạn.

### 3.9. Khách hàng, Tích điểm & Khuyến mãi (CRM & Loyalty)
- Hồ sơ khách hàng theo SĐT, hạng thành viên (`Thành viên`, `Bạc`, `Vàng`), tổng chi tiêu, món hay gọi.
- Tích điểm & đổi điểm trừ tiền ngay tại POS; lưu lịch sử giao dịch điểm.
- Khuyến mãi: Mã Voucher, **Happy Hour** theo khung giờ, Combo tiết kiệm.

### 3.10. Nhân sự, Phân ca & Chấm công (Staff & Attendance)
- Hồ sơ nhân viên, loại lương (theo giờ part-time / theo tháng full-time), phụ cấp.
- Lịch phân ca tuần, Chấm công vào/ra ca (Clock-in / Clock-out) bằng mã PIN.
- Tổng hợp bảng công & tự động đẩy quỹ lương sang chi phí nhân sự trong báo cáo tài chính.

### 3.11. Quản lý Tài chính Chuyên nghiệp (Sổ quỹ, Chi phí, P&L & Phân tích)
- **Đa tài khoản quỹ (Cashbook / Fund Accounts)**:
  - Theo dõi tách biệt số dư thực tế của: (1) `Két tiền mặt tại quầy`, (2) `Quỹ tiền mặt tổng (chủ quán)`, (3) `Tài khoản ngân hàng`, (4) `Ví điện tử / Công nợ sàn giao hàng`.
  - Tự động ghi nhận dòng tiền vào/ra khi: Chốt ca nộp tiền (`cash_drop`), Khách chuyển khoản, Thanh toán công nợ NCC, Chi phí vận hành.
- **Quản lý Chi phí Vận hành (Expenses) phân loại Định phí / Biến phí**:
  - **Định phí (Fixed Costs)**: Thuê mặt bằng, Lương cứng, Internet/Phần mềm, Khấu hao máy pha/thiết bị.
  - **Biến phí (Variable Costs)**: Nhập nguyên liệu, Điện nước, Bao bì bổ sung, Chiết khấu sàn Delivery, Marketing, Bảo trì sửa chữa.
  - Hỗ trợ **Chi phí lặp lại định kỳ (Recurring Expenses)** (VD: tiền nhà, internet tự nhắc ghi nhận hàng tháng) và phân bổ chi phí trả trước (VD: cọc/trả tiền nhà 3 tháng phân bổ đều từng tháng để P&L không bị méo).
- **Báo cáo Kết quả Kinh doanh (P&L Statement) chuẩn quản trị**:
  - `Doanh thu gộp (Gross Sales)`
  - `(-) Giảm giá / Voucher / Hoàn hủy`
  - `(=) Doanh thu thuần (Net Revenue)`
  - `(-) Giá vốn hàng bán (COGS — snapshot từ BOM + Hao hụt/Hủy kho)`
  - `(=) Lợi nhuận gộp (Gross Profit) & Biên lợi nhuận gộp (%)`
  - `(-) Chi phí vận hành (OPEX — Định phí + Biến phí + Lương + Phí sàn)`
  - `(=) Lợi nhuận ròng (Net Profit) & Tỷ suất lợi nhuận ròng (%)`
  - Tính **Điểm hòa vốn (Break-even Revenue)** hàng tháng để chủ quán biết mỗi ngày cần bán tối thiểu bao nhiêu để có lãi.
- **Dashboard & Báo cáo chuyên sâu**:
  - Biểu đồ doanh thu theo giờ cao điểm, theo ngày/tháng, so sánh kỳ trước.
  - **Menu Engineering**: Phân loại món theo Ma trận (Bán chạy & Lời cao / Bán chạy nhưng Lời thấp / Bán chậm nhưng Lời cao / Cần loại bỏ).
  - Xuất báo cáo **CSV / In PDF** (P&L, Sổ quỹ, Bảng kê hóa đơn tiền mặt, Công nợ NCC, Kiểm kho).

---

## 4. Mô hình Dữ liệu Cốt lõi (Updated ERD)

```mermaid
erDiagram
    USERS ||--o{ SHIFTS : opens_and_handovers
    USERS ||--o{ ORDERS : creates
    CATEGORIES ||--o{ PRODUCTS : contains
    PRODUCTS ||--o{ PRODUCT_VARIANTS : has
    PRODUCTS ||--o{ RECIPES : defined_by
    INGREDIENTS ||--o{ RECIPES : used_in
    ZONES ||--o{ CAFE_TABLES : contains
    CAFE_TABLES ||--o{ ORDERS : assigned_to
    CUSTOMERS ||--o{ ORDERS : places
    SHIFTS ||--o{ ORDERS : includes
    SHIFTS ||--o{ CASH_LEDGER : tracks_cash_by_invoice
    ORDERS ||--|{ ORDER_ITEMS : contains_with_cogs_snapshot
    ORDERS ||--o{ PAYMENTS : paid_by
    PAYMENTS ||--o| CASH_LEDGER : records_cash_audit
    SUPPLIERS ||--o{ SUPPLIER_INGREDIENTS : offers
    INGREDIENTS ||--o{ SUPPLIER_INGREDIENTS : sourced_from
    SUPPLIERS ||--o{ PURCHASE_ORDERS : supplies
    PURCHASE_ORDERS ||--|{ PURCHASE_ORDER_ITEMS : contains
    PURCHASE_ORDERS ||--o{ SUPPLIER_PAYMENTS : settled_by
    INGREDIENTS ||--o{ INVENTORY_TRANSACTIONS : tracks_wac
    FUND_ACCOUNTS ||--o{ FINANCIAL_TRANSACTIONS : tracks_cashflow
```

---

## 5. Lộ trình Phát triển Theo Từng Phase (Đã cập nhật)

```mermaid
flowchart LR
    P0["Phase 0: Nền tảng, Tailwind & Auth"] --> P1["Phase 1: MVP POS, Bàn, VietQR & Lưu vết Tiền mặt"]
    P1 --> P2["Phase 2: Pha chế KDS & Bàn giao Ca / Mệnh giá"]
    P2 --> P3["Phase 3: Kho, Giá vốn WAC/BOM & Nhà cung cấp"]
    P3 --> P4["Phase 4: Khách hàng CRM & Khuyến mãi"]
    P4 --> P5["Phase 5: Tài chính P&L, Sổ quỹ & Nhân sự"]
    P5 --> P6["Phase 6: QR Order & Production"]
```

### Phase 0 — Chuẩn hóa Nền tảng, Tailwind CSS & Phân quyền
- Dọn dẹp mẫu `items` cũ, tổ chức lại Backend theo domain modules, cài **Tailwind CSS**, `react-router-dom`, `@tanstack/react-query`, `recharts`.
- Database (`sqlite` & `postgres`): `users` (kèm PIN hash), `store_settings` (tên quán, thông tin ngân hàng VietQR, VAT, khổ in bill 80mm/58mm), `audit_logs`.
- Backend: Auth JWT + đăng nhập nhanh PIN + middleware RBAC; seed tài khoản mẫu (`admin`, `manager`, `cashier`, `barista`).
- Frontend: Theme quán cà phê chuyên nghiệp bằng Tailwind CSS (Tiếng Việt + VNĐ), màn hình đăng nhập, Layout & Sidebar phân quyền, Trang Cài đặt quán.
- **DoD**: Đăng nhập mật khẩu/PIN & phân quyền hoạt động trên cả SQLite & PostgreSQL; `cargo test` & `npm run build` xanh.

### Phase 1 — MVP Vận hành: Thực đơn, Bàn, POS, VietQR, In Bill & Lưu vết Tiền mặt Hóa đơn
- Database: `categories`, `products`, `product_variants`, `modifier_groups`, `modifier_options`, `zones`, `cafe_tables`, `orders` (có `invoice_number` tuần tự), `order_items` (có sẵn cột `unit_cost_snapshot` cho Phase 3), `order_item_modifiers`, `payments` (có sẵn `cash_received`, `change_given`, `shift_id`, `cashier_id`), `cash_ledger` (lưu vết dòng tiền mặt gắn từng hóa đơn).
- Backend: CRUD Menu/Biến thể/Topping, CRUD Khu vực/Bàn (chuyển/ghép/tách), API POS tạo đơn + thanh toán (Tiền mặt lưu vết đầy đủ, VietQR động, Thẻ, kết hợp) + hủy/hoàn có lý do & bút toán đảo tiền mặt, API Dashboard ngày.
- Frontend: Trang Thực đơn, Trang Sơ đồ Bàn, **Màn hình POS cảm ứng**, Modal Thanh toán (gợi ý mệnh giá VNĐ, tự tính tiền thối, sinh mã VietQR động), **Mẫu in hóa đơn khổ 80mm / 58mm**, Trang Lịch sử Hóa đơn (xem chi tiết vết thanh toán tiền mặt), Dashboard tổng quan.
- **DoD**: Quán mở bán được ngay; mỗi hóa đơn tiền mặt lưu vết đủ `Số HĐ + Khách đưa + Tiền thối + Thực thu + Thu ngân`; in bill 80mm/58mm và quét VietQR chuẩn.

### Phase 2 — Quầy Pha chế Realtime (KDS) & Bàn giao Ca / Kiểm đếm Két tiền
- Database: `shifts` (tiền đầu ca, tổng lý thuyết từng kênh, tiền thực kiểm, chênh lệch, `cash_denominations_json` lưu chi tiết số tờ từng mệnh giá VNĐ, `cash_dropped_to_safe`, `next_shift_float`, `handover_from_user_id`, `handover_to_user_id`, `handover_verified_at`), `cash_movements` (thu/chi lẻ, nộp tiền giữa ca), cập nhật `kitchen_status` trên `order_items`.
- Backend: Kênh **SSE Realtime** POS ↔ KDS; API KDS (cập nhật trạng thái pha chế, báo hết món); API Mở ca (kế thừa tiền đầu két ca trước), Thu/Chi lẻ trong ca, **Bảng kê chi tiết 100% hóa đơn tiền mặt trong ca**, Đóng ca kiểm đếm mệnh giá & xác nhận bàn giao 2 bên bằng PIN.
- Frontend: **Màn hình Barista KDS** (âm thanh thông báo, đếm giờ chờ, báo hết món); **Trang Quản lý Ca & Bàn giao Ca** (bảng kê hóa đơn tiền mặt, bảng nhập số lượng tờ tiền VNĐ `500k → 1k`, xác nhận PIN người nhận ca, in **Biên bản Bàn giao Ca Z-Report**).
- **DoD**: Đơn từ POS hiện trên KDS < 1s; thu ngân đóng ca & bàn giao sang ca sau với bảng kê từng hóa đơn tiền mặt và kiểm đếm mệnh giá chính xác tuyệt đối.

### Phase 3 — Kho Nguyên liệu, Giá vốn (WAC + BOM Snapshot) & Quản lý Nhà cung cấp + Công nợ
- Database: `suppliers`, `supplier_ingredients`, `ingredients` (quy đổi đơn vị + `weighted_avg_cost` + `min_stock`), `recipes` (BOM theo sản phẩm & size), `purchase_orders`, `purchase_order_items` (kèm số lô, hạn dùng), `supplier_payments` (thanh toán công nợ NCC), `inventory_transactions`, `stocktakes` & `stocktake_items`.
- Backend:
  - CRUD **Nhà cung cấp**, bảng giá nguyên liệu theo NCC, Phiếu nhập hàng (PO/Receipt), Thanh toán công nợ NCC (từng phần/đủ) & báo cáo công nợ quá hạn.
  - Động cơ **Giá vốn WAC**: Nhập hàng tự tính lại giá vốn bình quân gia quyền; tạo/sửa công thức BOM hiển thị ngay giá vốn & biên lợi nhuận từng món.
  - **Tự động trừ kho + ghi Snapshot giá vốn (`unit_cost_snapshot`, `cogs_amount`)** vào `order_items` ngay trong transaction bán hàng; hoàn kho khi hủy trước pha chế.
  - Phiếu xuất hủy/hao hụt, kiểm kho định kỳ tính chênh lệch thất thoát & cảnh báo tồn kho thấp.
- Frontend: **Trang Nhà cung cấp & Công nợ** (có VietQR thanh toán NCC), **Trang Phiếu Nhập hàng**, **Trang Kho & Kiểm kho**, **Tab Công thức & Phân tích Giá vốn** trong quản lý món.
- **DoD**: Nhập hàng từ NCC → tự cập nhật tồn kho, công nợ NCC & giá vốn WAC; bán 1 ly → tự trừ nguyên liệu đúng BOM & lưu snapshot COGS cố định trên hóa đơn.

### Phase 4 — Khách hàng (CRM), Tích điểm & Khuyến mãi
- Database: `customers`, `loyalty_transactions`, `promotions`.
- Backend & Frontend: Tìm khách theo SĐT trên POS, tích điểm & đổi điểm thanh toán, hạng thành viên, Voucher, Happy Hour, Combo.
- **DoD**: Luồng tích/đổi điểm & khuyến mãi chạy mượt ngay trong POS, chiết khấu được hạch toán rõ sang báo cáo tài chính.

### Phase 5 — Quản lý Tài chính Chuyên nghiệp (Sổ quỹ, P&L, Điểm hòa vốn), Nhân sự & Báo cáo
- Database: `fund_accounts` (Két quầy, Quỹ tổng, Ngân hàng, Ví/Sàn), `financial_transactions` (Sổ quỹ dòng tiền thống nhất), `expense_categories` (Định phí / Biến phí), `expenses` (hỗ trợ chi phí định kỳ & phân bổ theo tháng), `staff_profiles`, `work_schedules`, `attendances`.
- Backend:
  - Tự động đồng bộ dòng tiền vào `fund_accounts` từ: Nộp tiền chốt ca, Chuyển khoản POS, Thanh toán NCC, Phiếu chi vận hành.
  - API **Báo cáo P&L chuẩn quản trị** (Doanh thu gộp → Doanh thu thuần → COGS snapshot + Hao hụt kho → Lợi nhuận gộp → OPEX Định/Biến phí → Lợi nhuận ròng & Điểm hòa vốn).
  - API **Menu Engineering**, doanh thu theo khung giờ, hiệu suất nhân viên, quản lý phân ca/chấm công & bảng công, xuất file **CSV**.
- Frontend: **Trang Sổ quỹ & Dòng tiền**, **Trang Chi phí & Báo cáo P&L** (biểu đồ trực quan), **Trang Báo cáo Chuyên sâu & Menu Engineering**, **Trang Nhân sự & Chấm công**.
- **DoD**: Chủ quán nắm rõ 2 bức tranh tách biệt nhưng khớp nhau: **Tiền mặt/Ngân hàng thực có (Cash Flow)** và **Lãi/Lỗ ròng chuẩn xác (P&L)**, xuất được báo cáo CSV/in PDF.

### Phase 6 — Mở rộng & Production Hardening (Tùy chọn)
- QR Order tự gọi món tại bàn (gửi đơn chờ duyệt về POS).
- Backup & Restore DB tự động (SQLite / PostgreSQL) từ giao diện Admin.
- Integration tests toàn diện cho luồng POS, Cash Ledger, Bàn giao ca, WAC/COGS & P&L; tối ưu Docker production.

---

## 6. Thư viện Bổ sung Đã Chốt

| Thành phần | Hiện có | Bổ sung | Mục đích |
| --- | --- | --- | --- |
| **Backend (Rust)** | `axum`, `sqlx`, `tokio`, `chrono`, `uuid`, `thiserror`, `tower-http` | `argon2`, `jsonwebtoken`, `tokio-stream` | Bảo mật mật khẩu/PIN, JWT Auth, SSE realtime cho KDS |
| **Frontend (React)** | `react 19`, `lucide-react`, `vite 6` | `tailwindcss` (`@tailwindcss/vite`), `react-router-dom`, `@tanstack/react-query`, `recharts` | Styling chuẩn hiện đại, điều hướng đa trang, quản lý cache API, biểu đồ P&L/doanh thu |
