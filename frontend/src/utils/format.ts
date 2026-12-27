import type { UserRole } from '../types';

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
    description: 'Toàn quyền cấu hình quán, VietQR, nhân sự, tài chính và nhật ký hệ thống.',
    badgeClass: 'bg-roast-100 text-roast-800 ring-1 ring-roast-300/70',
    avatarClass: 'bg-roast-600 text-white',
  },
  manager: {
    label: 'Quản lý ca (Manager)',
    shortLabel: 'Quản lý ca',
    description: 'Quản lý nhân viên thu ngân/pha chế, xem nhật ký thao tác và điều hành ca làm việc.',
    badgeClass: 'bg-sky-50 text-sky-800 ring-1 ring-sky-200',
    avatarClass: 'bg-sky-700 text-white',
  },
  cashier: {
    label: 'Thu ngân / Phục vụ',
    shortLabel: 'Thu ngân',
    description: 'Bán hàng tại quầy POS, thu tiền mặt/VietQR, in hóa đơn và bàn giao két cuối ca.',
    badgeClass: 'bg-emerald-50 text-emerald-800 ring-1 ring-emerald-200',
    avatarClass: 'bg-emerald-700 text-white',
  },
  barista: {
    label: 'Pha chế (Barista)',
    shortLabel: 'Pha chế',
    description: 'Theo dõi màn hình quầy pha chế KDS, cập nhật trạng thái món và báo hết nguyên liệu.',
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
};

export const ENTITY_TYPE_LABELS: Record<string, string> = {
  user: 'Nhân sự',
  store_settings: 'Cài đặt quán',
  system: 'Hệ thống',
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
