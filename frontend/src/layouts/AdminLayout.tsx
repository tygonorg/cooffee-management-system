import { useState, useEffect, type ReactNode } from 'react';
import { NavLink, useNavigate, useLocation } from 'react-router-dom';
import { useQuery } from '@tanstack/react-query';
import {
  Coffee,
  LayoutDashboard,
  Users,
  Settings,
  ScrollText,
  LogOut,
  KeyRound,
  Database,
  Menu,
  X,
  ShoppingCart,
  UtensilsCrossed,
  Grid2x2,
  ChefHat,
  Clock,
  Package,
  Truck,
  HeartHandshake,
  Wallet,
  Receipt,
} from 'lucide-react';
import { api } from '../api/client';
import { useAuth } from '../contexts/AuthContext';
import type { UserRole } from '../types';
import {
  ROLE_META,
  formatDateTimeVN,
  getInitials,
  roleShortLabel,
} from '../utils/format';

interface NavItem {
  to: string;
  label: string;
  icon: ReactNode;
  roles?: UserRole[];
  phase?: string;
}

const OPERATIONS_NAV_ITEMS: NavItem[] = [
  {
    to: '/',
    label: 'Tổng quan',
    icon: <LayoutDashboard className="h-[18px] w-[18px]" />,
  },
  {
    to: '/pos',
    label: 'Bán hàng (POS)',
    icon: <ShoppingCart className="h-[18px] w-[18px]" />,
    roles: ['admin', 'manager', 'cashier'],
  },
  {
    to: '/tables',
    label: 'Sơ đồ bàn',
    icon: <Grid2x2 className="h-[18px] w-[18px]" />,
    roles: ['admin', 'manager', 'cashier'],
  },
  {
    to: '/menu',
    label: 'Thực đơn & Size',
    icon: <UtensilsCrossed className="h-[18px] w-[18px]" />,
    roles: ['admin', 'manager', 'barista', 'cashier'],
  },
  {
    to: '/orders',
    label: 'Hóa đơn & Sổ tiền mặt',
    icon: <Receipt className="h-[18px] w-[18px]" />,
    roles: ['admin', 'manager', 'cashier'],
  },
  {
    to: '/kds',
    label: 'Quầy pha chế (KDS)',
    icon: <ChefHat className="h-[18px] w-[18px]" />,
    roles: ['admin', 'manager', 'barista', 'cashier'],
  },
  {
    to: '/shifts',
    label: 'Ca & Bàn giao két',
    icon: <Clock className="h-[18px] w-[18px]" />,
    roles: ['admin', 'manager', 'cashier'],
  },
  {
    to: '/inventory',
    label: 'Kho & Giá vốn WAC',
    icon: <Package className="h-[18px] w-[18px]" />,
    roles: ['admin', 'manager', 'barista', 'cashier'],
  },
  {
    to: '/suppliers',
    label: 'Nhà cung cấp & Nợ',
    icon: <Truck className="h-[18px] w-[18px]" />,
    roles: ['admin', 'manager'],
  },
  {
    to: '/crm',
    label: 'Khách hàng & KM',
    icon: <HeartHandshake className="h-[18px] w-[18px]" />,
    roles: ['admin', 'manager', 'cashier'],
  },
];

const SYSTEM_NAV_ITEMS: NavItem[] = [
  {
    to: '/users',
    label: 'Nhân sự & Tài khoản',
    icon: <Users className="h-[18px] w-[18px]" />,
    roles: ['admin', 'manager'],
  },
  {
    to: '/audit-logs',
    label: 'Nhật ký thao tác',
    icon: <ScrollText className="h-[18px] w-[18px]" />,
    roles: ['admin', 'manager'],
  },
  {
    to: '/settings',
    label: 'Cài đặt quán',
    icon: <Settings className="h-[18px] w-[18px]" />,
    roles: ['admin'],
  },
];

const ROADMAP_NAV_ITEMS: NavItem[] = [
  {
    to: '/roadmap/finance',
    label: 'Sổ quỹ & Báo cáo P&L',
    icon: <Wallet className="h-[17px] w-[17px]" />,
    roles: ['admin'],
    phase: 'P5',
  },
];

const ROUTE_TITLES: Record<string, { title: string; subtitle: string }> = {
  '/': {
    title: 'Tổng quan quán cà phê',
    subtitle: 'Doanh thu hôm nay, biểu đồ 7 ngày, cơ cấu thanh toán & top món bán chạy',
  },
  '/pos': {
    title: 'Bán hàng tại quầy (POS)',
    subtitle: 'Chọn món, size/topping, thanh toán Tiền mặt / VietQR động / Split & in bill 80mm/58mm',
  },
  '/tables': {
    title: 'Khu vực & Sơ đồ bàn',
    subtitle: 'Theo dõi trạng thái bàn, mở POS nhanh, chuyển bàn, ghép bàn & tách đơn',
  },
  '/menu': {
    title: 'Thực đơn, Size & Topping',
    subtitle: 'Quản lý danh mục, món uống, nhóm tùy chọn và báo tạm hết nhanh',
  },
  '/orders': {
    title: 'Hóa đơn & Sổ cái Tiền mặt',
    subtitle: 'Tra cứu lịch sử hóa đơn, in lại bill nhiệt, hoàn tiền & lưu vết tiền mặt theo HĐ',
  },
  '/kds': {
    title: 'Quầy pha chế Realtime (Barista KDS)',
    subtitle: 'Nhận đơn tức thời qua SSE, cảnh báo thời gian chờ & báo hết món nhanh (86 item)',
  },
  '/shifts': {
    title: 'Quản lý Ca & Bàn giao két',
    subtitle: 'Mở ca kế thừa, thu/chi lẻ, bảng kê 100% HĐ tiền mặt, kiểm đếm mệnh giá VNĐ & PIN 2 bên',
  },
  '/inventory': {
    title: 'Kho Nguyên liệu & Giá vốn (WAC / BOM)',
    subtitle: 'Tồn kho, cảnh báo sắp hết/âm/HSD, phiếu nhập hàng, xuất hủy, kiểm kho & phân tích Food Cost',
  },
  '/suppliers': {
    title: 'Nhà cung cấp & Công nợ phải trả',
    subtitle: 'Hồ sơ NCC, thông tin VietQR, theo dõi phiếu nhập nợ & thanh toán công nợ từng đợt',
  },
  '/crm': {
    title: 'Khách hàng (CRM), Tích điểm & Khuyến mãi',
    subtitle: 'Hồ sơ thành viên, hạng Bạc/Vàng, lịch sử điểm, Voucher, Happy Hour & Combo',
  },
  '/users': {
    title: 'Nhân sự & Tài khoản',
    subtitle: 'Quản lý tài khoản, vai trò, mật khẩu và mã PIN bàn giao ca',
  },
  '/audit-logs': {
    title: 'Nhật ký thao tác',
    subtitle: 'Lưu vết toàn bộ đăng nhập, thay đổi nhân sự, cấu hình quán & hoàn tiền',
  },
  '/settings': {
    title: 'Cài đặt quán & VietQR',
    subtitle: 'Thông tin quán, tài khoản ngân hàng VietQR, VAT và khổ giấy in bill',
  },
};

export function AdminLayout({ children }: { children: ReactNode }) {
  const { user, logout } = useAuth();
  const navigate = useNavigate();
  const location = useLocation();
  const [sidebarOpen, setSidebarOpen] = useState(false);
  const [now, setNow] = useState(() => new Date());

  useEffect(() => {
    const timer = setInterval(() => setNow(new Date()), 30_000);
    return () => clearInterval(timer);
  }, []);

  useEffect(() => {
    setSidebarOpen(false);
  }, [location.pathname]);

  const { data: health, isError: healthError } = useQuery({
    queryKey: ['health'],
    queryFn: api.health,
    refetchInterval: 30_000,
    retry: 1,
  });

  const { data: settings } = useQuery({
    queryKey: ['settings'],
    queryFn: api.getSettings,
    enabled: Boolean(user),
    staleTime: 60_000,
  });

  const canSee = (roles?: UserRole[]) =>
    !roles || (user ? roles.includes(user.role) : false);

  const visibleOps = OPERATIONS_NAV_ITEMS.filter((item) => canSee(item.roles));
  const visibleSystem = SYSTEM_NAV_ITEMS.filter((item) => canSee(item.roles));
  const visibleRoadmap = ROADMAP_NAV_ITEMS.filter((item) => canSee(item.roles));

  const pageMeta =
    ROUTE_TITLES[location.pathname] ??
    (location.pathname.startsWith('/roadmap/')
      ? {
          title: 'Lộ trình phát triển',
          subtitle: 'Các phân hệ tiếp theo theo tài liệu CAFE_MANAGEMENT_PLAN.md',
        }
      : {
          title: 'Cafe Management',
          subtitle: 'Hệ thống quản lý quán cà phê',
        });

  const handleQuickSwitch = () => {
    logout();
    navigate('/login?mode=pin');
  };

  const handleLogout = () => {
    logout();
    navigate('/login');
  };

  const sidebarContent = (
    <div className="flex h-full flex-col bg-espresso-900 text-cream-100">
      {/* Brand */}
      <div className="flex items-center justify-between border-b border-espresso-800 px-5 py-4">
        <div className="flex items-center gap-3">
          <div className="flex h-10 w-10 shrink-0 items-center justify-center rounded-xl bg-gradient-to-br from-roast-400 to-roast-600 text-espresso-950 shadow-md shadow-black/25">
            <Coffee className="h-5 w-5" />
          </div>
          <div className="min-w-0">
            <p className="truncate text-sm font-bold text-cream-50">
              {settings?.store_name ?? 'Cà Phê Mộc'}
            </p>
            <p className="text-[11px] font-medium text-espresso-300">
              Vận hành · Phase 4
            </p>
          </div>
        </div>
        <button
          type="button"
          onClick={() => setSidebarOpen(false)}
          className="rounded-lg p-1.5 text-espresso-300 hover:bg-espresso-800 hover:text-white lg:hidden"
          aria-label="Đóng menu"
        >
          <X className="h-5 w-5" />
        </button>
      </div>

      {/* Navigation */}
      <nav className="flex-1 overflow-y-auto px-3 py-4">
        <p className="mb-2 px-3 text-[10px] font-semibold tracking-wider text-espresso-400 uppercase">
          Vận hành quán (Phase 1–4)
        </p>
        <div className="space-y-1">
          {visibleOps.map((item) => (
            <NavLink
              key={item.to}
              to={item.to}
              end={item.to === '/'}
              className={({ isActive }) =>
                `flex items-center gap-3 rounded-xl px-3 py-2.5 text-sm font-medium transition ${
                  isActive
                    ? 'bg-roast-600/20 text-roast-300 ring-1 ring-roast-500/35'
                    : 'text-espresso-200 hover:bg-espresso-800/80 hover:text-cream-50'
                }`
              }
            >
              {item.icon}
              <span>{item.label}</span>
            </NavLink>
          ))}
        </div>

        {visibleSystem.length > 0 && (
          <>
            <p className="mt-5 mb-2 px-3 text-[10px] font-semibold tracking-wider text-espresso-400 uppercase">
              Hệ thống &amp; Quản trị
            </p>
            <div className="space-y-1">
              {visibleSystem.map((item) => (
                <NavLink
                  key={item.to}
                  to={item.to}
                  className={({ isActive }) =>
                    `flex items-center gap-3 rounded-xl px-3 py-2.5 text-sm font-medium transition ${
                      isActive
                        ? 'bg-roast-600/20 text-roast-300 ring-1 ring-roast-500/35'
                        : 'text-espresso-200 hover:bg-espresso-800/80 hover:text-cream-50'
                    }`
                  }
                >
                  {item.icon}
                  <span>{item.label}</span>
                </NavLink>
              ))}
            </div>
          </>
        )}

        <p className="mt-5 mb-2 px-3 text-[10px] font-semibold tracking-wider text-espresso-400 uppercase">
          Lộ trình (Phase 5)
        </p>
        <div className="space-y-0.5">
          {visibleRoadmap.map((item) => (
            <NavLink
              key={item.to}
              to={item.to}
              className={({ isActive }) =>
                `flex items-center justify-between gap-2 rounded-xl px-3 py-2 text-[13px] font-medium transition ${
                  isActive
                    ? 'bg-espresso-800 text-roast-300'
                    : 'text-espresso-300/85 hover:bg-espresso-800/60 hover:text-cream-100'
                }`
              }
            >
              <span className="flex items-center gap-2.5 truncate">
                {item.icon}
                <span className="truncate">{item.label}</span>
              </span>
              <span className="shrink-0 rounded-md bg-espresso-800 px-1.5 py-0.5 text-[10px] font-semibold text-espresso-300 ring-1 ring-espresso-700">
                {item.phase}
              </span>
            </NavLink>
          ))}
        </div>
      </nav>

      {/* Footer: Health + User */}
      <div className="space-y-3 border-t border-espresso-800 p-3">
        <div className="rounded-xl bg-espresso-950/60 px-3 py-2.5 ring-1 ring-espresso-800">
          <div className="flex items-center justify-between text-xs">
            <span className="flex items-center gap-2 font-medium text-cream-100">
              <span
                className={`h-2 w-2 rounded-full ${
                  healthError
                    ? 'bg-rose-500'
                    : health
                      ? 'bg-emerald-400'
                      : 'bg-espresso-400'
                }`}
              />
              {healthError ? 'Mất kết nối API' : health ? 'API hoạt động' : 'Đang kiểm tra…'}
            </span>
            {health && (
              <span className="text-[10px] text-espresso-400">v{health.version}</span>
            )}
          </div>
          <div className="mt-1.5 flex items-center gap-1.5 text-[11px] text-espresso-300">
            <Database className="h-3.5 w-3.5 text-roast-400" />
            <span className="font-semibold uppercase">
              {health?.db_driver ?? '—'}
            </span>
            <span className="text-espresso-600">•</span>
            <span className="truncate">{health?.timezone ?? 'Asia/Ho_Chi_Minh'}</span>
          </div>
        </div>

        {user && (
          <div className="rounded-xl bg-espresso-800/70 p-2.5 ring-1 ring-espresso-700/70">
            <div className="flex items-center gap-2.5">
              <div
                className={`flex h-9 w-9 shrink-0 items-center justify-center rounded-lg text-xs font-bold ${ROLE_META[user.role].avatarClass}`}
              >
                {getInitials(user.full_name)}
              </div>
              <div className="min-w-0 flex-1">
                <p className="truncate text-xs font-semibold text-cream-50">
                  {user.full_name}
                </p>
                <p className="text-[11px] text-roast-300">
                  {roleShortLabel(user.role)} · @{user.username}
                </p>
              </div>
            </div>
            <div className="mt-2.5 grid grid-cols-2 gap-1.5">
              <button
                type="button"
                onClick={handleQuickSwitch}
                className="flex items-center justify-center gap-1 rounded-lg bg-espresso-900 px-2 py-1.5 text-[11px] font-semibold text-cream-100 ring-1 ring-espresso-700 transition hover:bg-espresso-700"
              >
                <KeyRound className="h-3 w-3 text-roast-400" />
                Đổi ca PIN
              </button>
              <button
                type="button"
                onClick={handleLogout}
                className="flex items-center justify-center gap-1 rounded-lg bg-espresso-900 px-2 py-1.5 text-[11px] font-semibold text-rose-300 ring-1 ring-espresso-700 transition hover:bg-rose-950/70"
              >
                <LogOut className="h-3 w-3" />
                Đăng xuất
              </button>
            </div>
          </div>
        )}
      </div>
    </div>
  );

  return (
    <div className="flex min-h-screen bg-cream-50">
      {/* Desktop Sidebar */}
      <aside className="hidden w-64 shrink-0 lg:block">
        <div className="sticky top-0 h-screen">{sidebarContent}</div>
      </aside>

      {/* Mobile Drawer */}
      {sidebarOpen && (
        <div className="fixed inset-0 z-50 flex lg:hidden">
          <div
            className="fixed inset-0 bg-black/50 backdrop-blur-xs"
            onClick={() => setSidebarOpen(false)}
          />
          <aside className="relative z-10 w-72 max-w-[85vw] shadow-2xl">
            {sidebarContent}
          </aside>
        </div>
      )}

      {/* Main Content */}
      <div className="flex min-w-0 flex-1 flex-col">
        <header className="sticky top-0 z-30 flex items-center justify-between gap-4 border-b border-cream-200 bg-white/85 px-4 py-3.5 backdrop-blur-md sm:px-6 lg:px-8">
          <div className="flex min-w-0 items-center gap-3">
            <button
              type="button"
              onClick={() => setSidebarOpen(true)}
              className="rounded-xl border border-cream-200 bg-cream-50 p-2 text-espresso-700 hover:bg-cream-100 lg:hidden"
              aria-label="Mở menu"
            >
              <Menu className="h-5 w-5" />
            </button>
            <div className="min-w-0">
              <h1 className="truncate text-lg font-bold text-espresso-950 sm:text-xl">
                {pageMeta.title}
              </h1>
              <p className="hidden truncate text-xs text-espresso-500 sm:block">
                {pageMeta.subtitle}
              </p>
            </div>
          </div>

          <div className="flex shrink-0 items-center gap-3">
            <span className="hidden rounded-lg bg-cream-100 px-3 py-1.5 text-xs font-medium text-espresso-600 tabular-nums md:inline-flex">
              {formatDateTimeVN(now, settings?.timezone ?? 'Asia/Ho_Chi_Minh')}
            </span>
            {user && (
              <span
                className={`inline-flex items-center rounded-full px-3 py-1 text-xs font-semibold ${ROLE_META[user.role].badgeClass}`}
              >
                {roleShortLabel(user.role)}
              </span>
            )}
          </div>
        </header>

        <main className="mx-auto w-full max-w-[1440px] flex-1 px-4 py-5 sm:px-6 lg:px-8">
          {children}
        </main>
      </div>
    </div>
  );
}
