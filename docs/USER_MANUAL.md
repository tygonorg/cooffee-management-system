# Hướng dẫn Sử dụng Hệ thống Quản lý Quán Cà Phê (Cafe Management System v1.0)

> **Dành cho:** Chủ quán (`admin`), Quản lý ca (`manager`), Thu ngân / Phục vụ (`cashier`), Pha chế (`barista`) và Khách gọi món tại bàn (QR Order).  
> **Ngôn ngữ / Tiền tệ / Múi giờ mặc định:** Tiếng Việt · **VNĐ (`₫`)** · `Asia/Ho_Chi_Minh`.  
> **Phiên bản:** v1.0 (Đầy đủ Phase 0 → Phase 6).  
> **Tài liệu kỹ thuật liên quan:** [Triển khai & Go-Live (DEPLOYMENT_GUIDE.md)](DEPLOYMENT_GUIDE.md) · [Kiến trúc tổng thể (CAFE_MANAGEMENT_PLAN.md)](CAFE_MANAGEMENT_PLAN.md).

---

## Mục lục

1. [Giới thiệu & Phân quyền 4 Vai trò](#1-giới-thiệu--phân-quyền-4-vai-trò)
2. [Đăng nhập & Đổi ca nhanh bằng Mã PIN](#2-đăng-nhập--đổi-ca-nhanh-bằng-mã-pin)
3. [Tổng quan Dashboard (`/`)](#3-tổng-quan-dashboard-)
4. [Quy trình Mở ca & Bán hàng tại quầy (POS `/pos` & Sơ đồ Bàn `/tables`)](#4-quy-trình-mở-ca--bán-hàng-tại-quầy-pos-pos--sơ-đồ-bàn-tables)
5. [Quầy Pha chế Realtime (Barista KDS `/kds`)](#5-quầy-pha-chế-realtime-barista-kds-kds)
6. [Lịch sử Hóa đơn & Sổ cái Tiền mặt theo Hóa đơn (`/orders`)](#6-lịch-sử-hóa-đơn--sổ-cái-tiền-mặt-theo-hóa-đơn-orders)
7. [Quản lý Ca, Kiểm đếm Mệnh giá VNĐ & Bàn giao Ca 2 bên (`/shifts`)](#7-quản-lý-ca-kiểm-đếm-mệnh-giá-vnđ--bàn-giao-ca-2-bên-shifts)
8. [Quản lý Thực đơn & Công thức Định mức BOM (`/menu`)](#8-quản-lý-thực-đơn--công-thức-định-mức-bom-menu)
9. [Quản lý Kho Nguyên liệu & Nhà cung cấp / Công nợ (`/inventory`, `/suppliers`)](#9-quản-lý-kho-nguyên-liệu--nhà-cung-cấp--công-nợ-inventory-suppliers)
10. [Khách hàng CRM, Tích điểm & Khuyến mãi (`/crm`)](#10-khách-hàng-crm-tích-điểm--khuyến-mãi-crm)
11. [Quản trị Tài chính (P&L, Sổ quỹ, Menu Engineering) & Nhân sự (`/finance`, `/hr`)](#11-quản-trị-tài-chính-pl-sổ-quỹ-menu-engineering--nhân-sự-finance-hr)
12. [QR Order tự gọi món tại bàn & Cài đặt / Sao lưu Hệ thống (`/order/:qrToken`, `/settings`)](#12-qr-order-tự-gọi-món-tại-bàn--cài-đặt--sao-lưu-hệ-thống-orderqrtoken-settings)
13. [Câu hỏi thường gặp (FAQ) & Xử lý sự cố nhanh tại quán](#13-câu-hỏi-thường-gặp-faq--xử-lý-sự-cố-nhanh-tại-quán)

---

## 1. Giới thiệu & Phân quyền 4 Vai trò

**Hệ thống Quản lý Quán Cà Phê (Cafe Management System v1.0)** được thiết kế chuyên biệt cho vận hành F&B tại Việt Nam — toàn bộ số tiền lưu bằng **số nguyên VNĐ** (không bao giờ sai số làm tròn), hỗ trợ **VietQR động**, **in hóa đơn nhiệt 80mm / 58mm**, **đối soát két tiền mặt tới từng hóa đơn**, **quầy pha chế realtime**, **tính giá vốn bình quân (WAC) theo công thức BOM**, **báo cáo Lãi/Lỗ P&L** và **QR Order tự gọi món tại bàn** chạy mượt ngay cả trong mạng Wi-Fi LAN nội bộ.

### Bảng phân quyền & Tài khoản demo

> **Lưu ý bảo mật:** Các tài khoản dưới đây chỉ dùng để trải nghiệm ở môi trường cài đặt mẫu (`SEED_DEMO_DATA=true`). Khi đưa quán vào hoạt động thực tế, **Chủ quán phải đổi ngay toàn bộ mật khẩu và mã PIN**, đồng thời đặt `SEED_DEMO_DATA=false`.

| Vai trò | Tên đăng nhập | Mật khẩu demo | Mã PIN demo | Màn hình & Quyền hạn chính |
| --- | --- | --- | --- | --- |
| **Chủ quán (`admin`)** | `admin` | `admin123` | `1111` | Toàn quyền hệ thống: quản lý tài khoản nhân viên, cài đặt quán/VietQR/tích điểm, **sao lưu / kiểm tra toàn vẹn (Verify) / tải xuống & xóa bản sao lưu DB**, xem nhật ký thao tác (`Audit Logs`). |
| **Quản lý ca (`manager`)** | `manager` | `manager123` | `2222` | Vận hành đầy đủ: thực đơn & công thức BOM, bàn & xoay mã QR mới, hoàn tiền hóa đơn, kho/nhập hàng/kiểm kho, nhà cung cấp & công nợ, CRM & khuyến mãi, tài chính P&L, xuất CSV, phân ca & bảng lương, duyệt/bàn giao ca bằng PIN. |
| **Thu ngân (`cashier`)** | `cashier` | `cashier123` | `3333` | Bán hàng tại quầy **POS**, thanh toán đa phương thức, **duyệt / từ chối Yêu cầu QR**, mở/chuyển/ghép/tách bàn, xem hóa đơn & sổ cái tiền mặt, mở ca / lập phiếu thu chi lẻ / đóng ca bàn giao, trên KDS chuyển món `Sẵn sàng → Đã giao khách`, tra cứu & thêm nhanh khách CRM tại quầy. |
| **Pha chế (`barista`)** | `barista` | `barista123` | `4444` | Màn hình **Quầy pha chế (KDS)** realtime (cập nhật trạng thái món `Chờ pha → Đang pha → Sẵn sàng → Đã giao`), **báo hết món nhanh (86 item)** đồng bộ tức thì sang POS, xem tồn kho thấp, tự chấm công & xem lịch phân ca cá nhân. |

### Lộ trình làm quen nhanh trong 5 phút đầu ngày tại quán

1. **Quản lý / Thu ngân** đăng nhập máy POS → vào **Ca & Bàn giao két** (`/shifts`) mở ca làm việc, xác nhận tiền lẻ đầu két.
2. **Nhân viên vào ca** mở **Phân ca & Chấm công** (`/hr`) → nhập **mã PIN 4–6 số** để chấm công (không làm đăng xuất thu ngân đang trực POS).
3. **Barista** mở sẵn màn hình **Quầy pha chế (KDS)** (`/kds`) trên tablet/màn hình cạnh máy pha, bật chuông thông báo.
4. **Thu ngân** bán hàng trên **Bán hàng (POS)** (`/pos`) và duyệt **Yêu cầu QR** ngay khi khách tại bàn quét mã gọi món.
5. **Cuối ca**, thu ngân thực hiện **Đóng ca & Kiểm đếm mệnh giá VNĐ** kèm xác nhận PIN 2 bên để in **Biên bản Z-Report**.
6. **Cuối ngày / cuối tuần**, chủ quán vào **Cài đặt** (`/settings`) bấm **Tạo bản sao lưu mới** và **Verify**, rồi tải 1 bản về máy cá nhân / Google Drive.

---

## 2. Đăng nhập & Đổi ca nhanh bằng Mã PIN

Hệ thống hỗ trợ 2 chế độ đăng nhập ngay trên cùng màn hình `/login`: **Tài khoản** (dành cho chủ quán, quản lý hoặc đầu ngày) và **Mã PIN nhanh** (bàn phím số cảm ứng tối ưu cho máy POS dùng chung tại quầy).

### 2.1. Đăng nhập bằng Tài khoản & Mật khẩu

1. Mở địa chỉ hệ thống (mặc định `http://<IP-máy-chủ>:5173` hoặc domain quán).
2. Ở tab **Tài khoản**, nhập **Tên đăng nhập** (VD: `admin`) và **Mật khẩu**.
3. Nhấn nút **Đăng nhập hệ thống**.
4. Nếu quán đang chạy môi trường thử nghiệm, các thẻ **Tài khoản demo** phía dưới cho phép chạm nhanh để điền sẵn thông tin.

![Màn hình đăng nhập bằng Tài khoản và Mật khẩu](images/manual/01-login-password.png)

### 2.2. Đăng nhập / Đổi ca nhanh bằng Mã PIN (máy POS cảm ứng)

1. Chạm vào tab **Mã PIN nhanh** trên màn hình đăng nhập (hoặc nhấn nút **Đổi ca PIN** ở góc dưới thanh menu trái khi đang ở trong hệ thống).
2. Chạm bàn phím số cảm ứng để nhập **mã PIN cá nhân 4–6 số** (mỗi tài khoản có một mã PIN duy nhất, hệ thống mã hóa bằng Argon2 an toàn).
3. Nhấn **Vào ca làm việc** để mở ngay không gian đúng theo vai trò của bạn.

![Màn hình bàn phím số đăng nhập nhanh bằng Mã PIN](images/manual/02-login-pin.png)

> [!TIP]
> **Mẹo vận hành tại quầy:** Khi đổi ca hoặc thu ngân cần nhờ quản lý thao tác duyệt hoàn tiền, không cần gõ mật khẩu dài — chỉ cần bấm **Đổi ca PIN** ở góc dưới sidebar. Khi nhân viên nghỉ việc, chủ quán khóa tài khoản tại **Nhân sự & Tài khoản** (`/users`) thì mã PIN và phiên đăng nhập của người đó bị thu hồi ngay lập tức.

---

## 3. Tổng quan Dashboard (`/`)

Ngay sau khi đăng nhập, màn hình **Tổng quan quản trị cà phê** giúp chủ quán và quản lý nắm trọn tình hình kinh doanh trong ngày chỉ với một lần liếc nhìn:

1. **Thanh cảnh báo vận hành tức thì** (dành cho Chủ quán / Quản lý):
   - **Cảnh báo kho nguyên liệu**: số lượng nguyên liệu sắp hết / tồn âm / lô sắp hết hạn trong 14 ngày — nhấn **Mở Kho** để xử lý ngay.
   - **Công nợ Nhà cung cấp cần theo dõi**: tổng số tiền chưa thanh toán đủ — nhấn **Trả nợ NCC** để mở trang đối soát công nợ.
2. **4 thẻ KPI hôm nay**:
   - **Doanh thu hôm nay** (kèm tổng số đơn đã thanh toán & số đơn đang mở).
   - **Giá trị TB / đơn (AOV)**.
   - **Bàn đang phục vụ** (VD: `2/12` bàn đang mở và số món đang chờ).
   - **Số dư két tiền mặt** — nhấn **Xem sổ cái tiền mặt →** để kiểm tra từng hóa đơn tiền mặt.
3. **Nút truy cập nhanh**: **Bán hàng POS**, **Sơ đồ bàn**, **Hóa đơn & Sổ két**, **Thực đơn**.
4. **Biểu đồ & Xếp hạng**:
   - **Doanh thu 7 ngày gần nhất** (chỉ tính hóa đơn đã thanh toán).
   - **Cơ cấu thanh toán hôm nay** (tách rõ Tiền mặt, Chuyển khoản VietQR, Thẻ, Ví điện tử).
   - **Top món bán chạy hôm nay** (xếp theo doanh thu & số ly).

![Màn hình Tổng quan Dashboard với KPI, cảnh báo kho, công nợ và biểu đồ](images/manual/03-dashboard-overview.png)

---

## 4. Quy trình Mở ca & Bán hàng tại quầy (POS `/pos` & Sơ đồ Bàn `/tables`)

Trước khi bán đơn đầu tiên trong ngày, thu ngân nên vào **Ca & Bàn giao két** (`/shifts`) bấm **Mở ca** (xem [Mục 7](#7-quản-lý-ca-kiểm-đếm-mệnh-giá-vnđ--bàn-giao-ca-2-bên-shifts)). Nếu quên mở ca, màn hình POS sẽ hiện thanh nhắc màu vàng ở phía trên để thu ngân không bị sót vết ca.

### 4.1. Quản lý Khu vực & Sơ đồ Bàn (`/tables`)

Trang **Khu vực & Sơ đồ bàn** hiển thị toàn bộ bàn theo khu vực (`Tầng 1`, `Tầng 2`, `Sân vườn`...) cùng trạng thái màu sắc trực quan:
- **Trống** (xanh lá): sẵn sàng đón khách.
- **Đang phục vụ** (vàng cam): hiển thị thời gian ngồi, mã hóa đơn (VD: `HD-20261227-0006`) và tổng tiền tạm tính.
- **Đặt trước** (xanh dương): khách đã đặt trước.

**Các thao tác thường dùng trên từng thẻ bàn:**
1. **Mở bàn & Gọi món / Mở đơn trên POS**: mở thẳng bàn đó sang màn hình POS.
2. **QR**: mở hộp thoại hiển thị **mã QR SVG offline** của riêng bàn đó (in thẻ để bàn, sao chép link hoặc xoay mã QR mới — xem [Mục 12](#12-qr-order-tự-gọi-món-tại-bàn--cài-đặt--sao-lưu-hệ-thống-orderqrtoken-settings)).
3. **Chuyển**: chuyển toàn bộ đơn đang mở từ bàn hiện tại sang bàn trống khác.
4. **Ghép**: gộp món từ bàn này sang một bàn khác đang phục vụ.
5. **Tách**: tách một số món ra hóa đơn riêng (hữu ích khi nhóm khách ngồi chung nhưng muốn thanh toán riêng).
6. **+ Thêm khu vực / + Thêm bàn / Sửa**: quản trị sơ đồ bàn (dành cho Chủ quán / Quản lý).

![Sơ đồ bàn trực quan theo khu vực kèm trạng thái đơn đang mở và nút QR, Chuyển, Ghép, Tách](images/manual/04-tables-map.png)

### 4.2. Gọi món trên màn hình POS cảm ứng (`/pos`)

1. Chọn **kênh bán hàng** trên giỏ hàng bên phải: **Tại bàn**, **Mang về**, hoặc **Giao hàng** (có thể gắn nguồn `GrabFood`, `ShopeeFood`, `BeFood`, `Tự giao`).
2. Tìm nhanh món bằng **tên món, mã SKU** (VD: `CF02`, `Matcha`) hoặc lọc theo chip danh mục (`Cà phê truyền thống`, `Cà phê máy`, `Trà & Trái cây`, `Đá xay & Matcha`, `Bánh ngọt`).
3. Chạm vào thẻ món để mở **cửa sổ tùy chỉnh đồ uống**:
   - **Chọn kích cỡ (Size)**: `Size S`, `Size M`, `Size L` (giá cập nhật tự động).
   - **Mức đường**: `100%`, `70%`, `50%`, `30%`, `Không đường` (chọn 1).
   - **Mức đá**: `Đá bình thường`, `Ít đá`, `Đá riêng`, `Nóng / Không đá` (chọn 1).
   - **Topping**: `Trân châu trắng`, `Kem cheese`, `Thạch cà phê`, `Shot Espresso thêm`, `Đào miếng` (chọn nhiều).
   - **Ghi chú cho pha chế**: VD `"Ít ngọt hơn chút, pha nóng mang về..."`.
4. Chỉnh số lượng `− / +` và bấm **Thêm vào đơn**.
5. **Gắn Khách hàng & Khuyến mãi ngay trên giỏ hàng:**
   - Nhập **SĐT khách hàng** (VD: `0909000001`) để nhận diện hạng (`Thành viên` / `Bạc` / `Vàng`), xem điểm khả dụng và **Đổi điểm** trừ trực tiếp vào hóa đơn. Nếu là khách mới, bấm thêm nhanh ngay tại quầy.
   - Nhập mã **Voucher** (VD: `CHAOBAN15`) và nhấn **Áp dụng**, hoặc chạm vào các chip khuyến mãi **Happy Hour / Combo** tự động gợi ý.
6. Chọn **Lưu bàn** (nếu khách uống trước trả sau — đơn lập tức đẩy sang **KDS** cho pha chế!) hoặc nhấn **Thanh toán**.

![Màn hình POS cảm ứng với cửa sổ chọn Size, Đường, Đá, Topping và ghi chú pha chế](images/manual/05-pos-ordering.png)

### 4.3. Thanh toán Tiền mặt / VietQR động / Split Payment & In hóa đơn nhiệt

Khi bấm **Thanh toán**, hộp thoại thu tiền mở ra với 4 phương thức và chế độ **Thanh toán kết hợp**:

1. **Tiền mặt**: chọn nhanh mệnh giá gợi ý VNĐ (`Khách đưa đủ`, `50.000₫`, `100.000₫`, `200.000₫`, `500.000₫`...) → hệ thống tự tính **Tiền thối lại** và bắt buộc `Khách đưa >= Cần thu`.
2. **VietQR**: hệ thống tự động sinh **mã VietQR chuẩn Napas 247** nhúng chính xác **số tiền phải thu** và **nội dung mã hóa đơn** (VD: `HD-MOI` hoặc `HD-20261227-0008`). Khách chỉ cần quét bằng app ngân hàng mà không phải gõ tay số tiền! Thu ngân có thể nhập thêm *Mã giao dịch ngân hàng* để đối chiếu.
3. **Thẻ / Ví điện tử**: ghi nhận giao dịch quẹt POS ngân hàng hoặc ví điện tử/đối soát sàn giao hàng.
4. **Thanh toán kết hợp (Split Payment)**: nhấn nút **Thanh toán kết hợp** ở góc trên phải để chia 1 hóa đơn thành nhiều khoản (VD: `100.000₫ Tiền mặt` + phần còn lại `Chuyển khoản VietQR`). **Chỉ phần tiền mặt mới cộng vào két tiền mặt!**
5. Nhấn **Xác nhận thu** → trong **1 giao dịch nguyên tử duy nhất**, hệ thống đồng thời: chốt hóa đơn `paid`, ghi Sổ cái Tiền mặt (nếu có tiền mặt), đồng bộ Sổ quỹ ngân hàng/ví (nếu có chuyển khoản/thẻ/ví), trừ nguyên liệu theo BOM + chụp lại giá vốn COGS snapshot, tích/đổi điểm cho khách CRM, giải phóng bàn (nếu không còn đơn mở), và đẩy đơn sang KDS.
6. Màn hình hiển thị **Hóa đơn nhiệt khổ 80mm / 58mm** sẵn sàng in ngay (ghi rõ tên khách, hạng, giảm giá KM, điểm đổi/tích, khách đưa & tiền thối).

![Modal Thanh toán với mã VietQR động Napas 247 tự điền số tiền và nút Thanh toán kết hợp](images/manual/06-pos-payment-vietqr.png)

> [!TIP]
> **Thủ thuật in hóa đơn 1 chạm không hộp thoại:** Trên Chrome/Edge tại máy POS, đặt máy in nhiệt mặc định, chọn **Lề = None**, tắt **Headers and footers**. Quản lý kỹ thuật có thể mở Chrome với cờ `--kiosk-printing` để in tức thì sau khi bấm thu tiền.

---

## 5. Quầy Pha chế Realtime (Barista KDS `/kds`)

Màn hình **Quầy pha chế Realtime (Barista KDS)** nhận đơn tức thì từ POS qua kết nối **SSE (`Trực tiếp (SSE)`)** — không cần nhấn F5, đơn mới xuất hiện kèm **tiếng chuông thông báo** ngay khi thu ngân lưu bàn hoặc thanh toán.

### 5.1. Đọc thẻ pha chế & Xử lý theo thứ tự FIFO

- **Sắp xếp FIFO** (đơn vào trước nằm trước bên trái/trên) để đảm bảo không khách nào bị pha sau.
- **Đếm giờ chờ đổi màu tự động:**
  - 🟢 **Xanh lá (`< 5 phút`)**: Bình thường.
  - 🟡 **Vàng (`5–10 phút`)**: Ưu tiên đẩy nhanh tiến độ.
  - 🔴 **Đỏ (`> 10 phút`)**: Cảnh báo trễ đơn!
- Mỗi thẻ ghi rõ **Mã HĐ**, **Kênh / Bàn**, **Giờ gửi**, **Trạng thái thanh toán**, **Ghi chú đơn** (nền vàng cam nổi bật), **Số lượng**, **Size**, **Đường/Đá/Topping** và **Ghi chú riêng từng ly**.

### 5.2. Quy trình chuyển trạng thái món

1. Chạm nút **Bắt đầu pha** trên từng món (hoặc **Bắt đầu pha tất cả** dưới chân thẻ) → trạng thái chuyển sang **`Đang pha`**.
2. Khi pha xong, chạm **Sẵn sàng** (hoặc **Sẵn sàng tất cả**) → trạng thái chuyển sang **`Sẵn sàng`** để thu ngân/phục vụ bưng ra bàn.
3. Khi đã giao cho khách, **Thu ngân** hoặc **Barista** chạm **Đã giao khách** (hoặc **Giao tất cả**) → đơn hoàn tất và chuyển sang tab **Đã giao hôm nay**.
   *(Lưu ý phân quyền: tài khoản `cashier` chỉ được bấm chuyển từ `Sẵn sàng → Đã giao khách` để không làm lệch trạng thái pha chế của quầy bar).*

### 5.3. Báo hết món nhanh (86 item)

Khi hết nguyên liệu giữa giờ cao điểm (VD: hết bột Matcha hoặc hết bánh Tiramisu):
1. Barista nhấn nút đỏ **Báo hết món (86)** ở góc trên phải màn hình KDS.
2. Gạt công tắc món hết sang **`Tạm hết`**.
3. Toàn bộ màn hình **POS** và **trang QR Order của khách** sẽ tự động ẩn/khóa món đó **tức thì**, tránh tình huống thu ngân nhận tiền xong lại hết món!

![Màn hình Quầy Pha chế Realtime KDS với thẻ FIFO, đếm giờ chờ, trạng thái và nút Báo hết món (86)](images/manual/07-kds-barista.png)

---

## 6. Lịch sử Hóa đơn & Sổ cái Tiền mặt theo Hóa đơn (`/orders`)

Trang **Hóa đơn & Sổ cái Tiền mặt** gồm 2 tab:
- **Lịch sử Hóa đơn**: tìm kiếm theo mã HĐ, tên khách, thu ngân; lọc theo ngày, trạng thái (`Đang mở`, `Đã thanh toán`, `Đã hủy`, `Đã hoàn tiền`), kênh bán; xem chi tiết, **in lại bill 80mm/58mm**, xem **Snapshot Giá vốn (COGS lúc bán)** (chỉ Chủ quán/Quản lý), hủy đơn nháp hoặc **Hoàn tiền hóa đơn** (có lý do bắt buộc + tùy chọn *Hoàn lại nguyên liệu đã trừ vào kho*).
- **Sổ cái Tiền mặt theo Hóa đơn**: sổ vết bất biến giúp truy tới từng đồng, từng phút, từng hóa đơn nếu két tiền mặt bị lệch!

**Ý nghĩa các cột trong Sổ cái Tiền mặt:**
- **Cần thu**: đúng phần tiền mặt phải thu của hóa đơn (với đơn *Split Payment* như `HD-20261227-0003`, chỉ hiện đúng `100.000₫` tiền mặt, không lẫn phần chuyển khoản).
- **Khách đưa**: số tiền mặt thực tế khách đưa cho thu ngân.
- **Tiền thối**: tiền mặt thu ngân đã trả lại (`Khách đưa − Cần thu`).
- **Biến động két**: số tiền thực tăng (`+`) hoặc giảm (`−` khi hoàn tiền mặt) trong két.
- **Số dư két**: số dư tiền mặt hóa đơn lũy kế **ngay sau hóa đơn đó**.

![Tab Sổ cái Tiền mặt theo Hóa đơn hiển thị Cần thu, Khách đưa, Tiền thối, Biến động két và Số dư két](images/manual/08-orders-cash-ledger.png)

---

## 7. Quản lý Ca, Kiểm đếm Mệnh giá VNĐ & Bàn giao Ca 2 bên (`/shifts`)

Đây là quy trình cốt lõi giúp chủ quán yên tâm giao két tiền cho nhân viên mà không phải lo thất thoát hay tranh cãi cuối ca.

### 7.1. Mở ca đầu ngày / Nhận ca

1. Vào **Ca & Bàn giao két** (`/shifts`).
2. Hệ thống tự động gợi ý **Tiền lẻ đầu két (`opening_float`)** kế thừa từ số tiền *giữ lại đầu két* của biên bản ca trước.
3. Thu ngân đếm lại tiền mặt đầu ca trong két, nhập ghi chú (nếu có) và nhấn **Mở ca**.
   *(Tại cùng một thời điểm, hệ thống đảm bảo chỉ tồn tại duy nhất **1 ca đang mở**).*

### 7.2. Theo dõi trong ca & Lập phiếu Thu/Chi lẻ, Nộp tiền giữa ca

Trong màn hình **Ca hiện tại**:
- **Công thức két hiển thị trực tiếp trên đầu trang:**
  $$\text{Tiền mặt lý thuyết} = \text{Đầu ca} + \text{Thu tiền mặt HĐ} - \text{Hoàn tiền mặt} + \text{Thu lẻ} - \text{Chi lẻ} - \text{Nộp giữa ca}$$
- Nhấn **Thu/Chi lẻ & Nộp giữa ca** (hoặc **+ Lập phiếu**) khi phát sinh:
  - **Chi lẻ trong ca (`cash_out`)**: mua đá viên gấp (như minh họa `-150.000₫`), mua sữa tươi bổ sung, trả phí ship hàng...
  - **Thu lẻ trong ca (`cash_in`)**: chủ quán bỏ thêm tiền lẻ đổi cho khách.
  - **Nộp tiền giữa ca (`cash_drop`)**: rút bớt tiền khi két quá đầy nộp vào két sắt/quỹ tổng (tự động đồng bộ sang Sổ quỹ!).
  - Có thể yêu cầu **PIN người duyệt** (VD: Quản lý `2222`) để ghi rõ người chịu trách nhiệm ngay trên bảng kê.
- Phía dưới hiển thị **Bảng kê 100% hóa đơn tiền mặt trong ca** để hai bên đối chiếu minh bạch từng bill.
- Nhấn **In X-Report tạm** bất cứ lúc nào để kiểm tra số liệu giữa ca mà không đóng ca.

![Màn hình quản lý ca đang mở với công thức két, phiếu chi lẻ 150.000đ và bảng kê 100% hóa đơn tiền mặt](images/manual/09-shifts-active-ledger.png)

### 7.3. Đóng ca, Kiểm đếm Mệnh giá VNĐ & Xác nhận PIN 2 bên (Z-Report)

1. Cuối ca, thu ngân nhấn nút **Đóng ca & Bàn giao PIN**.
2. **Bước 1 — Kiểm đếm số tờ tiền mặt thực tế trong két**: nhập số lượng từng tờ tiền từ **`500.000₫` → `1.000₫`** bằng nút `− / +` hoặc gõ trực tiếp. Hệ thống tự cộng **Thực đếm (Mệnh giá)** và tính ngay **Chênh lệch = Thực đếm − Lý thuyết**.
   - Nếu **Chênh lệch ≠ 0** (thừa hoặc thiếu, như ví dụ `+27.000₫`), hệ thống **bắt buộc nhập Lý do giải trình chênh lệch két** mới cho chốt ca.
3. **Bước 2 — Phân bổ tiền bàn giao** (tổng 2 mục phải bằng đúng 100% tiền thực đếm):
   - **Tiền rút nộp chủ (`cash_dropped_to_safe`)**: tự động chuyển sang **Quỹ tiền mặt tổng** trên Sổ quỹ.
   - **Tiền giữ lại đầu két ca sau (`next_shift_float`)**: tự động gợi ý làm tiền đầu ca cho thu ngân ca tiếp theo (có các nút chọn nhanh **Giữ lại bằng đầu ca**, **Giữ 1tr**, **Nộp toàn bộ**).
4. **Bước 3 — Xác nhận PIN bàn giao 2 bên**: nhập **mã PIN của người nhận ca / quản lý** rồi nhấn **Xác nhận chốt ca & In Z-Report**.
5. Hệ thống khóa ca, tự động mở **Biên bản Bàn giao Ca (Z-Report)** khổ 80mm/58mm để in kẹp cùng tập tiền nộp chủ. Có thể xem/in lại bất cứ lúc nào ở tab **Lịch sử Ca & Z-Report**.

![Modal Đóng ca với bảng kiểm đếm mệnh giá VNĐ từ 500k đến 1k, tính chênh lệch và phân bổ tiền bàn giao](images/manual/10-shifts-close-denominations.png)

> [!IMPORTANT]
> **Nguyên tắc vàng:** Tuyệt đối **không** tự rút tiền trong két đi mua đồ mà không lập phiếu **Chi lẻ trong ca**. Mọi khoản chi đều phải có phiếu để `Chênh lệch cuối ca = 0₫`.

---

## 8. Quản lý Thực đơn & Công thức Định mức BOM (`/menu`)

Trang **Thực đơn & Size** gồm 3 tab: **Món uống**, **Danh mục**, và **Tùy chọn & Topping**.

### 8.1. Quản lý Món, Biến thể & Trạng thái bán
- Chủ quán / Quản lý nhấn **+ Thêm món mới** hoặc **Chỉnh sửa** để thiết lập tên món, mã SKU, danh mục, giá gốc, các Size (`S`/`M`/`L` kèm chênh lệch giá) và gán các nhóm tùy chọn (`Mức đường`, `Mức đá`, `Topping`).
- Gạt nhanh trạng thái **`Đang bán` ↔ `Tạm hết`** (hoặc `Ngừng bán`) bất cứ lúc nào — đồng bộ tức thì sang POS & QR Order.

### 8.2. Thiết lập Công thức Định mức (BOM) & Kiểm soát % Food Cost

1. Ở dòng món cần cấu hình (VD: **Cà phê sữa đá** `CF02`), nhấn nút **Công thức**.
2. Chọn tab **Mặc định** hoặc từng Size riêng (`Size S`, `Size M`, `Size L` — nếu không ghi đè, Size sẽ tự kế thừa công thức mặc định).
3. Nhấn **+ Thêm nguyên liệu**, chọn nguyên liệu trong kho (bao gồm **cả bao bì**: ly nhựa, nắp cầu, ống hút...) và nhập đúng định lượng (`g`, `ml`, `cái`).
4. Hệ thống lập tức tính toán 4 chỉ số sống còn của quán cà phê:
   - **Giá bán** (VD: `35.000₫`)
   - **Giá vốn định mức** (tính theo **WAC mới nhất** trong kho — VD: `8.158₫`)
   - **Lợi nhuận gộp** (`26.842₫`)
   - **% Giá vốn (Food Cost)** (`23.3%` — nếu vượt **`> 35%`**, hệ thống tự bật cảnh báo đỏ để chủ quán cân nhắc tăng giá hoặc tối ưu định lượng!)
5. Nhấn **Lưu công thức**. Từ thời điểm này, mỗi ly bán ra trên POS sẽ **tự động trừ đúng nguyên liệu trong kho** và **chụp lại (snapshot) giá vốn cố định tại thời điểm bán** để báo cáo tài chính quá khứ không bao giờ bị biến dạng khi giá hạt cà phê tăng/giảm sau này.

![Modal Công thức định mức BOM của món Cà phê sữa đá hiển thị 6 nguyên liệu, giá vốn 8.158đ và Food Cost 23.3%](images/manual/11-menu-recipe-bom.png)

---

## 9. Quản lý Kho Nguyên liệu & Nhà cung cấp / Công nợ (`/inventory`, `/suppliers`)

### 9.1. Theo dõi Tồn kho, Cảnh báo, Xuất hủy & Kiểm kho (`/inventory`)

Trang **Kho Nguyên liệu & Giá vốn (WAC / BOM)** gồm 4 tab: **Tồn kho & Cảnh báo**, **Phiếu Nhập hàng (PO)**, **Kiểm kho (Stocktake)**, và **Lịch sử & Giá vốn BOM**.

- **4 thẻ cảnh báo đầu trang:** Tổng giá trị tồn kho, **Sắp hết hàng** (tồn `≤` ngưỡng tối thiểu `min_stock` — như `Bột Matcha Uji Nhật Bản` chỉ còn `108 g / 150 g` kèm nhãn vàng **Sắp hết**), **Tồn kho âm** (hệ thống vẫn cho phép thu ngân bán hàng khi quên nhập kho để không mất doanh thu, nhưng đánh dấu đỏ để quản lý kiểm tra), và **Lô sắp hết hạn (14 ngày)**.
- **Quy đổi đơn vị thông minh**: nhập theo đơn vị mua sỉ (`kg`, `lít`, `cây`, `hộp`), pha chế trừ theo đơn vị nhỏ (`g`, `ml`, `cái`).
- **Xuất hủy / Hao hụt**: nhấn nút **Xuất hủy** ở dòng nguyên liệu bị hỏng, hết hạn, pha lỗi hoặc dùng test món/nhân viên — chi phí này được tách bạch tự động vào báo cáo P&L.
- **Kiểm kho định kỳ (Stocktake)**: vào tab **Kiểm kho**, nhập số tồn đếm thực tế → hệ thống tự cân bằng tồn, tính giá trị thất thoát và đồng bộ sang **P&L**.

![Màn hình Kho Nguyên liệu với cảnh báo Bột Matcha sắp hết, quy đổi đơn vị và giá vốn WAC](images/manual/12-inventory-stock.png)

### 9.2. Quản lý Nhà cung cấp, Phiếu Nhập hàng (PO) & Công nợ (`/suppliers`)

Quy trình nhập hàng chuẩn giúp quán kiểm soát sát **giá vốn WAC** và **không bao giờ quên hạn trả nợ NCC**:

1. **Tạo Nhà cung cấp** (tab **Danh sách Nhà cung cấp**): nhập mã NCC, người liên hệ, SĐT, **điều khoản công nợ** (7/15/30 ngày) và **thông tin tài khoản ngân hàng** để hỗ trợ sinh mã VietQR trả nợ tự động.
2. **Thiết lập Bảng giá nguyên liệu** (nút **Bảng giá** trên từng NCC): ghi nhớ giá gần nhất & số ngày giao hàng để so sánh giữa các NCC.
3. **Lập & Nhận Phiếu nhập hàng (PO)** (tại `/inventory` → **Phiếu Nhập hàng (PO)**):
   - Nhập số lượng theo đơn vị mua, đơn giá, số lô & hạn sử dụng → lưu phiếu nháp (`PN-YYYYMMDD-xxxx`).
   - Khi hàng về quán, kiểm đếm đủ rồi nhấn **Xác nhận nhập kho (cập nhật WAC)** → hệ thống tự động: cộng tồn kho, **tính lại Giá vốn Bình quân Gia quyền (WAC)**, đặt hạn trả nợ `due_date`, và cho phép ghi nhận ngay khoản trả trước (nếu có).
4. **Theo dõi & Thanh toán Công nợ** (tại `/suppliers` → tab **Công nợ & Thanh toán NCC**):
   - Lọc các phiếu **Chưa trả**, **Trả 1 phần**, hoặc tích **Chỉ hiện quá hạn**.
   - Nhấn nút **Thanh toán** cạnh phiếu nợ (VD: `PN-20261227-0002` còn nợ `1.150.000₫` hoặc `PN-20261227-0001` còn nợ `770.000₫`) → hệ thống mở cửa sổ thanh toán có **mã VietQR động trả nợ NCC**, chọn nguồn tiền chi (`Két quầy` / `Quỹ tiền mặt tổng` / `Tài khoản ngân hàng`) → tự động trừ đúng tài khoản quỹ trên **Sổ quỹ Dòng tiền**!

![Trang Nhà cung cấp và Công nợ phải trả với 2 phiếu nhập hàng chưa trả đủ và nút Thanh toán VietQR](images/manual/13-suppliers-payables.png)

---

## 10. Khách hàng CRM, Tích điểm & Khuyến mãi (`/crm`)

Trang **Khách hàng (CRM), Tích điểm & Khuyến mãi** gồm 2 tab:

### 10.1. Hồ sơ Khách hàng, Tích điểm & Hạng Thành viên
- Hệ thống tự nhận diện khách hàng qua **SĐT** (tự chuẩn hóa bỏ dấu cách/gạch ngang).
- **Chính sách mặc định** (có thể thay đổi tại **Cài đặt** `/settings`):
  - Tích **`1 điểm`** cho mỗi **`10.000₫`** chi tiêu; đổi **`1 điểm = 1.000₫`**.
  - 3 hạng thành viên tự nâng cấp theo tổng chi tiêu: **Thành viên** (`< 2.000.000₫`), **Hạng Bạc** (`≥ 2.000.000₫`), **Hạng Vàng** (`≥ 5.000.000₫`).
- Nhấn **Chi tiết** trên từng khách hàng để xem **thanh tiến độ lên hạng**, **món khách hay gọi nhất**, **lịch sử đơn hàng**, **lịch sử cộng/trừ điểm**, và form **điều chỉnh điểm thủ công có lý do** (chỉ Chủ quán/Quản lý).
- Khi hoàn tiền một hóa đơn, hệ thống tự động **hoàn lại điểm khách đã đổi** và **thu hồi điểm đã tích** (không làm âm điểm khách).

### 10.2. Khuyến mãi (Voucher, Happy Hour & Combo)
Chuyển sang tab **Khuyến mãi** để tạo và bật/tắt nhanh 3 loại chương trình:
- **Voucher**: mã giảm giá theo `%` (có trần giảm tối đa) hoặc số tiền cố định, điều kiện đơn tối thiểu và giới hạn lượt dùng (VD: `CHAOBAN15` giảm 15%, tối đa 30.000₫).
- **Happy Hour**: tự động áp dụng trong khung giờ vàng theo giờ quán (VD: `14:00–17:00`).
- **Combo**: tự động giảm giá khi giỏ hàng đủ các món kết hợp (VD: *Cà phê sữa đá + Bánh Croissant bơ* giảm `15.000₫`).

![Trang Khách hàng CRM hiển thị phân hạng Thành viên/Bạc/Vàng, điểm khả dụng và tổng chi tiêu](images/manual/14-crm-customers-promotions.png)

---

## 11. Quản trị Tài chính (P&L, Sổ quỹ, Menu Engineering) & Nhân sự (`/finance`, `/hr`)

### 11.1. Báo cáo Kết quả Kinh doanh (P&L) & Điểm hòa vốn (`/finance`)

Hệ thống tách bạch rõ **2 bức tranh tài chính**: **Lãi/Lỗ hoạt động (P&L)** và **Tiền thực có trong quỹ (Cash Flow)** để chủ quán không bao giờ bị nhầm lẫn "tài khoản còn tiền = đang có lãi".

Tại tab **Báo cáo P&L & Hòa vốn**:
1. Chọn nhanh kỳ báo cáo (**Hôm nay**, **7 ngày**, **Tháng này**) hoặc khoảng ngày tùy chỉnh.
2. Đọc nhanh 4 thẻ KPI (`Doanh thu thuần`, `Lợi nhuận gộp & Biên %`, `Tổng chi phí OPEX`, `Lợi nhuận ròng & Điểm hòa vốn`).
3. Xem **Phân tích Điểm hòa vốn (Break-even Analysis)** để biết mỗi tháng / mỗi ngày quán cần bán tối thiểu bao nhiêu để bắt đầu có lãi.
4. Theo dõi **Biểu đồ Doanh thu, Giá vốn, OPEX & Lãi ròng theo ngày** và bảng **Báo cáo P&L chuẩn quản trị** bên phải:
   - `Doanh thu gộp` → `(-) Giảm giá thủ công / KM / Đổi điểm` → **`Doanh thu thuần`**
   - `(-) Giá vốn bán hàng (COGS Snapshot)` + `(-) Hao hụt hủy & kiểm kho âm` → **`Lợi nhuận gộp (%)`**
   - `(-) Định phí (OPEX cố định)` + `(-) Biến phí` → **`Lợi nhuận ròng (%)`**
   - *(Dòng **Lương ước tính từ chấm công** được tách riêng tham chiếu để không cộng trùng với phiếu chi lương cứng).*
5. Nhấn **Xuất CSV P&L** (chuẩn UTF-8 BOM mở ngay bằng Microsoft Excel tiếng Việt không lỗi font).

![Báo cáo P&L chuẩn quản trị với biểu đồ Recharts, điểm hòa vốn và nút xuất CSV](images/manual/15-finance-pnl.png)

### 11.2. Sổ quỹ 4 Tài khoản, Chi phí phân bổ & Báo cáo Chuyên sâu

Chuyển sang tab **Sổ quỹ & Dòng tiền**:
- Theo dõi tách biệt số dư thực tế của **4 tài khoản quỹ**: **`Két tiền mặt tại quầy`** (`CASH_DRAWER`), **`Quỹ tiền mặt tổng`** (`MAIN_CASH`), **`Tài khoản ngân hàng VietQR`** (`BANK_ACCOUNT`), và **`Ví điện tử & Sàn giao hàng`** (`EWALLET_DELIVERY`).
- Tự động đồng bộ khi: khách trả VietQR/Thẻ/Ví trên POS, thu ngân nộp tiền chốt ca (`cash_drop`), trả công nợ NCC, hoặc lập phiếu chi vận hành.
- Nhấn **Chuyển quỹ nội bộ** (VD: nộp tiền mặt từ Quỹ tổng vào Ngân hàng) hoặc **Thu / Chi thủ công** (bắt buộc nhập lý do).

![Tab Sổ quỹ và Dòng tiền hiển thị 4 tài khoản quỹ, chuyển quỹ nội bộ và lịch sử biến động](images/manual/16-finance-cashbook.png)

**2 tab còn lại trong `/finance`:**
- **Chi phí vận hành**: lập phiếu chi phân loại **Định phí** (mặt bằng, lương cứng, internet, khấu hao) / **Biến phí** (điện nước, marketing, bao bì, sửa chữa). Hỗ trợ đánh dấu **Chi phí định kỳ** và **Phân bổ chi phí trả trước theo tháng (`amortize_months`)** — VD: đóng tiền nhà 3 tháng `90.000.000₫` sẽ được chia đều `30.000.000₫/tháng` để P&L từng tháng chính xác!
- **Báo cáo chuyên sâu**: xem **Ma trận Menu Engineering** (*Ngôi sao / Bò sữa / Tiềm năng / Cần xem xét*), **Biểu đồ doanh thu theo 24 khung giờ cao điểm**, **Hiệu suất bán hàng theo nhân viên**, và thanh **Xuất CSV 6 báo cáo** (`P&L`, `Đơn hàng`, `Sổ tiền mặt`, `Menu Engineering`, `Công nợ NCC`, `Bảng công / Lương`).

### 11.3. Chấm công nhanh PIN, Lịch phân ca tuần & Bảng lương (`/hr`)

1. **Chấm công cá nhân (1 chạm)**: nhấn **Vào ca** / **Ra ca** cho tài khoản đang đăng nhập.
2. **Chấm công nhanh tại quầy bằng mã PIN**: nhân viên đến ca chỉ cần gõ **mã PIN 4–6 số** rồi bấm **PIN Vào ca** (hoặc **PIN Ra ca** khi tan ca) ngay trên máy POS — **không làm đăng xuất thu ngân đang bán hàng**! Hệ thống chặn chấm công trùng phiên mở để tránh sai giờ công.
3. **Lịch phân ca tuần** (Chủ quán / Quản lý): nhấn **+ Ca** ở từng ô ngày × nhân viên để sắp ca `Sáng / Chiều / Tối / Cả ngày`.
4. **Chấm công & Bảng công / Lương**: xem tổng giờ làm thực tế, cập nhật mức lương theo giờ (`part-time`) / theo tháng (`full-time`) & phụ cấp, rồi nhấn **Xuất CSV Lương** cuối tháng.

![Màn hình Nhân sự với trạm Chấm công cá nhân, Chấm công nhanh PIN tại quầy và Lịch phân ca tuần](images/manual/17-hr-attendance-pin.png)

---

## 12. QR Order tự gọi món tại bàn & Cài đặt / Sao lưu Hệ thống (`/order/:qrToken`, `/settings`)

### 12.1. In thẻ QR để bàn & Trải nghiệm khách tự gọi món trên điện thoại

**Chuẩn bị thẻ QR (1 lần duy nhất tại `/tables`):**
1. Vào **Sơ đồ bàn** (`/tables`) → nhấn nút **QR** trên từng bàn.
2. Mã QR được vẽ **100% offline bằng SVG** (chạy mượt ngay cả khi mất Internet, chỉ cần Wi-Fi LAN quán hoạt động).
   > **Lưu ý LAN:** Trước khi nhấn **In thẻ QR để bàn**, hãy mở trang `/tables` bằng **IP LAN tĩnh của máy chủ** (VD: `http://192.168.1.50:5173/tables` thay vì `http://localhost:5173/tables`) để điện thoại khách truy cập được!
3. Nếu thẻ QR bị hỏng hoặc muốn hủy mã cũ do khách chụp mang về, Chủ quán/Quản lý nhấn **Đổi mã QR mới** → mã cũ lập tức vô hiệu (`404`).

**Trải nghiệm của khách tại bàn (`/order/:qrToken`):**
1. Khách quét QR bằng camera điện thoại (không cần cài app, không cần đăng nhập).
2. Trang thực đơn di động hiện rõ tên quán, địa chỉ, số bàn (`TẦNG 1 · Bàn 104`), ô tìm món và lọc danh mục. Chỉ hiển thị các món **`Đang bán`** (tự ẩn giá vốn, tồn kho nội bộ).
3. Khách chạm dấu **`+`** chọn Size / Đường / Đá / Topping → mở giỏ hàng gửi yêu cầu.
4. Ngay sau khi gửi, màn hình tự động hiện hộp trạng thái **Đang chờ nhân viên xác nhận...** kèm mã theo dõi (VD: `QR-20261227-0001`), **tự động cập nhật mỗi 4 giây** cho tới khi thu ngân duyệt hoặc từ chối (kèm mã hóa đơn `HD-...` hoặc lý do từ chối).

![Màn hình điện thoại khách quét mã QR tại Bàn 104 đang theo dõi trạng thái duyệt yêu cầu QR-20261227-0001](images/manual/18-guest-qr-order.png)

### 12.2. Duyệt / Từ chối Yêu cầu QR ngay trên POS (`/pos`)

1. Khi khách gửi yêu cầu gọi món, nút **Yêu cầu QR** góc trên màn hình POS nhảy badge số lượng chờ duyệt **realtime** (qua SSE).
2. Thu ngân bấm mở ngăn kéo **Hàng đợi gọi món QR** (3 tab: `Chờ duyệt`, `Đã duyệt`, `Đã từ chối`).
3. Kiểm tra lại số bàn, tên/SĐT khách, ghi chú và danh sách món:
   - Nhấn **Duyệt vào bàn**: hệ thống tự động tạo hóa đơn `HD-...` mới (nếu bàn trống) hoặc **gộp thêm món vào đơn đang mở** (nếu bàn đang ngồi), đồng thời đẩy thẳng xuống **Barista KDS**.
   - Nhấn **Từ chối**: bắt buộc nhập lý do ngắn gọn (VD: *"Bánh Tiramisu vừa hết, quán mời bạn đổi món khác"*) để khách thấy ngay trên điện thoại.

![Ngăn kéo Hàng đợi gọi món QR trên POS hiển thị 2 yêu cầu chờ duyệt kèm nút Duyệt vào bàn và Từ chối](images/manual/19-pos-qr-approval.png)

### 12.3. Cài đặt Quán, VietQR, Khổ in bill & Sao lưu Database (`/settings` — Chỉ Chủ quán `admin`)

Trang **Cài đặt quán & VietQR** gồm 5 khu vực rõ ràng:
1. **Thông tin quán**: tên quán, địa chỉ, SĐT, múi giờ (hiện trên hóa đơn nhiệt, Z-Report & trang QR Order).
2. **Tài khoản ngân hàng VietQR**: chọn ngân hàng (tự điền Mã BIN), nhập số tài khoản & tên chủ tài khoản **IN HOA không dấu** → khung **Xem trước hóa đơn** bên phải tự sinh mã QR mẫu để quét thử ngay!
3. **Thuế VAT & Hóa đơn nhiệt**: thiết lập VAT mặc định (`0%`, `8%`, `10%`), khổ giấy **`80mm`** hoặc **`58mm`** và lời cảm ơn chân hóa đơn.
4. **Chính sách Tích điểm & Hạng thành viên**: tỷ lệ tích/đổi điểm và ngưỡng chi tiêu lên hạng Bạc / Vàng.
5. **Sao lưu Database & Bảo mật Production** (tách riêng bên dưới nút *Lưu cài đặt quán*):
   - Hiển thị nhanh 5 thông số hệ thống (`DB Driver`, `Phiên bản`, `Rate Limit`, `Security Headers`, `Tổng bản sao lưu`).
   - Nhập ghi chú (VD: `"Cuối ngày 27/12"`) → nhấn **Tạo bản sao lưu mới**. Hệ thống tạo bản snapshot nóng an toàn (`VACUUM INTO` với SQLite / `pg_dump` với PostgreSQL) ngay cả khi quán đang mở bán!
   - Trên bảng quản lý bản sao lưu: nhấn **Verify** để kiểm tra toàn vẹn thực tế (`PRAGMA integrity_check = ok`), nhấn **Tải về** để cất giữ ngoài máy chủ (Google Drive / USB / NAS), hoặc nhấn **Xóa** các bản quá cũ.

![Trang Cài đặt quán với xem trước hóa đơn nhiệt 80mm VietQR và khu vực Sao lưu Database có nút Verify, Tải về](images/manual/20-settings-vietqr-backup.png)

---

## 13. Câu hỏi thường gặp (FAQ) & Xử lý sự cố nhanh tại quán

### 1. Quán bị mất Internet giữa giờ cao điểm thì có bán hàng được không?
- **Có!** Nếu máy chủ chạy cục bộ trong mạng LAN nội bộ (Wi-Fi/cáp LAN quán), toàn bộ **POS**, **Sơ đồ bàn**, **KDS SSE**, **In hóa đơn nhiệt**, **Sổ két** và **QR Order SVG** vẫn hoạt động 100% bình thường vì không phụ thuộc Internet.
- Chỉ riêng ảnh mã QR VietQR (tải từ `img.vietqr.io`) cần Internet để hiển thị; khi mất mạng, thu ngân có thể thu tiền mặt hoặc cho khách quét mã QR tĩnh in sẵn ở quầy rồi ghi nhận phương thức `VietQR` kèm mã giao dịch.

### 2. Cuối ca bị lệch két tiền mặt (thừa hoặc thiếu) thì xử lý thế nào?
1. Kiểm tra lại cột **Lý thuyết hệ thống** và mở **Bảng kê 100% hóa đơn tiền mặt trong ca** ngay trên trang `/shifts`.
2. Đối chiếu các hóa đơn có **Tiền thối** lớn hoặc đơn *Thanh toán kết hợp (Split Payment)* xem thu ngân có thu nhầm tiền mặt/chuyển khoản không.
3. Kiểm tra lại có khoản **mua đá viên, sữa tươi, ship hàng** nào quên lập phiếu **Chi lẻ trong ca** không.
4. Nếu vẫn còn lệch, đếm lại số tờ mệnh giá (`500k → 1k`), **ghi trung thực lý do giải trình** khi đóng ca (tuyệt đối không sửa tay hóa đơn). Chủ quán xem lại nguyên nhân qua **Lịch sử Ca & Z-Report** và **Sổ cái Tiền mặt** (`/orders`).

### 3. Khách thanh toán nhầm hoặc muốn hủy/hoàn tiền sau khi đã in hóa đơn?
- Thu ngân **không** tự xóa hóa đơn đã thanh toán (hệ thống bảo vệ dữ liệu tài chính bất biến).
- Hãy nhờ **Quản lý ca / Chủ quán** vào **Hóa đơn & Sổ cái Tiền mặt** (`/orders`) → mở **Chi tiết** hóa đơn → nhấn **Hoàn tiền hóa đơn**, nhập rõ lý do và chọn có tích **Hoàn lại nguyên liệu đã trừ vào kho** hay không. Hệ thống tự động tạo bút toán đảo trên Sổ cái Tiền mặt / Sổ quỹ và điều chỉnh lại điểm khách hàng CRM.

### 4. Món vừa hết nguyên liệu đột ngột, làm sao chặn khách và thu ngân gọi nhầm?
- **Barista** trên màn hình `/kds` nhấn ngay nút đỏ **Báo hết món (86)** → gạt món đó sang **`Tạm hết`**. Toàn bộ máy POS và trang QR Order của khách sẽ tự khóa/ẩn món đó tức thì qua SSE. Khi có nguyên liệu lại, gạt về **`Đang bán`**.

### 5. Nhân viên quên mật khẩu hoặc quên mã PIN?
- Nhân viên liên hệ **Chủ quán** (hoặc **Quản lý** với tài khoản thu ngân/pha chế).
- Vào **Nhân sự & Tài khoản** (`/users`) → tìm nhân viên → chọn **Đặt lại mật khẩu** hoặc **Đặt lại mã PIN**. *(Không dùng chung mã PIN giữa hai nhân viên để đảm bảo bảng chấm công và biên bản bàn giao ca chính xác).*

### 6. Lỡ làm hỏng hoặc mất máy chủ, khôi phục dữ liệu từ bản sao lưu như thế nào?
- **Với SQLite** (file `.db` đã tải về từ `/settings` và đã kiểm tra `Verify OK`):
  1. Dừng dịch vụ Backend.
  2. Sao lưu lại file DB cũ hiện tại (nếu có) và xóa các file tạm `dashboard.db-wal`, `dashboard.db-shm` cũ.
  3. Chép file `backup-sqlite-*.db` vào đúng đường dẫn `DATABASE_URL` (VD: `backend/data/dashboard.db`).
  4. Khởi động lại Backend và kiểm tra đăng nhập + số liệu ca gần nhất.
- **Với PostgreSQL** (file `.sql`): chạy `psql "$DATABASE_URL" < backup-postgres-*.sql` trên database mới sạch rồi khởi động lại Backend.
- Tham khảo chi tiết hướng dẫn backup cron hàng đêm tại [docs/DEPLOYMENT_GUIDE.md](DEPLOYMENT_GUIDE.md).

### 7. Tại sao tồn kho bị hiện số âm màu đỏ (`Tồn kho âm`)?
- Hệ thống cố ý **không chặn bán hàng** khi tồn kho lý thuyết về `≤ 0` (để không làm khách chờ tại quầy nếu nhân viên quên nhập phiếu PO).
- Quản lý chỉ cần vào **Kho & Giá vốn WAC** (`/inventory`): kiểm tra lại có **Phiếu Nhập hàng (PO)** nào đang ở trạng thái nháp chưa bấm *Xác nhận nhập kho* không, hoặc thực hiện 1 phiếu **Kiểm kho (Stocktake)** để cân bằng lại tồn thực tế.

### 8. Khách quét mã QR trên bàn nhưng điện thoại báo không truy cập được trang?
1. Kiểm tra điện thoại khách đã kết nối đúng **Wi-Fi nội bộ của quán** chưa.
2. Kiểm tra link nhúng trong thẻ QR in trên bàn có dùng nhầm `localhost` / `127.0.0.1` hay không — nếu có, hãy truy cập trang `/tables` bằng **IP LAN tĩnh của máy chủ** (VD: `http://192.168.1.50:5173/tables`) hoặc domain HTTPS của quán rồi in lại thẻ QR.
3. Nếu bàn hiển thị `404`, kiểm tra xem bàn đó có vừa bị **Đổi mã QR mới** hoặc tạm ngưng hoạt động trong `/tables` hay không.
