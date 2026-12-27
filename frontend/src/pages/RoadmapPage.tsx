import { Link, useParams } from 'react-router-dom';
import { ArrowLeft, CalendarClock, CheckCircle2 } from 'lucide-react';

interface RoadmapSpec {
  phase: string;
  title: string;
  description: string;
  highlights: string[];
}

const ROADMAP_SPECS: Record<string, RoadmapSpec> = {
  pos: {
    phase: 'Phase 1',
    title: 'Bán hàng tại quầy (POS), VietQR & Lưu vết Tiền mặt',
    description:
      'Màn hình POS cảm ứng tối ưu cho thu ngân với số hóa đơn tuần tự, thanh toán đa phương thức, sinh mã VietQR động và lưu vết chi tiết từng hóa đơn tiền mặt trong cash_ledger.',
    highlights: [
      'Kênh Tại quán, Mang về, Giao hàng (GrabFood / ShopeeFood)',
      'Thanh toán Tiền mặt (khách đưa / tiền thối), VietQR động, Thẻ & Split Payment',
      'Lưu vết bất biến cash_ledger gắn invoice_number & running_balance',
      'In hóa đơn nhiệt chuẩn khổ 80mm / 58mm theo cấu hình quán',
    ],
  },
  menu: {
    phase: 'Phase 1',
    title: 'Thực đơn, Biến thể Size & Topping',
    description:
      'Quản lý danh mục, món nước, biến thể S/M/L, mức đường/đá, topping cộng thêm và trạng thái còn bán / tạm hết.',
    highlights: [
      'Quản lý SKU, giá bán VNĐ nguyên & trạng thái món',
      'Chuẩn bị sẵn cột unit_cost_snapshot cho Phase 3 (WAC / BOM)',
    ],
  },
  tables: {
    phase: 'Phase 1',
    title: 'Khu vực & Sơ đồ Bàn',
    description:
      'Sơ đồ bàn trực quan theo tầng/khu vực với trạng thái Trống, Đang phục vụ, Chờ thanh toán và Đặt trước.',
    highlights: [
      'Chuyển bàn, ghép bàn và tách hóa đơn linh hoạt',
      'Đồng bộ trạng thái bàn trong cùng transaction với hóa đơn',
    ],
  },
  kds: {
    phase: 'Phase 2',
    title: 'Màn hình Quầy Pha chế Realtime (Barista KDS)',
    description:
      'Nhận đơn từ POS tức thời qua Server-Sent Events (SSE), kèm âm thanh thông báo và cảnh báo màu theo thời gian chờ.',
    highlights: [
      'Luồng trạng thái: Chờ pha → Đang pha → Sẵn sàng → Đã giao',
      'Báo hết món nhanh (86 item) đồng bộ ngược sang POS',
    ],
  },
  shifts: {
    phase: 'Phase 2',
    title: 'Quản lý Ca, Kiểm đếm Mệnh giá & Bàn giao Ca',
    description:
      'Mở ca kế thừa tiền lẻ, bảng kê 100% hóa đơn tiền mặt trong ca, nhập số tờ từng mệnh giá VNĐ (500k → 1k) và xác nhận 2 bên bằng mã PIN.',
    highlights: [
      'Đối soát tự động công thức tiền mặt lý thuyết trong két',
      'Phân bổ tiền nộp chủ & tiền giữ lại đầu két cho ca sau',
      'In biên bản bàn giao ca Z-Report khổ 80mm / xuất PDF',
    ],
  },
  inventory: {
    phase: 'Phase 3',
    title: 'Kho Nguyên liệu & Giá vốn WAC / BOM Snapshot',
    description:
      'Tự động quy đổi đơn vị nhập/pha chế, tính giá vốn bình quân gia quyền (WAC) khi nhập kho và trừ kho theo công thức định mức (Recipe/BOM).',
    highlights: [
      'Snapshot giá vốn cố định trên từng dòng hóa đơn khi bán',
      'Phiếu xuất hủy/hao hụt & kiểm kho định kỳ tính thất thoát',
      'Cảnh báo nguyên liệu dưới ngưỡng tồn kho tối thiểu',
    ],
  },
  suppliers: {
    phase: 'Phase 3',
    title: 'Nhà cung cấp & Quản lý Công nợ',
    description:
      'Quản lý hồ sơ NCC, bảng giá nguyên liệu theo NCC, phiếu nhập hàng theo lô/hạn dùng và thanh toán công nợ (kèm VietQR trả nợ NCC).',
    highlights: [
      'Theo dõi chưa thanh toán / trả một phần / đã thanh toán / quá hạn',
      'Tự động đồng bộ chi trả công nợ sang sổ quỹ dòng tiền',
    ],
  },
  crm: {
    phase: 'Phase 4',
    title: 'Khách hàng (CRM), Tích điểm & Khuyến mãi',
    description:
      'Tìm khách theo SĐT ngay trên POS, hạng thành viên, tích/đổi điểm, mã Voucher, Happy Hour và Combo tiết kiệm.',
    highlights: [
      'Theo dõi lịch sử giao dịch điểm và món khách hay gọi',
      'Hạch toán rõ chiết khấu sang báo cáo doanh thu thuần',
    ],
  },
  finance: {
    phase: 'Phase 5',
    title: 'Sổ quỹ Đa tài khoản, Chi phí & Báo cáo P&L',
    description:
      'Tách bạch 2 bức tranh tài chính: dòng tiền thực tế (Cash Flow) trên các tài khoản quỹ và báo cáo Lãi/Lỗ chuẩn quản trị (P&L) kèm điểm hòa vốn.',
    highlights: [
      'Quỹ két quầy, Quỹ tiền mặt tổng, Ngân hàng & Ví/Sàn giao hàng',
      'Phân loại Định phí / Biến phí & chi phí lặp lại định kỳ',
      'Menu Engineering & xuất CSV / in PDF báo cáo',
    ],
  },
};

export function RoadmapPage() {
  const { section = 'pos' } = useParams();
  const spec = ROADMAP_SPECS[section] ?? ROADMAP_SPECS.pos;

  return (
    <div className="mx-auto max-w-2xl">
      <div className="rounded-3xl border border-cream-200 bg-white p-8 shadow-xs">
        <div className="flex items-center justify-between gap-3">
          <span className="inline-flex items-center gap-1.5 rounded-full bg-roast-100 px-3 py-1 text-xs font-bold text-roast-800 ring-1 ring-roast-300/70">
            <CalendarClock className="h-3.5 w-3.5" />
            Lộ trình · {spec.phase}
          </span>
          <span className="rounded-full bg-cream-100 px-2.5 py-1 text-[11px] font-semibold text-espresso-600">
            Chưa triển khai ở Phase 0
          </span>
        </div>

        <h2 className="mt-4 text-2xl font-bold text-espresso-950">{spec.title}</h2>
        <p className="mt-2 text-sm leading-relaxed text-espresso-600">
          {spec.description}
        </p>

        <div className="mt-6 rounded-2xl bg-cream-50 p-5 ring-1 ring-cream-200">
          <p className="mb-3 text-xs font-bold tracking-wider text-espresso-700 uppercase">
            Hạng mục dự kiến trong {spec.phase}
          </p>
          <ul className="space-y-2.5">
            {spec.highlights.map((item) => (
              <li key={item} className="flex items-start gap-2.5 text-sm text-espresso-800">
                <CheckCircle2 className="mt-0.5 h-4 w-4 shrink-0 text-roast-600" />
                <span>{item}</span>
              </li>
            ))}
          </ul>
        </div>

        <div className="mt-6 flex flex-wrap items-center justify-between gap-3">
          <p className="text-xs text-espresso-500">
            Xem chi tiết tại <code className="rounded bg-cream-100 px-1.5 py-0.5">docs/CAFE_MANAGEMENT_PLAN.md</code>
          </p>
          <Link
            to="/"
            className="inline-flex items-center gap-2 rounded-xl bg-espresso-900 px-4 py-2.5 text-sm font-semibold text-cream-50 transition hover:bg-espresso-800"
          >
            <ArrowLeft className="h-4 w-4" />
            Về Tổng quan
          </Link>
        </div>
      </div>
    </div>
  );
}
