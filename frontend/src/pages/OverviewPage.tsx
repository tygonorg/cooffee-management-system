import { Link } from 'react-router-dom';
import { useQuery } from '@tanstack/react-query';
import {
  AlertCircle,
  AlertTriangle,
  ArrowRight,
  CheckCircle2,
  Coffee,
  Grid2x2,
  Loader2,
  Package,
  Receipt,
  ShoppingCart,
  TrendingUp,
  Truck,
  Wallet,
} from 'lucide-react';
import {
  Bar,
  BarChart,
  Cell,
  Pie,
  PieChart,
  ResponsiveContainer,
  Tooltip,
  XAxis,
  YAxis,
} from 'recharts';
import { api } from '../api/client';
import { useAuth } from '../contexts/AuthContext';
import {
  PAYMENT_METHOD_META,
  ROLE_META,
  formatVnd,
  roleLabel,
} from '../utils/format';

export function OverviewPage() {
  const { user } = useAuth();
  const canViewSales = user
    ? ['admin', 'manager', 'cashier'].includes(user.role)
    : false;

  const { data, isLoading, isError, error } = useQuery({
    queryKey: ['overview'],
    queryFn: api.overview,
  });

  const { data: sales } = useQuery({
    queryKey: ['sales-summary'],
    queryFn: api.salesSummary,
    enabled: canViewSales,
    refetchInterval: 30_000,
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

  const revenueSeries = (sales?.revenue_last_7_days ?? []).map((p) => ({
    ...p,
    label: p.date.slice(5).split('-').reverse().join('/'),
  }));

  const paymentSeries = (sales?.payment_breakdown ?? []).map((p) => ({
    name: PAYMENT_METHOD_META[p.method]?.label ?? p.method,
    value: p.total_amount,
    count: p.transaction_count,
    color: PAYMENT_METHOD_META[p.method]?.color ?? '#b45309',
  }));

  return (
    <div className="space-y-6">
      {/* Welcome Banner */}
      <section className="relative overflow-hidden rounded-3xl bg-gradient-to-br from-espresso-900 via-espresso-800 to-espresso-900 p-6 text-cream-50 shadow-lg shadow-espresso-950/10 sm:p-8">
        <div className="pointer-events-none absolute -top-20 -right-20 h-64 w-64 rounded-full bg-roast-500/20 blur-3xl" />
        <div className="relative flex flex-col gap-5 sm:flex-row sm:items-center sm:justify-between">
          <div>
            <span className="inline-flex items-center gap-1.5 rounded-full bg-roast-500/20 px-3 py-1 text-xs font-semibold text-roast-300 ring-1 ring-roast-400/30">
              <CheckCircle2 className="h-3.5 w-3.5" />
              Phiên bản v1.0 — Hệ thống Quản lý Quán Cà Phê hoàn chỉnh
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

      {/* Phase 3 Alerts Banner for Admin/Manager */}
      {user &&
        (user.role === 'admin' || user.role === 'manager') &&
        ((data.low_stock_count ?? 0) > 0 ||
          (data.expiring_batches_count ?? 0) > 0 ||
          (data.unpaid_payables_total ?? 0) > 0) && (
          <section className="grid grid-cols-1 gap-3 md:grid-cols-2">
            {((data.low_stock_count ?? 0) > 0 || (data.expiring_batches_count ?? 0) > 0) && (
              <Link
                to="/inventory"
                className="flex items-center justify-between gap-4 rounded-2xl border border-amber-300 bg-amber-50 px-5 py-4 text-amber-950 transition hover:border-amber-400 hover:bg-amber-100/70"
              >
                <div className="flex items-center gap-3">
                  <div className="flex h-10 w-10 shrink-0 items-center justify-center rounded-xl bg-amber-500 text-white">
                    <AlertTriangle className="h-5 w-5" />
                  </div>
                  <div>
                    <p className="text-sm font-bold">
                      Cảnh báo kho nguyên liệu
                    </p>
                    <p className="text-xs text-amber-900">
                      {(data.low_stock_count ?? 0) > 0
                        ? `${data.low_stock_count} nguyên liệu sắp hết / tồn âm`
                        : ''}
                      {(data.low_stock_count ?? 0) > 0 && (data.expiring_batches_count ?? 0) > 0
                        ? ' · '
                        : ''}
                      {(data.expiring_batches_count ?? 0) > 0
                        ? `${data.expiring_batches_count} lô sắp hết hạn (14 ngày)`
                        : ''}
                    </p>
                  </div>
                </div>
                <span className="inline-flex shrink-0 items-center gap-1 rounded-xl bg-white px-3 py-1.5 text-xs font-bold text-amber-900 ring-1 ring-amber-300">
                  <Package className="h-3.5 w-3.5" />
                  Mở Kho
                </span>
              </Link>
            )}
            {(data.unpaid_payables_total ?? 0) > 0 && (
              <Link
                to="/suppliers"
                className="flex items-center justify-between gap-4 rounded-2xl border border-roast-300 bg-roast-50 px-5 py-4 text-roast-950 transition hover:border-roast-400 hover:bg-roast-100/70"
              >
                <div className="flex items-center gap-3">
                  <div className="flex h-10 w-10 shrink-0 items-center justify-center rounded-xl bg-roast-600 text-white">
                    <Truck className="h-5 w-5" />
                  </div>
                  <div>
                    <p className="text-sm font-bold">Công nợ Nhà cung cấp cần theo dõi</p>
                    <p className="text-xs text-roast-800">
                      Tổng phải trả:{' '}
                      <strong className="tabular-nums">
                        {formatVnd(data.unpaid_payables_total ?? 0)}
                      </strong>
                    </p>
                  </div>
                </div>
                <span className="inline-flex shrink-0 items-center gap-1 rounded-xl bg-white px-3 py-1.5 text-xs font-bold text-roast-900 ring-1 ring-roast-300">
                  Trả nợ NCC
                  <ArrowRight className="h-3.5 w-3.5" />
                </span>
              </Link>
            )}
          </section>
        )}

      {/* KPI Cards */}
      {canViewSales ? (
        <section className="grid grid-cols-1 gap-4 sm:grid-cols-2 xl:grid-cols-4">
          <div className="rounded-2xl border border-cream-200 bg-white p-5 shadow-xs">
            <div className="flex items-center justify-between">
              <span className="text-xs font-semibold text-espresso-500">
                Doanh thu hôm nay
              </span>
              <div className="flex h-9 w-9 items-center justify-center rounded-xl bg-roast-50 text-roast-600">
                <TrendingUp className="h-4 w-4" />
              </div>
            </div>
            <p className="mt-3 text-2xl font-extrabold text-espresso-950 tabular-nums">
              {formatVnd(sales?.today_revenue ?? 0)}
            </p>
            <p className="mt-1 text-xs text-espresso-500 tabular-nums">
              {sales?.paid_orders_count ?? 0} đơn đã thanh toán
              {(sales?.open_orders_count ?? 0) > 0
                ? ` · ${sales?.open_orders_count} đơn đang mở`
                : ''}
            </p>
          </div>

          <div className="rounded-2xl border border-cream-200 bg-white p-5 shadow-xs">
            <div className="flex items-center justify-between">
              <span className="text-xs font-semibold text-espresso-500">
                Giá trị TB / đơn (AOV)
              </span>
              <div className="flex h-9 w-9 items-center justify-center rounded-xl bg-emerald-50 text-emerald-700">
                <Receipt className="h-4 w-4" />
              </div>
            </div>
            <p className="mt-3 text-2xl font-extrabold text-espresso-950 tabular-nums">
              {formatVnd(sales?.average_order_value ?? 0)}
            </p>
            <p className="mt-1 text-xs text-espresso-500">
              Tính trên các hóa đơn đã thanh toán hôm nay
            </p>
          </div>

          <div className="rounded-2xl border border-cream-200 bg-white p-5 shadow-xs">
            <div className="flex items-center justify-between">
              <span className="text-xs font-semibold text-espresso-500">
                Bàn đang phục vụ
              </span>
              <div className="flex h-9 w-9 items-center justify-center rounded-xl bg-sky-50 text-sky-700">
                <Grid2x2 className="h-4 w-4" />
              </div>
            </div>
            <p className="mt-3 text-2xl font-extrabold text-espresso-950 tabular-nums">
              {sales?.open_tables_count ?? data.open_tables_count ?? 0}
              <span className="text-base font-medium text-espresso-400">
                /{sales?.total_tables_count ?? 0}
              </span>
            </p>
            <p className="mt-1 text-xs text-espresso-500 tabular-nums">
              {data.active_products_count ?? 0} món đang mở bán
            </p>
          </div>

          <div className="rounded-2xl border border-roast-300 bg-roast-50/70 p-5 shadow-xs">
            <div className="flex items-center justify-between">
              <span className="text-xs font-bold text-roast-800">
                Số dư két tiền mặt
              </span>
              <div className="flex h-9 w-9 items-center justify-center rounded-xl bg-roast-600 text-white">
                <Wallet className="h-4 w-4" />
              </div>
            </div>
            <p className="mt-3 text-2xl font-extrabold text-roast-950 tabular-nums">
              {formatVnd(sales?.current_cash_balance ?? 0)}
            </p>
            <Link
              to="/orders"
              className="mt-1 inline-flex items-center gap-1 text-xs font-semibold text-roast-700 hover:underline"
            >
              Xem sổ cái tiền mặt <ArrowRight className="h-3 w-3" />
            </Link>
          </div>
        </section>
      ) : (
        <section className="grid grid-cols-1 gap-4 sm:grid-cols-2">
          <div className="rounded-2xl border border-cream-200 bg-white p-5 shadow-xs">
            <span className="text-xs font-semibold text-espresso-500">Bàn đang phục vụ</span>
            <p className="mt-2 text-3xl font-extrabold text-espresso-950 tabular-nums">
              {data.open_tables_count ?? 0}
            </p>
          </div>
          <div className="rounded-2xl border border-cream-200 bg-white p-5 shadow-xs">
            <span className="text-xs font-semibold text-espresso-500">Món đang mở bán</span>
            <p className="mt-2 text-3xl font-extrabold text-espresso-950 tabular-nums">
              {data.active_products_count ?? 0}
            </p>
          </div>
        </section>
      )}

      {/* Quick Shortcuts */}
      <section className="grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-4">
        {canViewSales && (
          <>
            <Link
              to="/pos"
              className="group flex items-center gap-3 rounded-2xl border border-cream-200 bg-white p-4 shadow-xs transition hover:border-roast-400 hover:bg-roast-50/40"
            >
              <div className="flex h-10 w-10 items-center justify-center rounded-xl bg-roast-600 text-white">
                <ShoppingCart className="h-5 w-5" />
              </div>
              <div className="min-w-0 flex-1">
                <p className="text-sm font-bold text-espresso-950">Bán hàng POS</p>
                <p className="text-xs text-espresso-500">Gọi món &amp; VietQR</p>
              </div>
              <ArrowRight className="h-4 w-4 text-espresso-400 group-hover:text-roast-600" />
            </Link>

            <Link
              to="/tables"
              className="group flex items-center gap-3 rounded-2xl border border-cream-200 bg-white p-4 shadow-xs transition hover:border-roast-400 hover:bg-roast-50/40"
            >
              <div className="flex h-10 w-10 items-center justify-center rounded-xl bg-sky-600 text-white">
                <Grid2x2 className="h-5 w-5" />
              </div>
              <div className="min-w-0 flex-1">
                <p className="text-sm font-bold text-espresso-950">Sơ đồ bàn</p>
                <p className="text-xs text-espresso-500">Chuyển / Ghép / Tách</p>
              </div>
              <ArrowRight className="h-4 w-4 text-espresso-400 group-hover:text-sky-600" />
            </Link>

            <Link
              to="/orders"
              className="group flex items-center gap-3 rounded-2xl border border-cream-200 bg-white p-4 shadow-xs transition hover:border-roast-400 hover:bg-roast-50/40"
            >
              <div className="flex h-10 w-10 items-center justify-center rounded-xl bg-emerald-600 text-white">
                <Receipt className="h-5 w-5" />
              </div>
              <div className="min-w-0 flex-1">
                <p className="text-sm font-bold text-espresso-950">Hóa đơn &amp; Sổ két</p>
                <p className="text-xs text-espresso-500">In lại &amp; hoàn tiền</p>
              </div>
              <ArrowRight className="h-4 w-4 text-espresso-400 group-hover:text-emerald-600" />
            </Link>
          </>
        )}

        <Link
          to="/menu"
          className="group flex items-center gap-3 rounded-2xl border border-cream-200 bg-white p-4 shadow-xs transition hover:border-roast-400 hover:bg-roast-50/40"
        >
          <div className="flex h-10 w-10 items-center justify-center rounded-xl bg-espresso-900 text-cream-50">
            <Coffee className="h-5 w-5" />
          </div>
          <div className="min-w-0 flex-1">
            <p className="text-sm font-bold text-espresso-950">Thực đơn</p>
            <p className="text-xs text-espresso-500">
              {user?.role === 'barista' ? 'Báo tạm hết món nhanh' : 'Size, topping & giá'}
            </p>
          </div>
          <ArrowRight className="h-4 w-4 text-espresso-400 group-hover:text-espresso-900" />
        </Link>
      </section>

      {/* Charts & Top Selling */}
      {canViewSales && (
        <section className="grid grid-cols-1 gap-6 lg:grid-cols-12">
          {/* 7-day Revenue Chart */}
          <div className="rounded-2xl border border-cream-200 bg-white p-6 shadow-xs lg:col-span-7">
            <div className="mb-4 flex items-center justify-between">
              <div>
                <h3 className="text-base font-bold text-espresso-950">
                  Doanh thu 7 ngày gần nhất
                </h3>
                <p className="text-xs text-espresso-500">
                  Chỉ tính hóa đơn đã thanh toán (VNĐ)
                </p>
              </div>
            </div>
            <div className="h-64 w-full">
              <ResponsiveContainer width="100%" height="100%">
                <BarChart data={revenueSeries} margin={{ top: 8, right: 8, left: 0, bottom: 0 }}>
                  <XAxis
                    dataKey="label"
                    tick={{ fontSize: 12, fill: '#5c4033', fontWeight: 600 }}
                    axisLine={false}
                    tickLine={false}
                  />
                  <YAxis
                    tick={{ fontSize: 11, fill: '#765544' }}
                    axisLine={false}
                    tickLine={false}
                    tickFormatter={(v: number) =>
                      v >= 1_000_000 ? `${(v / 1_000_000).toFixed(1)}tr` : `${Math.round(v / 1000)}k`
                    }
                  />
                  <Tooltip
                    cursor={{ fill: '#f4eee4' }}
                    formatter={(val) => [formatVnd(Number(val) || 0), 'Doanh thu']}
                    contentStyle={{
                      borderRadius: '12px',
                      border: '1px solid #e8dfd1',
                      fontSize: '12px',
                    }}
                  />
                  <Bar dataKey="revenue" radius={[8, 8, 4, 4]} fill="#b45309" />
                </BarChart>
              </ResponsiveContainer>
            </div>
          </div>

          {/* Payment Method Breakdown */}
          <div className="rounded-2xl border border-cream-200 bg-white p-6 shadow-xs lg:col-span-5">
            <h3 className="text-base font-bold text-espresso-950">
              Cơ cấu thanh toán hôm nay
            </h3>
            <p className="text-xs text-espresso-500">Phân bổ theo phương thức thu tiền</p>

            {paymentSeries.length === 0 ? (
              <div className="flex h-52 items-center justify-center text-xs text-espresso-400">
                Chưa có giao dịch thanh toán nào hôm nay.
              </div>
            ) : (
              <div className="mt-3 flex flex-col items-center gap-4">
                <div className="h-44 w-full">
                  <ResponsiveContainer width="100%" height="100%">
                    <PieChart>
                      <Pie
                        data={paymentSeries}
                        dataKey="value"
                        nameKey="name"
                        innerRadius={48}
                        outerRadius={76}
                        paddingAngle={3}
                      >
                        {paymentSeries.map((entry) => (
                          <Cell key={entry.name} fill={entry.color} />
                        ))}
                      </Pie>
                      <Tooltip
                        formatter={(val) => [formatVnd(Number(val) || 0), 'Số tiền']}
                        contentStyle={{
                          borderRadius: '12px',
                          border: '1px solid #e8dfd1',
                          fontSize: '12px',
                        }}
                      />
                    </PieChart>
                  </ResponsiveContainer>
                </div>

                <div className="w-full space-y-2">
                  {paymentSeries.map((p) => (
                    <div
                      key={p.name}
                      className="flex items-center justify-between rounded-xl bg-cream-50 px-3 py-2 text-xs tabular-nums"
                    >
                      <span className="flex items-center gap-2 font-semibold text-espresso-800">
                        <span
                          className="h-2.5 w-2.5 rounded-full"
                          style={{ backgroundColor: p.color }}
                        />
                        {p.name} ({p.count})
                      </span>
                      <span className="font-bold text-espresso-950">{formatVnd(p.value)}</span>
                    </div>
                  ))}
                </div>
              </div>
            )}
          </div>

          {/* Top Products */}
          <div className="rounded-2xl border border-cream-200 bg-white p-6 shadow-xs lg:col-span-12">
            <div className="mb-3 flex items-center justify-between">
              <div>
                <h3 className="text-base font-bold text-espresso-950">
                  Top món bán chạy hôm nay
                </h3>
                <p className="text-xs text-espresso-500">
                  Xếp hạng theo doanh thu từ các hóa đơn đã thanh toán
                </p>
              </div>
            </div>

            {!sales || sales.top_products.length === 0 ? (
              <p className="py-8 text-center text-xs text-espresso-400">
                Chưa có dữ liệu món bán hôm nay. Hãy mở POS để tạo đơn hàng đầu tiên!
              </p>
            ) : (
              <div className="grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-4">
                {sales.top_products.map((item, idx) => (
                  <div
                    key={`${item.product_name}-${idx}`}
                    className="flex items-center justify-between rounded-2xl border border-cream-200 bg-cream-50/50 p-3.5"
                  >
                    <div className="flex items-center gap-3 min-w-0">
                      <span
                        className={`flex h-7 w-7 shrink-0 items-center justify-center rounded-lg text-xs font-extrabold ${
                          idx === 0
                            ? 'bg-roast-600 text-white'
                            : 'bg-cream-200 text-espresso-800'
                        }`}
                      >
                        {idx + 1}
                      </span>
                      <div className="min-w-0">
                        <p className="truncate text-xs font-bold text-espresso-950">
                          {item.product_name}
                        </p>
                        <p className="text-[11px] text-espresso-500 tabular-nums">
                          {item.quantity_sold} ly / phần
                        </p>
                      </div>
                    </div>
                    <span className="ml-2 shrink-0 text-xs font-extrabold text-roast-700 tabular-nums">
                      {formatVnd(item.revenue)}
                    </span>
                  </div>
                ))}
              </div>
            )}
          </div>
        </section>
      )}
    </div>
  );
}
