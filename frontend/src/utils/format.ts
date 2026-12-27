import type {
  CashLedgerEntryType,
  CashMovementType,
  CostType,
  CustomerTier,
  EmploymentType,
  FundSource,
  FundTxCategory,
  FundTxType,
  InventoryTxType,
  KitchenStatus,
  LoyaltyTxType,
  MenuQuadrant,
  OrderChannel,
  OrderStatus,
  PaymentMethod,
  PoPaymentStatus,
  PoStatus,
  ProductStatus,
  PromoType,
  TableStatus,
  UserRole,
  WorkShiftName,
} from '../types';

export const DEFAULT_TIMEZONE = 'Asia/Ho_Chi_Minh';

const vndFormatter = new Intl.NumberFormat('vi-VN', {
  style: 'currency',
  currency: 'VND',
  maximumFractionDigits: 0,
});

export function formatVnd(amount: number): string {
  return vndFormatter.format(Math.round(amount));
}

export function formatDateTimeVN(
  iso: string | Date,
  timeZone: string = DEFAULT_TIMEZONE,
): string {
  const date = typeof iso === 'string' ? new Date(iso) : iso;
  if (Number.isNaN(date.getTime())) return '—';
  return new Intl.DateTimeFormat('vi-VN', {
    day: '2-digit',
    month: '2-digit',
    year: 'numeric',
    hour: '2-digit',
    minute: '2-digit',
    second: '2-digit',
    hour12: false,
    timeZone,
  }).format(date);
}

export function formatTimeVN(
  iso: string | Date,
  timeZone: string = DEFAULT_TIMEZONE,
): string {
  const date = typeof iso === 'string' ? new Date(iso) : iso;
  if (Number.isNaN(date.getTime())) return '—';
  return new Intl.DateTimeFormat('vi-VN', {
    hour: '2-digit',
    minute: '2-digit',
    second: '2-digit',
    hour12: false,
    timeZone,
  }).format(date);
}

export function formatDateVN(
  iso: string | Date,
  timeZone: string = DEFAULT_TIMEZONE,
): string {
  const date = typeof iso === 'string' ? new Date(iso) : iso;
  if (Number.isNaN(date.getTime())) return '—';
  return new Intl.DateTimeFormat('vi-VN', {
    day: '2-digit',
    month: '2-digit',
    year: 'numeric',
    timeZone,
  }).format(date);
}

export function formatElapsedMinutes(iso: string): string {
  const start = new Date(iso).getTime();
  if (Number.isNaN(start)) return '';
  const mins = Math.max(0, Math.floor((Date.now() - start) / 60_000));
  if (mins < 60) return `${mins} phút`;
  const hours = Math.floor(mins / 60);
  const rem = mins % 60;
  return `${hours}g${rem > 0 ? ` ${rem}p` : ''}`;
}

export function getSuggestedCashAmounts(due: number): number[] {
  if (due <= 0) return [0];
  const candidates = new Set<number>([due]);
  const steps = [10_000, 20_000, 50_000, 100_000, 200_000, 500_000];
  for (const step of steps) {
    const rounded = Math.ceil(due / step) * step;
    if (rounded >= due) candidates.add(rounded);
  }
  for (const fixed of [50_000, 100_000, 200_000, 500_000, 1_000_000]) {
    if (fixed >= due) candidates.add(fixed);
  }
  return Array.from(candidates).sort((a, b) => a - b).slice(0, 6);
}

export function todayDateInputValue(): string {
  const now = new Date();
  const offsetMs = 7 * 60 * 60 * 1000;
  const vn = new Date(now.getTime() + offsetMs);
  return vn.toISOString().slice(0, 10);
}

export const ROLE_META: Record<
  UserRole,
  {
    label: string;
    shortLabel: string;
    description: string;
    badgeClass: string;
    avatarClass: string;
  }
> = {
  admin: {
    label: 'Chủ quán (Admin)',
    shortLabel: 'Chủ quán',
    description: 'Toàn quyền cấu hình quán, VietQR, thực đơn, nhân sự, tài chính và nhật ký hệ thống.',
    badgeClass: 'bg-roast-100 text-roast-800 ring-1 ring-roast-300/70',
    avatarClass: 'bg-roast-600 text-white',
  },
  manager: {
    label: 'Quản lý ca (Manager)',
    shortLabel: 'Quản lý ca',
    description: 'Điều hành POS, bàn, thực đơn, hoàn tiền hóa đơn, nhân sự ca và xem báo cáo doanh thu.',
    badgeClass: 'bg-sky-50 text-sky-800 ring-1 ring-sky-200',
    avatarClass: 'bg-sky-700 text-white',
  },
  cashier: {
    label: 'Thu ngân / Phục vụ',
    shortLabel: 'Thu ngân',
    description: 'Bán hàng tại quầy POS, thu tiền mặt/VietQR, in hóa đơn và theo dõi sổ tiền mặt.',
    badgeClass: 'bg-emerald-50 text-emerald-800 ring-1 ring-emerald-200',
    avatarClass: 'bg-emerald-700 text-white',
  },
  barista: {
    label: 'Pha chế (Barista)',
    shortLabel: 'Pha chế',
    description: 'Theo dõi đơn hàng, bật/tắt nhanh món tạm hết (86 item) và sẵn sàng kết nối quầy KDS.',
    badgeClass: 'bg-violet-50 text-violet-800 ring-1 ring-violet-200',
    avatarClass: 'bg-violet-700 text-white',
  },
};

export function roleLabel(role: UserRole): string {
  return ROLE_META[role]?.label ?? role;
}

export function roleShortLabel(role: UserRole): string {
  return ROLE_META[role]?.shortLabel ?? role;
}

export function getInitials(fullName: string): string {
  const parts = fullName.trim().split(/\s+/).filter(Boolean);
  if (parts.length === 0) return '?';
  if (parts.length === 1) return parts[0].slice(0, 2).toUpperCase();
  return (parts[0][0] + parts[parts.length - 1][0]).toUpperCase();
}

export const AUDIT_ACTION_LABELS: Record<string, { label: string; color: string }> = {
  'auth.login': { label: 'Đăng nhập mật khẩu', color: 'bg-emerald-50 text-emerald-700 ring-emerald-200' },
  'auth.pin_login': { label: 'Đăng nhập mã PIN', color: 'bg-teal-50 text-teal-700 ring-teal-200' },
  'user.create': { label: 'Tạo tài khoản', color: 'bg-sky-50 text-sky-700 ring-sky-200' },
  'user.update': { label: 'Cập nhật nhân sự', color: 'bg-amber-50 text-amber-800 ring-amber-200' },
  'user.status': { label: 'Khóa / Mở tài khoản', color: 'bg-orange-50 text-orange-800 ring-orange-200' },
  'user.password': { label: 'Đặt lại mật khẩu', color: 'bg-rose-50 text-rose-700 ring-rose-200' },
  'user.pin': { label: 'Cập nhật mã PIN', color: 'bg-violet-50 text-violet-700 ring-violet-200' },
  'settings.update': { label: 'Cập nhật cài đặt quán', color: 'bg-roast-100 text-roast-800 ring-roast-300' },
  'system.seed': { label: 'Khởi tạo dữ liệu mẫu', color: 'bg-slate-100 text-slate-700 ring-slate-200' },
  'category.create': { label: 'Thêm danh mục', color: 'bg-sky-50 text-sky-700 ring-sky-200' },
  'category.update': { label: 'Sửa danh mục', color: 'bg-amber-50 text-amber-800 ring-amber-200' },
  'category.delete': { label: 'Xóa danh mục', color: 'bg-rose-50 text-rose-700 ring-rose-200' },
  'product.create': { label: 'Thêm món', color: 'bg-sky-50 text-sky-700 ring-sky-200' },
  'product.update': { label: 'Cập nhật món', color: 'bg-amber-50 text-amber-800 ring-amber-200' },
  'product.status': { label: 'Đổi trạng thái món', color: 'bg-orange-50 text-orange-800 ring-orange-200' },
  'modifier_group.create': { label: 'Thêm nhóm tùy chọn', color: 'bg-sky-50 text-sky-700 ring-sky-200' },
  'modifier_group.update': { label: 'Sửa nhóm tùy chọn', color: 'bg-amber-50 text-amber-800 ring-amber-200' },
  'modifier_group.delete': { label: 'Xóa nhóm tùy chọn', color: 'bg-rose-50 text-rose-700 ring-rose-200' },
  'zone.create': { label: 'Thêm khu vực', color: 'bg-sky-50 text-sky-700 ring-sky-200' },
  'zone.update': { label: 'Sửa khu vực', color: 'bg-amber-50 text-amber-800 ring-amber-200' },
  'zone.delete': { label: 'Xóa khu vực', color: 'bg-rose-50 text-rose-700 ring-rose-200' },
  'table.create': { label: 'Thêm bàn', color: 'bg-sky-50 text-sky-700 ring-sky-200' },
  'table.update': { label: 'Sửa bàn', color: 'bg-amber-50 text-amber-800 ring-amber-200' },
  'table.transfer': { label: 'Chuyển bàn', color: 'bg-indigo-50 text-indigo-700 ring-indigo-200' },
  'table.merge': { label: 'Ghép bàn', color: 'bg-indigo-50 text-indigo-700 ring-indigo-200' },
  'order.create': { label: 'Mở đơn tại bàn', color: 'bg-sky-50 text-sky-700 ring-sky-200' },
  'order.create_and_pay': { label: 'Bán & thanh toán nhanh', color: 'bg-emerald-50 text-emerald-700 ring-emerald-200' },
  'order.pay': { label: 'Thanh toán hóa đơn', color: 'bg-emerald-50 text-emerald-700 ring-emerald-200' },
  'order.split': { label: 'Tách đơn', color: 'bg-violet-50 text-violet-700 ring-violet-200' },
  'order.cancel': { label: 'Hủy đơn nháp', color: 'bg-orange-50 text-orange-800 ring-orange-200' },
  'order.refund': { label: 'Hoàn tiền hóa đơn', color: 'bg-rose-50 text-rose-700 ring-rose-200' },
  'shift.open': { label: 'Mở ca làm việc', color: 'bg-emerald-50 text-emerald-700 ring-emerald-200' },
  'shift.cash_movement': { label: 'Thu/Chi lẻ & Nộp giữa ca', color: 'bg-amber-50 text-amber-800 ring-amber-200' },
  'shift.close': { label: 'Chốt & bàn giao ca', color: 'bg-indigo-50 text-indigo-700 ring-indigo-200' },
  'supplier.create': { label: 'Thêm nhà cung cấp', color: 'bg-sky-50 text-sky-700 ring-sky-200' },
  'supplier.update': { label: 'Cập nhật NCC', color: 'bg-amber-50 text-amber-800 ring-amber-200' },
  'supplier.ingredients_update': { label: 'Cập nhật bảng giá NCC', color: 'bg-teal-50 text-teal-700 ring-teal-200' },
  'purchase_order.create': { label: 'Lập phiếu nhập hàng', color: 'bg-sky-50 text-sky-700 ring-sky-200' },
  'purchase_order.receive': { label: 'Xác nhận nhập kho (WAC)', color: 'bg-emerald-50 text-emerald-700 ring-emerald-200' },
  'purchase_order.cancel': { label: 'Hủy phiếu nhập nháp', color: 'bg-slate-100 text-slate-600 ring-slate-200' },
  'supplier_payment.create': { label: 'Thanh toán công nợ NCC', color: 'bg-indigo-50 text-indigo-700 ring-indigo-200' },
  'ingredient.create': { label: 'Thêm nguyên liệu', color: 'bg-sky-50 text-sky-700 ring-sky-200' },
  'ingredient.update': { label: 'Sửa nguyên liệu', color: 'bg-amber-50 text-amber-800 ring-amber-200' },
  'inventory.waste': { label: 'Xuất hủy / hao hụt kho', color: 'bg-rose-50 text-rose-700 ring-rose-200' },
  'stocktake.create': { label: 'Kiểm kho định kỳ', color: 'bg-violet-50 text-violet-700 ring-violet-200' },
  'recipe.update': { label: 'Cập nhật công thức BOM', color: 'bg-roast-100 text-roast-800 ring-roast-300' },
  'customer.create': { label: 'Thêm khách hàng', color: 'bg-sky-50 text-sky-700 ring-sky-200' },
  'customer.update': { label: 'Cập nhật khách hàng', color: 'bg-amber-50 text-amber-800 ring-amber-200' },
  'customer.adjust_points': { label: 'Điều chỉnh điểm khách', color: 'bg-violet-50 text-violet-700 ring-violet-200' },
  'promotion.create': { label: 'Tạo khuyến mãi', color: 'bg-emerald-50 text-emerald-700 ring-emerald-200' },
  'promotion.update': { label: 'Sửa khuyến mãi', color: 'bg-amber-50 text-amber-800 ring-amber-200' },
  'promotion.delete': { label: 'Xóa khuyến mãi', color: 'bg-rose-50 text-rose-700 ring-rose-200' },
  'promotion.deactivate': { label: 'Ngừng kích hoạt KM', color: 'bg-orange-50 text-orange-800 ring-orange-200' },
  'finance.fund_transfer': { label: 'Chuyển quỹ nội bộ', color: 'bg-indigo-50 text-indigo-700 ring-indigo-200' },
  'finance.manual_transaction': { label: 'Thu/Chi sổ quỹ thủ công', color: 'bg-amber-50 text-amber-800 ring-amber-200' },
  'expense_category.create': { label: 'Thêm danh mục chi phí', color: 'bg-sky-50 text-sky-700 ring-sky-200' },
  'expense.create': { label: 'Tạo phiếu chi phí', color: 'bg-rose-50 text-rose-700 ring-rose-200' },
  'expense.update': { label: 'Cập nhật phiếu chi phí', color: 'bg-amber-50 text-amber-800 ring-amber-200' },
  'expense.delete': { label: 'Xóa phiếu chi phí', color: 'bg-slate-100 text-slate-700 ring-slate-200' },
  'hr.staff_profile_update': { label: 'Cập nhật hồ sơ lương', color: 'bg-sky-50 text-sky-700 ring-sky-200' },
  'hr.schedule_create': { label: 'Tạo lịch phân ca', color: 'bg-emerald-50 text-emerald-700 ring-emerald-200' },
  'hr.schedule_delete': { label: 'Xóa lịch phân ca', color: 'bg-slate-100 text-slate-700 ring-slate-200' },
  'hr.clock_in': { label: 'Chấm công vào ca', color: 'bg-emerald-50 text-emerald-700 ring-emerald-200' },
  'hr.clock_out': { label: 'Chấm công ra ca', color: 'bg-indigo-50 text-indigo-700 ring-indigo-200' },
};

export const ENTITY_TYPE_LABELS: Record<string, string> = {
  user: 'Nhân sự',
  store_settings: 'Cài đặt quán',
  system: 'Hệ thống',
  category: 'Danh mục',
  product: 'Món uống',
  modifier_group: 'Nhóm tùy chọn',
  zone: 'Khu vực',
  cafe_table: 'Bàn',
  order: 'Đơn hàng',
  shift: 'Ca làm việc',
  cash_movement: 'Phiếu thu/chi lẻ',
  supplier: 'Nhà cung cấp',
  purchase_order: 'Phiếu nhập hàng',
  ingredient: 'Nguyên liệu',
  stocktake: 'Phiếu kiểm kho',
  customer: 'Khách hàng',
  promotion: 'Khuyến mãi',
  fund_account: 'Tài khoản quỹ',
  financial_transaction: 'Giao dịch sổ quỹ',
  expense_category: 'Danh mục chi phí',
  expense: 'Chi phí vận hành',
  staff_profile: 'Hồ sơ lương',
  work_schedule: 'Lịch phân ca',
  attendance: 'Chấm công',
};

export const CUSTOMER_TIER_META: Record<
  CustomerTier,
  { label: string; badgeClass: string; chipClass: string }
> = {
  member: {
    label: 'Thành viên',
    badgeClass: 'bg-slate-100 text-slate-700 ring-1 ring-slate-200',
    chipClass: 'bg-slate-100 text-slate-700',
  },
  silver: {
    label: 'Hạng Bạc',
    badgeClass: 'bg-sky-50 text-sky-800 ring-1 ring-sky-200',
    chipClass: 'bg-sky-100 text-sky-800',
  },
  gold: {
    label: 'Hạng Vàng',
    badgeClass: 'bg-amber-100 text-amber-900 ring-1 ring-amber-300',
    chipClass: 'bg-amber-200 text-amber-950',
  },
};

export const LOYALTY_TX_TYPE_META: Record<
  LoyaltyTxType,
  { label: string; badgeClass: string }
> = {
  earn: { label: 'Tích điểm', badgeClass: 'bg-emerald-50 text-emerald-700 ring-1 ring-emerald-200' },
  redeem: { label: 'Đổi điểm', badgeClass: 'bg-sky-50 text-sky-700 ring-1 ring-sky-200' },
  refund_restore: { label: 'Hoàn điểm đã đổi', badgeClass: 'bg-teal-50 text-teal-700 ring-1 ring-teal-200' },
  refund_clawback: { label: 'Thu hồi điểm tích', badgeClass: 'bg-rose-50 text-rose-700 ring-1 ring-rose-200' },
  manual_adjust: { label: 'Điều chỉnh tay', badgeClass: 'bg-violet-50 text-violet-700 ring-1 ring-violet-200' },
};

export const PROMO_TYPE_META: Record<
  PromoType,
  { label: string; badgeClass: string }
> = {
  voucher: { label: 'Voucher', badgeClass: 'bg-roast-100 text-roast-800 ring-1 ring-roast-300' },
  happy_hour: { label: 'Happy Hour', badgeClass: 'bg-amber-50 text-amber-800 ring-1 ring-amber-200' },
  combo: { label: 'Combo', badgeClass: 'bg-emerald-50 text-emerald-700 ring-1 ring-emerald-200' },
};

export const PO_STATUS_META: Record<PoStatus, { label: string; badgeClass: string }> = {
  draft: { label: 'Nháp', badgeClass: 'bg-slate-100 text-slate-700 ring-1 ring-slate-200' },
  received: { label: 'Đã nhập kho', badgeClass: 'bg-emerald-50 text-emerald-700 ring-1 ring-emerald-200' },
  cancelled: { label: 'Đã hủy', badgeClass: 'bg-rose-50 text-rose-700 ring-1 ring-rose-200' },
};

export const PO_PAYMENT_STATUS_META: Record<PoPaymentStatus, { label: string; badgeClass: string }> = {
  unpaid: { label: 'Chưa trả', badgeClass: 'bg-rose-50 text-rose-700 ring-1 ring-rose-200' },
  partial: { label: 'Trả 1 phần', badgeClass: 'bg-amber-50 text-amber-800 ring-1 ring-amber-200' },
  paid: { label: 'Đã trả đủ', badgeClass: 'bg-emerald-50 text-emerald-700 ring-1 ring-emerald-200' },
};

export const INV_TX_TYPE_META: Record<InventoryTxType, { label: string; badgeClass: string }> = {
  purchase_in: { label: 'Nhập kho (PO)', badgeClass: 'bg-emerald-50 text-emerald-700 ring-1 ring-emerald-200' },
  sale_deduct: { label: 'Trừ bán hàng', badgeClass: 'bg-sky-50 text-sky-700 ring-1 ring-sky-200' },
  refund_restore: { label: 'Hoàn kho HĐ', badgeClass: 'bg-teal-50 text-teal-700 ring-1 ring-teal-200' },
  waste_out: { label: 'Xuất hủy / hao hụt', badgeClass: 'bg-rose-50 text-rose-700 ring-1 ring-rose-200' },
  stocktake_adjust: { label: 'Điều chỉnh kiểm kho', badgeClass: 'bg-violet-50 text-violet-700 ring-1 ring-violet-200' },
  manual_adjust: { label: 'Điều chỉnh tay', badgeClass: 'bg-amber-50 text-amber-800 ring-1 ring-amber-200' },
};

export const FUND_SOURCE_LABELS: Record<FundSource, string> = {
  cash_drawer: 'Két tiền mặt tại quầy',
  main_cash: 'Quỹ tiền mặt tổng (Chủ quán)',
  bank_account: 'Tài khoản ngân hàng',
};

export function formatQty(qty: number): string {
  return new Intl.NumberFormat('vi-VN', { maximumFractionDigits: 3 }).format(qty);
}

export function formatWac(wac: number): string {
  return new Intl.NumberFormat('vi-VN', {
    minimumFractionDigits: wac > 0 && wac < 100 ? 1 : 0,
    maximumFractionDigits: 2,
  }).format(wac);
}

export const VND_DENOMINATIONS = [
  500_000, 200_000, 100_000, 50_000, 20_000, 10_000, 5_000, 2_000, 1_000,
] as const;

export const KITCHEN_STATUS_META: Record<
  KitchenStatus,
  { label: string; badgeClass: string; buttonClass: string }
> = {
  pending: {
    label: 'Chờ pha',
    badgeClass: 'bg-amber-100 text-amber-900 ring-1 ring-amber-300',
    buttonClass: 'bg-amber-500 text-white hover:bg-amber-600',
  },
  preparing: {
    label: 'Đang pha',
    badgeClass: 'bg-sky-100 text-sky-900 ring-1 ring-sky-300',
    buttonClass: 'bg-sky-600 text-white hover:bg-sky-700',
  },
  ready: {
    label: 'Sẵn sàng',
    badgeClass: 'bg-emerald-100 text-emerald-900 ring-1 ring-emerald-300',
    buttonClass: 'bg-emerald-600 text-white hover:bg-emerald-700',
  },
  served: {
    label: 'Đã giao',
    badgeClass: 'bg-slate-100 text-slate-600 ring-1 ring-slate-200',
    buttonClass: 'bg-slate-700 text-white hover:bg-slate-800',
  },
};

export const MOVEMENT_TYPE_META: Record<
  CashMovementType,
  { label: string; shortLabel: string; badgeClass: string; sign: string }
> = {
  cash_in: {
    label: 'Thu lẻ vào két',
    shortLabel: 'Thu lẻ',
    badgeClass: 'bg-emerald-50 text-emerald-700 ring-1 ring-emerald-200',
    sign: '+',
  },
  cash_out: {
    label: 'Chi lẻ trong ca',
    shortLabel: 'Chi lẻ',
    badgeClass: 'bg-rose-50 text-rose-700 ring-1 ring-rose-200',
    sign: '-',
  },
  cash_drop: {
    label: 'Nộp tiền giữa ca (Cash Drop)',
    shortLabel: 'Nộp giữa ca',
    badgeClass: 'bg-indigo-50 text-indigo-700 ring-1 ring-indigo-200',
    sign: '-',
  },
};

export function formatElapsedClock(totalSeconds: number): string {
  const safe = Math.max(0, Math.floor(totalSeconds));
  const hours = Math.floor(safe / 3600);
  const mins = Math.floor((safe % 3600) / 60);
  const secs = safe % 60;
  const pad = (n: number) => String(n).padStart(2, '0');
  if (hours > 0) {
    return `${hours}:${pad(mins)}:${pad(secs)}`;
  }
  return `${pad(mins)}:${pad(secs)}`;
}

export const PRODUCT_STATUS_META: Record<ProductStatus, { label: string; badgeClass: string }> = {
  available: { label: 'Đang bán', badgeClass: 'bg-emerald-50 text-emerald-700 ring-1 ring-emerald-200' },
  out_of_stock: { label: 'Tạm hết', badgeClass: 'bg-amber-50 text-amber-800 ring-1 ring-amber-200' },
  inactive: { label: 'Ngừng bán', badgeClass: 'bg-slate-100 text-slate-600 ring-1 ring-slate-200' },
};

export const TABLE_STATUS_META: Record<
  TableStatus,
  { label: string; cardClass: string; badgeClass: string; dotClass: string }
> = {
  available: {
    label: 'Trống',
    cardClass: 'border-cream-200 bg-white hover:border-emerald-300',
    badgeClass: 'bg-emerald-50 text-emerald-700 ring-1 ring-emerald-200',
    dotClass: 'bg-emerald-500',
  },
  occupied: {
    label: 'Đang phục vụ',
    cardClass: 'border-roast-300 bg-roast-50/70 hover:border-roast-400',
    badgeClass: 'bg-roast-100 text-roast-800 ring-1 ring-roast-300',
    dotClass: 'bg-roast-500',
  },
  waiting_payment: {
    label: 'Chờ thanh toán',
    cardClass: 'border-sky-300 bg-sky-50/70 hover:border-sky-400',
    badgeClass: 'bg-sky-100 text-sky-800 ring-1 ring-sky-200',
    dotClass: 'bg-sky-500',
  },
  reserved: {
    label: 'Đặt trước',
    cardClass: 'border-violet-300 bg-violet-50/70 hover:border-violet-400',
    badgeClass: 'bg-violet-100 text-violet-800 ring-1 ring-violet-200',
    dotClass: 'bg-violet-500',
  },
};

export const CHANNEL_META: Record<OrderChannel, { label: string; badgeClass: string }> = {
  dine_in: { label: 'Tại bàn', badgeClass: 'bg-roast-50 text-roast-800 ring-1 ring-roast-200' },
  take_away: { label: 'Mang về', badgeClass: 'bg-emerald-50 text-emerald-700 ring-1 ring-emerald-200' },
  delivery: { label: 'Giao hàng', badgeClass: 'bg-sky-50 text-sky-700 ring-1 ring-sky-200' },
};

export const ORDER_STATUS_META: Record<OrderStatus, { label: string; badgeClass: string }> = {
  open: { label: 'Đang mở', badgeClass: 'bg-amber-50 text-amber-800 ring-1 ring-amber-200' },
  paid: { label: 'Đã thanh toán', badgeClass: 'bg-emerald-50 text-emerald-700 ring-1 ring-emerald-200' },
  cancelled: { label: 'Đã hủy', badgeClass: 'bg-slate-100 text-slate-600 ring-1 ring-slate-200' },
  refunded: { label: 'Đã hoàn tiền', badgeClass: 'bg-rose-50 text-rose-700 ring-1 ring-rose-200' },
};

export const PAYMENT_METHOD_META: Record<PaymentMethod, { label: string; shortLabel: string; color: string }> = {
  cash: { label: 'Tiền mặt', shortLabel: 'TM', color: '#b45309' },
  bank_transfer: { label: 'Chuyển khoản (VietQR)', shortLabel: 'VietQR', color: '#0284c7' },
  card: { label: 'Thẻ ngân hàng', shortLabel: 'Thẻ', color: '#7c3aed' },
  ewallet: { label: 'Ví điện tử', shortLabel: 'Ví', color: '#059669' },
};

export const LEDGER_ENTRY_META: Record<CashLedgerEntryType, { label: string; badgeClass: string }> = {
  sale_cash: { label: 'Thu tiền mặt', badgeClass: 'bg-emerald-50 text-emerald-700 ring-1 ring-emerald-200' },
  refund_cash: { label: 'Hoàn tiền mặt', badgeClass: 'bg-rose-50 text-rose-700 ring-1 ring-rose-200' },
  adjustment: { label: 'Điều chỉnh', badgeClass: 'bg-amber-50 text-amber-800 ring-1 ring-amber-200' },
};

export const VIETQR_BANKS: { bin: string; shortName: string; name: string }[] = [
  { bin: '970422', shortName: 'MB Bank', name: 'Ngân hàng TMCP Quân đội' },
  { bin: '970436', shortName: 'Vietcombank', name: 'Ngân hàng TMCP Ngoại thương Việt Nam' },
  { bin: '970415', shortName: 'VietinBank', name: 'Ngân hàng TMCP Công Thương Việt Nam' },
  { bin: '970418', shortName: 'BIDV', name: 'Ngân hàng TMCP Đầu tư và Phát triển Việt Nam' },
  { bin: '970407', shortName: 'Techcombank', name: 'Ngân hàng TMCP Kỹ thương Việt Nam' },
  { bin: '970416', shortName: 'ACB', name: 'Ngân hàng TMCP Á Châu' },
  { bin: '970423', shortName: 'TPBank', name: 'Ngân hàng TMCP Tiên Phong' },
  { bin: '970432', shortName: 'VPBank', name: 'Ngân hàng TMCP Việt Nam Thịnh Vượng' },
  { bin: '970403', shortName: 'Sacombank', name: 'Ngân hàng TMCP Sài Gòn Thương Tín' },
  { bin: '970405', shortName: 'Agribank', name: 'Ngân hàng Nông nghiệp & PTNT Việt Nam' },
  { bin: '970441', shortName: 'VIB', name: 'Ngân hàng TMCP Quốc tế Việt Nam' },
  { bin: '970437', shortName: 'HDBank', name: 'Ngân hàng TMCP Phát triển TP.HCM' },
];

export function findBankName(bin: string): string {
  const found = VIETQR_BANKS.find((b) => b.bin === bin);
  return found ? `${found.shortName} (${bin})` : bin || 'Chưa chọn';
}

export function buildVietQrPreviewUrl(params: {
  bankBin: string;
  accountNo: string;
  accountName: string;
  amount: number;
  addInfo: string;
}): string | null {
  const bin = params.bankBin.trim();
  const acc = params.accountNo.trim().replace(/\s+/g, '');
  if (!bin || !acc) return null;

  const qs = new URLSearchParams();
  if (params.amount > 0) qs.set('amount', String(Math.round(params.amount)));
  if (params.addInfo.trim()) qs.set('addInfo', params.addInfo.trim());
  if (params.accountName.trim()) qs.set('accountName', params.accountName.trim());

  return `https://img.vietqr.io/image/${encodeURIComponent(bin)}-${encodeURIComponent(acc)}-compact2.png?${qs.toString()}`;
}

export function isManagementRole(role: UserRole): boolean {
  return role === 'admin' || role === 'manager';
}

export const FUND_TX_TYPE_META: Record<FundTxType, { label: string; badgeClass: string; sign: string }> = {
  inflow: { label: 'Thu vào', badgeClass: 'bg-emerald-50 text-emerald-700 ring-1 ring-emerald-200', sign: '+' },
  outflow: { label: 'Chi ra', badgeClass: 'bg-rose-50 text-rose-700 ring-1 ring-rose-200', sign: '-' },
  transfer_in: { label: 'Nhận chuyển quỹ', badgeClass: 'bg-sky-50 text-sky-700 ring-1 ring-sky-200', sign: '+' },
  transfer_out: { label: 'Chuyển quỹ đi', badgeClass: 'bg-amber-50 text-amber-800 ring-1 ring-amber-200', sign: '-' },
};

export const FUND_TX_CATEGORY_LABELS: Record<FundTxCategory, string> = {
  pos_bank_sale: 'POS Chuyển khoản',
  pos_card_sale: 'POS Quẹt thẻ',
  pos_ewallet_sale: 'POS Ví điện tử',
  pos_refund: 'Hoàn tiền POS',
  shift_cash_drop: 'Nộp tiền ca về quỹ',
  supplier_payment: 'Thanh toán NCC',
  operating_expense: 'Chi phí vận hành',
  manual_in: 'Thu thủ công',
  manual_out: 'Chi thủ công',
  fund_transfer: 'Chuyển quỹ nội bộ',
};

export const COST_TYPE_META: Record<CostType, { label: string; badgeClass: string }> = {
  fixed: { label: 'Định phí', badgeClass: 'bg-indigo-50 text-indigo-700 ring-1 ring-indigo-200' },
  variable: { label: 'Biến phí', badgeClass: 'bg-amber-50 text-amber-800 ring-1 ring-amber-200' },
};

export const MENU_QUADRANT_META: Record<MenuQuadrant, { label: string; desc: string; badgeClass: string }> = {
  star: {
    label: 'Ngôi sao (Star)',
    desc: 'Bán chạy & lãi cao — ưu tiên quảng bá',
    badgeClass: 'bg-emerald-50 text-emerald-700 ring-1 ring-emerald-200',
  },
  plowhorse: {
    label: 'Bò sữa (Plowhorse)',
    desc: 'Bán chạy nhưng lãi thấp — cân nhắc tối ưu giá vốn',
    badgeClass: 'bg-sky-50 text-sky-700 ring-1 ring-sky-200',
  },
  puzzle: {
    label: 'Tiềm năng (Puzzle)',
    desc: 'Lãi cao nhưng bán chậm — đẩy upsell/combo',
    badgeClass: 'bg-amber-50 text-amber-800 ring-1 ring-amber-200',
  },
  dog: {
    label: 'Cần xem xét (Dog)',
    desc: 'Bán chậm & lãi thấp — cân nhắc tinh gọn menu',
    badgeClass: 'bg-rose-50 text-rose-700 ring-1 ring-rose-200',
  },
};

export const WORK_SHIFT_META: Record<WorkShiftName, { label: string; time: string; start: string; end: string; chipClass: string }> = {
  morning: { label: 'Ca sáng', time: '07:00–12:00', start: '07:00', end: '12:00', chipClass: 'bg-amber-50 text-amber-800 ring-1 ring-amber-200' },
  afternoon: { label: 'Ca chiều', time: '12:00–17:00', start: '12:00', end: '17:00', chipClass: 'bg-sky-50 text-sky-800 ring-1 ring-sky-200' },
  evening: { label: 'Ca tối', time: '17:00–22:00', start: '17:00', end: '22:00', chipClass: 'bg-indigo-50 text-indigo-800 ring-1 ring-indigo-200' },
  full: { label: 'Cả ngày', time: '07:00–22:00', start: '07:00', end: '22:00', chipClass: 'bg-emerald-50 text-emerald-800 ring-1 ring-emerald-200' },
};

export const EMPLOYMENT_TYPE_META: Record<EmploymentType, { label: string; badgeClass: string }> = {
  full_time: { label: 'Toàn thời gian', badgeClass: 'bg-sky-50 text-sky-700 ring-1 ring-sky-200' },
  part_time: { label: 'Bán thời gian', badgeClass: 'bg-amber-50 text-amber-800 ring-1 ring-amber-200' },
};

export function firstDayOfMonthInputValue(): string {
  const today = todayDateInputValue();
  return `${today.slice(0, 7)}-01`;
}

export function formatMinutesToHoursText(minutes: number): string {
  const hrs = Math.floor(Math.max(0, minutes) / 60);
  const rem = Math.max(0, minutes) % 60;
  if (hrs === 0) return `${rem} phút`;
  if (rem === 0) return `${hrs} giờ`;
  return `${hrs}g ${rem}p`;
}
