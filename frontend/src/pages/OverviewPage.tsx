import { Link } from 'react-router-dom';
import { useQuery } from '@tanstack/react-query';
import {
  Users,
  Settings,
  ScrollText,
  QrCode,
  Printer,
  Database,
  ShieldCheck,
  CheckCircle2,
  ArrowRight,
  Clock,
  Loader2,
  AlertCircle,
} from 'lucide-react';
import {
  BarChart,
  Bar,
  XAxis,
  YAxis,
  Tooltip,
  ResponsiveContainer,
  Cell,
} from 'recharts';
import { api } from '../api/client';
import { useAuth } from '../contexts/AuthContext';
import {
  ROLE_META,
  findBankName,
  formatDateTimeVN,
  isManagementRole,
  roleLabel,
} from '../utils/format';

const ROADMAP_PHASES = [
  {
    phase: 'P0',
    name: 'Nền tảng & Auth',
    progress: 100,
    status: 'Hoàn thành',
    summary: 'Auth JWT/PIN, RBAC 4 vai trò, cài đặt quán & audit logs.',
  },
  {
    phase: 'P1',
    name: 'POS & VietQR',
    progress: 0,
    status: 'Tiếp theo',
    summary: 'Thực đơn, bàn, POS cảm ứng, VietQR động, in bill 80mm/58mm, cash_ledger.',
  },
  {
    phase: 'P2',
    name: 'KDS & Bàn giao ca',
    progress: 0,
    status: 'Kế hoạch',
    summary: 'SSE realtime pha chế, kiểm đếm mệnh giá VNĐ & bàn giao ca 2 bên bằng PIN.',
  },
  {
    phase: 'P3',
    name: 'Kho WAC & NCC',
    progress: 0,
    status: 'Kế hoạch',
    summary: 'Nguyên liệu, công thức BOM, giá vốn WAC snapshot & công nợ nhà cung cấp.',
  },
  {
    phase: 'P4',
    name: 'CRM & Khuyến mãi',
    progress: 0,
    status: 'Kế hoạch',
    summary: 'Khách hàng theo SĐT, tích điểm, voucher & Happy Hour.',
  },
  {
    phase: 'P5',
    name: 'Sổ quỹ & P&L',
    progress: 0,
    status: 'Kế hoạch',
    summary: 'Đa tài khoản quỹ, chi phí định/biến phí, báo cáo P&L & điểm hòa vốn.',
  },
];

export function OverviewPage() {
  const { user } = useAuth();
  const { data, isLoading, isError, error } = useQuery({
    queryKey: ['overview'],
    queryFn: api.overview,
  });

  if (isLoading) {
    return (
      <div className="flex items-center justify-center py-20 text-espresso-600">
        <Loader2 className="mr-2 h-5 w-5 animate-spin text-roast-600" />
        Đang tải thông tin tổng quan…
      </div>
    );
  }

  if (isError || !data) {
    return (
      <div className="flex items-start gap-3 rounded-2xl border border-rose-200 bg-rose-50 p-5 text-sm text-rose-800">
        <AlertCircle className="mt-0.5 h-5 w-5 shrink-0 text-rose-600" />
        <div>
          <p className="font-semibold">Không thể tải dữ liệu tổng quan</p>
          <p className="mt-1">
            {error instanceof Error ? error.message : 'Vui lòng kiểm tra kết nối backend.'}
          </p>
        </div>
      </div>
    );
  }

  const isMgmt = user ? isManagementRole(user.role) : false;

  return (
    <div className="space-y-6">
      {/* Welcome Banner */}
      <section className="relative overflow-hidden rounded-3xl bg-gradient-to-br from-espresso-900 via-espresso-800 to-espresso-900 p-6 text-cream-50 shadow-lg shadow-espresso-950/10 sm:p-8">
        <div className="pointer-events-none absolute -top-20 -right-20 h-64 w-64 rounded-full bg-roast-500/20 blur-3xl" />
        <div className="relative flex flex-col gap-5 sm:flex-row sm:items-center sm:justify-between">
          <div>
            <span className="inline-flex items-center gap-1.5 rounded-full bg-roast-500/20 px-3 py-1 text-xs font-semibold text-roast-300 ring-1 ring-roast-400/30">
              <CheckCircle2 className="h-3.5 w-3.5" />
              Phase 0 sẵn sàng
            </span>
            <h2 className="mt-3 text-2xl font-bold tracking-tight sm:text-3xl">
              Xin chào, {data.current_user.full_name}
            </h2>
            <p className="mt-1.5 max-w-2xl text-sm text-espresso-200">
              {ROLE_META[data.current_user.role].description}
            </p>
          </div>
          <div className="flex flex-col items-start gap-2 rounded-2xl bg-espresso-950/50 px-4 py-3 ring-1 ring-espresso-700/70 sm:items-end">
            <span className="text-[11px] font-medium text-espresso-300">
              Quán đang hoạt động
            </span>
            <p className="text-base font-bold text-roast-300">
              {data.store.store_name}
            </p>
            <span className="text-xs text-espresso-300">
              {roleLabel(data.current_user.role)}
            </span>
          </div>
        </div>
      </section>

      {/* Stat Cards */}
      <section className="grid grid-cols-1 gap-4 sm:grid-cols-2 xl:grid-cols-4">
        <div className="rounded-2xl border border-cream-200 bg-white p-5 shadow-xs">
          <div className="flex items-center justify-between">
            <span className="text-xs font-semibold text-espresso-500">
              Cơ sở dữ liệu
            </span>
            <div className="flex h-9 w-9 items-center justify-center rounded-xl bg-roast-50 text-roast-600">
              <Database className="h-4 w-4" />
            </div>
          </div>
          <p className="mt-3 text-2xl font-bold uppercase text-espresso-950">
            {data.db_driver}
          </p>
          <p className="mt-1 text-xs text-espresso-500">
            API v{data.version} · {data.store.timezone}
          </p>
        </div>

        <div className="rounded-2xl border border-cream-200 bg-white p-5 shadow-xs">
          <div className="flex items-center justify-between">
            <span className="text-xs font-semibold text-espresso-500">
              Thanh toán VietQR
            </span>
            <div className="flex h-9 w-9 items-center justify-center rounded-xl bg-emerald-50 text-emerald-700">
              <QrCode className="h-4 w-4" />
            </div>
          </div>
          <p className="mt-3 text-2xl font-bold text-espresso-950">
            {data.vietqr_configured ? 'Đã cấu hình' : 'Chưa thiết lập'}
          </p>
          <p className="mt-1 truncate text-xs text-espresso-500">
            {data.vietqr_configured
              ? findBankName(data.store.bank_bin)
              : 'Admin cần thêm thông tin ngân hàng'}
          </p>
        </div>

        <div className="rounded-2xl border border-cream-200 bg-white p-5 shadow-xs">
          <div className="flex items-center justify-between">
            <span className="text-xs font-semibold text-espresso-500">
              In hóa đơn &amp; Thuế
            </span>
            <div className="flex h-9 w-9 items-center justify-center rounded-xl bg-sky-50 text-sky-700">
              <Printer className="h-4 w-4" />
            </div>
          </div>
          <p className="mt-3 text-2xl font-bold text-espresso-950 tabular-nums">
            {data.store.receipt_paper_width}
          </p>
          <p className="mt-1 text-xs text-espresso-500 tabular-nums">
            VAT mặc định: {data.store.vat_percent}% · Tiền tệ: VNĐ (₫)
          </p>
        </div>

        {isMgmt ? (
          <div className="rounded-2xl border border-cream-200 bg-white p-5 shadow-xs">
            <div className="flex items-center justify-between">
              <span className="text-xs font-semibold text-espresso-500">
                Tài khoản nhân sự
              </span>
              <div className="flex h-9 w-9 items-center justify-center rounded-xl bg-violet-50 text-violet-700">
                <Users className="h-4 w-4" />
              </div>
            </div>
            <p className="mt-3 text-2xl font-bold text-espresso-950 tabular-nums">
              {data.active_users ?? 0}
              <span className="text-base font-medium text-espresso-400">
                /{data.total_users ?? 0}
              </span>
            </p>
            <p className="mt-1 text-xs text-espresso-500 tabular-nums">
              {data.pin_enabled_users ?? 0} tài khoản có PIN ·{' '}
              {data.recent_audit_count ?? 0} bản ghi nhật ký
            </p>
          </div>
        ) : (
          <div className="rounded-2xl border border-cream-200 bg-white p-5 shadow-xs">
            <div className="flex items-center justify-between">
              <span className="text-xs font-semibold text-espresso-500">
                Đăng nhập nhanh PIN
              </span>
              <div className="flex h-9 w-9 items-center justify-center rounded-xl bg-violet-50 text-violet-700">
                <ShieldCheck className="h-4 w-4" />
              </div>
            </div>
            <p className="mt-3 text-2xl font-bold text-espresso-950">
              {data.current_user.has_pin ? 'Đã bật PIN' : 'Chưa đặt PIN'}
            </p>
            <p className="mt-1 text-xs text-espresso-500">
              Hỗ trợ đổi ca nhanh &amp; xác nhận két
            </p>
          </div>
        )}
      </section>

      {/* Main Grid: Store Summary + Quick Shortcuts */}
      <section className="grid grid-cols-1 gap-6 lg:grid-cols-12">
        {/* Store info */}
        <div className="rounded-2xl border border-cream-200 bg-white p-6 shadow-xs lg:col-span-5">
          <div className="mb-4 flex items-center justify-between">
            <h3 className="text-base font-bold text-espresso-950">
              Thông tin quán hiện tại
            </h3>
            {user?.role === 'admin' && (
              <Link
                to="/settings"
                className="inline-flex items-center gap-1 text-xs font-semibold text-roast-700 hover:text-roast-800"
              >
                Chỉnh sửa <ArrowRight className="h-3.5 w-3.5" />
              </Link>
            )}
          </div>
          <dl className="divide-y divide-cream-100 text-sm">
            <div className="flex justify-between gap-4 py-2.5">
              <dt className="text-espresso-500">Tên quán</dt>
              <dd className="text-right font-semibold text-espresso-900">
                {data.store.store_name}
              </dd>
            </div>
            <div className="flex justify-between gap-4 py-2.5">
              <dt className="text-espresso-500">Địa chỉ</dt>
              <dd className="max-w-[65%] text-right text-espresso-800">
                {data.store.address || 'Chưa cập nhật'}
              </dd>
            </div>
            <div className="flex justify-between gap-4 py-2.5">
              <dt className="text-espresso-500">Số điện thoại</dt>
              <dd className="text-right text-espresso-800 tabular-nums">
                {data.store.phone || 'Chưa cập nhật'}
              </dd>
            </div>
            <div className="flex justify-between gap-4 py-2.5">
              <dt className="text-espresso-500">Ngân hàng VietQR</dt>
              <dd className="text-right text-espresso-800">
                {data.store.bank_bin
                  ? findBankName(data.store.bank_bin)
                  : 'Chưa cấu hình'}
              </dd>
            </div>
            <div className="flex justify-between gap-4 py-2.5">
              <dt className="text-espresso-500">STK / Chủ TK</dt>
              <dd className="text-right text-espresso-800 tabular-nums">
                {data.store.bank_account_no
                  ? `${data.store.bank_account_no}${data.store.bank_account_name ? ` · ${data.store.bank_account_name}` : ''}`
                  : '—'}
              </dd>
            </div>
            <div className="flex justify-between gap-4 py-2.5">
              <dt className="text-espresso-500">Cập nhật lúc</dt>
              <dd className="text-right text-xs text-espresso-500 tabular-nums">
                {formatDateTimeVN(data.store.updated_at, data.store.timezone)}
              </dd>
            </div>
          </dl>
        </div>

        {/* Quick Actions & Roadmap Progress */}
        <div className="space-y-6 lg:col-span-7">
          {/* Shortcuts */}
          <div className="rounded-2xl border border-cream-200 bg-white p-6 shadow-xs">
            <h3 className="mb-4 text-base font-bold text-espresso-950">
              Lối tắt theo vai trò
            </h3>
            <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
              {isMgmt && (
                <>
                  <Link
                    to="/users"
                    className="group flex items-center gap-3.5 rounded-xl border border-cream-200 bg-cream-50/50 p-4 transition hover:border-roast-300 hover:bg-roast-50/60"
                  >
                    <div className="flex h-10 w-10 items-center justify-center rounded-xl bg-white text-roast-600 shadow-xs ring-1 ring-cream-200">
                      <Users className="h-5 w-5" />
                    </div>
                    <div className="min-w-0 flex-1">
                      <p className="text-sm font-bold text-espresso-950">
                        Nhân sự &amp; Mã PIN
                      </p>
                      <p className="text-xs text-espresso-500">
                        Tạo tài khoản, khóa/mở &amp; phân quyền
                      </p>
                    </div>
                    <ArrowRight className="h-4 w-4 text-espresso-400 transition group-hover:translate-x-0.5 group-hover:text-roast-600" />
                  </Link>

                  <Link
                    to="/audit-logs"
                    className="group flex items-center gap-3.5 rounded-xl border border-cream-200 bg-cream-50/50 p-4 transition hover:border-roast-300 hover:bg-roast-50/60"
                  >
                    <div className="flex h-10 w-10 items-center justify-center rounded-xl bg-white text-sky-700 shadow-xs ring-1 ring-cream-200">
                      <ScrollText className="h-5 w-5" />
                    </div>
                    <div className="min-w-0 flex-1">
                      <p className="text-sm font-bold text-espresso-950">
                        Nhật ký thao tác
                      </p>
                      <p className="text-xs text-espresso-500">
                        Tra cứu lịch sử đăng nhập &amp; chỉnh sửa
                      </p>
                    </div>
                    <ArrowRight className="h-4 w-4 text-espresso-400 transition group-hover:translate-x-0.5 group-hover:text-sky-700" />
                  </Link>
                </>
              )}

              {user?.role === 'admin' && (
                <Link
                  to="/settings"
                  className="group flex items-center gap-3.5 rounded-xl border border-cream-200 bg-cream-50/50 p-4 transition hover:border-roast-300 hover:bg-roast-50/60"
                >
                  <div className="flex h-10 w-10 items-center justify-center rounded-xl bg-white text-emerald-700 shadow-xs ring-1 ring-cream-200">
                    <Settings className="h-5 w-5" />
                  </div>
                  <div className="min-w-0 flex-1">
                    <p className="text-sm font-bold text-espresso-950">
                      Cài đặt quán &amp; VietQR
                    </p>
                    <p className="text-xs text-espresso-500">
                      Ngân hàng QR, VAT &amp; mẫu bill 80/58mm
                    </p>
                  </div>
                  <ArrowRight className="h-4 w-4 text-espresso-400 transition group-hover:translate-x-0.5 group-hover:text-emerald-700" />
                </Link>
              )}

              <Link
                to={user?.role === 'barista' ? '/roadmap/kds' : '/roadmap/pos'}
                className="group flex items-center gap-3.5 rounded-xl border border-cream-200 bg-cream-50/50 p-4 transition hover:border-roast-300 hover:bg-roast-50/60"
              >
                <div className="flex h-10 w-10 items-center justify-center rounded-xl bg-white text-violet-700 shadow-xs ring-1 ring-cream-200">
                  <Clock className="h-5 w-5" />
                </div>
                <div className="min-w-0 flex-1">
                  <p className="text-sm font-bold text-espresso-950">
                    {user?.role === 'barista'
                      ? 'Xem lộ trình Quầy KDS (Phase 2)'
                      : 'Xem lộ trình POS & VietQR (Phase 1)'}
                  </p>
                  <p className="text-xs text-espresso-500">
                    Kiểm tra các phân hệ sắp triển khai
                  </p>
                </div>
                <ArrowRight className="h-4 w-4 text-espresso-400 transition group-hover:translate-x-0.5 group-hover:text-violet-700" />
              </Link>
            </div>
          </div>

          {/* Roadmap Chart (Recharts) */}
          <div className="rounded-2xl border border-cream-200 bg-white p-6 shadow-xs">
            <div className="mb-3 flex items-center justify-between">
              <div>
                <h3 className="text-base font-bold text-espresso-950">
                  Tiến độ triển khai theo Phase
                </h3>
                <p className="text-xs text-espresso-500">
                  Làm cuốn chiếu từng phase, kiểm thử xanh trước khi sang bước tiếp theo
                </p>
              </div>
              <span className="rounded-full bg-emerald-50 px-2.5 py-1 text-xs font-semibold text-emerald-700 ring-1 ring-emerald-200">
                1 / 6 Phase
              </span>
            </div>
            <div className="h-44 w-full">
              <ResponsiveContainer width="100%" height="100%">
                <BarChart
                  data={ROADMAP_PHASES}
                  margin={{ top: 8, right: 8, left: -24, bottom: 0 }}
                >
                  <XAxis
                    dataKey="phase"
                    tick={{ fontSize: 12, fill: '#5c4033', fontWeight: 600 }}
                    axisLine={false}
                    tickLine={false}
                  />
                  <YAxis
                    domain={[0, 100]}
                    tick={{ fontSize: 11, fill: '#765544' }}
                    axisLine={false}
                    tickLine={false}
                    tickFormatter={(v: number) => `${v}%`}
                  />
                  <Tooltip
                    cursor={{ fill: '#f4eee4' }}
                    formatter={(val) => [`${val}%`, 'Tiến độ']}
                    labelFormatter={(_, payload) => {
                      const item = payload?.[0]?.payload as (typeof ROADMAP_PHASES)[number] | undefined;
                      return item ? `${item.phase}: ${item.name} (${item.status})` : '';
                    }}
                    contentStyle={{
                      borderRadius: '12px',
                      border: '1px solid #e8dfd1',
                      fontSize: '12px',
                    }}
                  />
                  <Bar dataKey="progress" radius={[8, 8, 4, 4]} background={{ fill: '#f4eee4', radius: 8 }}>
                    {ROADMAP_PHASES.map((entry) => (
                      <Cell
                        key={entry.phase}
                        fill={entry.progress === 100 ? '#b45309' : '#d9cbb6'}
                      />
                    ))}
                  </Bar>
                </BarChart>
              </ResponsiveContainer>
            </div>
            <div className="mt-4 grid grid-cols-1 gap-2 sm:grid-cols-2">
              {ROADMAP_PHASES.map((p) => (
                <div
                  key={p.phase}
                  className="flex items-start gap-2.5 rounded-xl bg-cream-50 px-3 py-2 text-xs"
                >
                  <span
                    className={`mt-0.5 shrink-0 rounded-md px-1.5 py-0.5 text-[10px] font-bold ${
                      p.progress === 100
                        ? 'bg-roast-600 text-white'
                        : 'bg-cream-200 text-espresso-700'
                    }`}
                  >
                    {p.phase}
                  </span>
                  <div className="min-w-0">
                    <p className="font-semibold text-espresso-900">
                      {p.name}{' '}
                      <span className="font-normal text-espresso-500">
                        · {p.status}
                      </span>
                    </p>
                    <p className="mt-0.5 text-[11px] leading-snug text-espresso-500">
                      {p.summary}
                    </p>
                  </div>
                </div>
              ))}
            </div>
          </div>
        </div>
      </section>
    </div>
  );
}
