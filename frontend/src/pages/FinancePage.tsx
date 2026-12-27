import { useMemo, useState, type FormEvent } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import {
  ArrowLeftRight,
  BarChart3,
  Download,
  FileSpreadsheet,
  Pencil,
  Plus,
  Receipt,
  Sparkles,
  Trash2,
  TrendingDown,
  TrendingUp,
  Wallet,
  X,
  Clock,
  Users,
  CheckCircle2,
  AlertCircle,
  Search,
  RefreshCw,
} from 'lucide-react';
import {
  Bar,
  BarChart,
  CartesianGrid,
  ComposedChart,
  Legend,
  Line,
  ResponsiveContainer,
  Tooltip,
  XAxis,
  YAxis,
} from 'recharts';
import { api, ApiError } from '../api/client';
import type {
  CostType,
  ExpenseRow,
  ExportCsvReportType,
  FundAccount,
  FundTxCategory,
  FundTxType,
  MenuQuadrant,
} from '../types';
import {
  COST_TYPE_META,
  FUND_TX_CATEGORY_LABELS,
  FUND_TX_TYPE_META,
  MENU_QUADRANT_META,
  firstDayOfMonthInputValue,
  formatDateTimeVN,
  formatVnd,
  roleShortLabel,
  todayDateInputValue,
} from '../utils/format';

type FinanceTab = 'pnl' | 'cashbook' | 'expenses' | 'reports';

const EXPORT_BUTTONS: { key: ExportCsvReportType; label: string; desc: string }[] = [
  { key: 'pnl', label: 'Báo cáo P&L', desc: 'Lãi/Lỗ & Hòa vốn' },
  { key: 'orders', label: 'Đơn hàng', desc: 'Doanh thu & Giảm giá' },
  { key: 'cash_ledger', label: 'Sổ tiền mặt', desc: 'Lưu vết két từng HĐ' },
  { key: 'menu_engineering', label: 'Menu Engineering', desc: 'Ma trận lời/sản lượng' },
  { key: 'payables', label: 'Công nợ NCC', desc: 'Phải trả & Quá hạn' },
  { key: 'payroll', label: 'Bảng công / Lương', desc: 'Ước tính nhân sự' },
];

function daysAgoInputValue(days: number): string {
  const now = new Date();
  const vn = new Date(now.getTime() + 7 * 60 * 60 * 1000 - days * 86_400_000);
  return vn.toISOString().slice(0, 10);
}

const FUND_CARD_STYLE: Record<string, { border: string; iconBg: string; tag: string }> = {
  cash_drawer: {
    border: 'border-amber-200',
    iconBg: 'bg-amber-100 text-amber-800',
    tag: 'Két tại quầy',
  },
  main_cash: {
    border: 'border-emerald-200',
    iconBg: 'bg-emerald-100 text-emerald-800',
    tag: 'Quỹ tiền mặt tổng',
  },
  bank_account: {
    border: 'border-sky-200',
    iconBg: 'bg-sky-100 text-sky-800',
    tag: 'Ngân hàng VietQR',
  },
  ewallet: {
    border: 'border-violet-200',
    iconBg: 'bg-violet-100 text-violet-800',
    tag: 'Ví & Sàn giao hàng',
  },
};

export function FinancePage() {
  const qc = useQueryClient();
  const [tab, setTab] = useState<FinanceTab>('pnl');
  const [from, setFrom] = useState(firstDayOfMonthInputValue);
  const [to, setTo] = useState(todayDateInputValue);
  const [notice, setNotice] = useState<{ kind: 'ok' | 'err'; text: string } | null>(null);
  const [exporting, setExporting] = useState<ExportCsvReportType | null>(null);

  // Cashbook filters & modals
  const [txFundId, setTxFundId] = useState('');
  const [txType, setTxType] = useState<FundTxType | ''>('');
  const [txCategory, setTxCategory] = useState<FundTxCategory | ''>('');
  const [txSearch, setTxSearch] = useState('');
  const [txPage, setTxPage] = useState(1);
  const [showTransfer, setShowTransfer] = useState(false);
  const [showManualTx, setShowManualTx] = useState(false);

  // Expense filters & modals
  const [expCostType, setExpCostType] = useState<CostType | ''>('');
  const [expCategoryId, setExpCategoryId] = useState('');
  const [expSearch, setExpSearch] = useState('');
  const [expPage, setExpPage] = useState(1);
  const [editingExpense, setEditingExpense] = useState<ExpenseRow | null>(null);
  const [showExpenseModal, setShowExpenseModal] = useState(false);
  const [showCategoryModal, setShowCategoryModal] = useState(false);

  const showMsg = (kind: 'ok' | 'err', text: string) => {
    setNotice({ kind, text });
    window.setTimeout(() => {
      setNotice((prev) => (prev?.text === text ? null : prev));
    }, 4500);
  };

  const handleExport = async (report: ExportCsvReportType) => {
    setExporting(report);
    try {
      await api.downloadReportCsv(report, from, to);
      showMsg('ok', `Đã xuất báo cáo CSV (${report}) thành công.`);
    } catch (e) {
      showMsg('err', e instanceof ApiError ? e.message : 'Không thể xuất file CSV.');
    } finally {
      setExporting(null);
    }
  };

  const setPresetRange = (preset: 'today' | '7d' | 'month') => {
    const t = todayDateInputValue();
    if (preset === 'today') {
      setFrom(t);
      setTo(t);
    } else if (preset === '7d') {
      setFrom(daysAgoInputValue(6));
      setTo(t);
    } else {
      setFrom(firstDayOfMonthInputValue());
      setTo(t);
    }
  };

  // Queries
  const fundsQuery = useQuery({
    queryKey: ['finance', 'fund-accounts'],
    queryFn: api.listFundAccounts,
  });

  const categoriesQuery = useQuery({
    queryKey: ['finance', 'expense-categories'],
    queryFn: api.listExpenseCategories,
  });

  const pnlQuery = useQuery({
    queryKey: ['finance', 'pnl', from, to],
    queryFn: () => api.getPnl({ from, to }),
    enabled: tab === 'pnl',
  });

  const txQuery = useQuery({
    queryKey: ['finance', 'transactions', txFundId, txType, txCategory, txSearch, from, to, txPage],
    queryFn: () =>
      api.listFinancialTransactions({
        fund_account_id: txFundId || undefined,
        tx_type: txType || undefined,
        category: txCategory || undefined,
        search: txSearch || undefined,
        from,
        to,
        page: txPage,
        page_size: 25,
      }),
    enabled: tab === 'cashbook',
  });

  const expensesQuery = useQuery({
    queryKey: ['finance', 'expenses', expCostType, expCategoryId, expSearch, from, to, expPage],
    queryFn: () =>
      api.listExpenses({
        cost_type: expCostType || undefined,
        category_id: expCategoryId || undefined,
        search: expSearch || undefined,
        from,
        to,
        page: expPage,
        page_size: 25,
      }),
    enabled: tab === 'expenses',
  });

  const menuEngQuery = useQuery({
    queryKey: ['reports', 'menu-engineering', from, to],
    queryFn: () => api.getMenuEngineering({ from, to }),
    enabled: tab === 'reports',
  });

  const hourlyQuery = useQuery({
    queryKey: ['reports', 'hourly-sales', from, to],
    queryFn: () => api.getHourlySales({ from, to }),
    enabled: tab === 'reports',
  });

  const staffPerfQuery = useQuery({
    queryKey: ['reports', 'staff-performance', from, to],
    queryFn: () => api.getStaffPerformance({ from, to }),
    enabled: tab === 'reports',
  });

  const totalCashOnHand = useMemo(
    () => (fundsQuery.data ?? []).reduce((sum, a) => sum + a.current_balance, 0),
    [fundsQuery.data],
  );

  const deleteExpenseMut = useMutation({
    mutationFn: (id: string) => api.deleteExpense(id),
    onSuccess: (deleted) => {
      qc.invalidateQueries({ queryKey: ['finance'] });
      showMsg(
        'ok',
        deleted.fund_account_id
          ? `Đã xóa phiếu chi ${deleted.expense_code} và hoàn ${formatVnd(deleted.amount)} về quỹ.`
          : `Đã xóa phiếu chi ${deleted.expense_code}.`,
      );
    },
    onError: (e) => showMsg('err', e instanceof ApiError ? e.message : 'Xóa chi phí thất bại.'),
  });

  const refreshAll = () => {
    qc.invalidateQueries({ queryKey: ['finance'] });
    qc.invalidateQueries({ queryKey: ['reports'] });
  };

  return (
    <div className="space-y-5">
      {/* Notice Toast */}
      {notice && (
        <div
          className={`flex items-center gap-2.5 rounded-xl border px-4 py-3 text-sm font-medium ${
            notice.kind === 'ok'
              ? 'border-emerald-200 bg-emerald-50 text-emerald-800'
              : 'border-rose-200 bg-rose-50 text-rose-800'
          }`}
        >
          {notice.kind === 'ok' ? (
            <CheckCircle2 className="h-4 w-4 shrink-0" />
          ) : (
            <AlertCircle className="h-4 w-4 shrink-0" />
          )}
          <span className="flex-1">{notice.text}</span>
          <button
            type="button"
            onClick={() => setNotice(null)}
            className="rounded-lg p-1 opacity-70 hover:opacity-100"
          >
            <X className="h-4 w-4" />
          </button>
        </div>
      )}

      {/* Top Toolbar: Tabs + Date Range */}
      <div className="flex flex-col gap-3 rounded-2xl border border-cream-200 bg-white p-4 shadow-xs xl:flex-row xl:items-center xl:justify-between">
        <div className="flex flex-wrap gap-1.5">
          {[
            { id: 'pnl' as const, label: 'Báo cáo P&L & Hòa vốn', icon: TrendingUp },
            { id: 'cashbook' as const, label: 'Sổ quỹ & Dòng tiền', icon: Wallet },
            { id: 'expenses' as const, label: 'Chi phí vận hành', icon: Receipt },
            { id: 'reports' as const, label: 'Báo cáo chuyên sâu', icon: BarChart3 },
          ].map((t) => {
            const Icon = t.icon;
            const active = tab === t.id;
            return (
              <button
                key={t.id}
                type="button"
                onClick={() => setTab(t.id)}
                className={`inline-flex items-center gap-2 rounded-xl px-3.5 py-2 text-xs font-semibold transition sm:text-sm ${
                  active
                    ? 'bg-espresso-900 text-cream-50 shadow-sm'
                    : 'bg-cream-100 text-espresso-700 hover:bg-cream-200'
                }`}
              >
                <Icon className="h-4 w-4" />
                {t.label}
              </button>
            );
          })}
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <div className="flex rounded-xl bg-cream-100 p-1">
            {[
              { k: 'today' as const, label: 'Hôm nay' },
              { k: '7d' as const, label: '7 ngày' },
              { k: 'month' as const, label: 'Tháng này' },
            ].map((p) => (
              <button
                key={p.k}
                type="button"
                onClick={() => setPresetRange(p.k)}
                className="rounded-lg px-2.5 py-1 text-xs font-semibold text-espresso-700 transition hover:bg-white hover:shadow-xs"
              >
                {p.label}
              </button>
            ))}
          </div>
          <input
            type="date"
            value={from}
            onChange={(e) => {
              setFrom(e.target.value);
              setTxPage(1);
              setExpPage(1);
            }}
            className="rounded-xl border border-cream-300 bg-cream-50 px-2.5 py-1.5 text-xs font-medium text-espresso-900 outline-none focus:border-roast-500"
          />
          <span className="text-xs text-espresso-400">→</span>
          <input
            type="date"
            value={to}
            onChange={(e) => {
              setTo(e.target.value);
              setTxPage(1);
              setExpPage(1);
            }}
            className="rounded-xl border border-cream-300 bg-cream-50 px-2.5 py-1.5 text-xs font-medium text-espresso-900 outline-none focus:border-roast-500"
          />
          <button
            type="button"
            onClick={refreshAll}
            className="rounded-xl border border-cream-300 bg-white p-2 text-espresso-600 transition hover:bg-cream-100"
            title="Làm mới dữ liệu"
          >
            <RefreshCw className="h-4 w-4" />
          </button>
        </div>
      </div>

      {/* ========================= TAB 1: P&L STATEMENT ========================= */}
      {tab === 'pnl' && (
        <div className="space-y-5">
          {pnlQuery.isLoading ? (
            <div className="rounded-2xl border border-cream-200 bg-white p-10 text-center text-sm text-espresso-500">
              Đang tổng hợp báo cáo Lãi/Lỗ P&amp;L…
            </div>
          ) : pnlQuery.data ? (
            <>
              {/* KPI Row */}
              <div className="grid grid-cols-1 gap-4 sm:grid-cols-2 xl:grid-cols-4">
                <div className="rounded-2xl border border-cream-200 bg-white p-5 shadow-xs">
                  <p className="text-xs font-semibold text-espresso-500 uppercase">Doanh thu thuần</p>
                  <p className="mt-2 text-2xl font-bold text-espresso-950 tabular-nums">
                    {formatVnd(pnlQuery.data.net_revenue)}
                  </p>
                  <p className="mt-1 text-xs text-espresso-500">
                    Gộp: {formatVnd(pnlQuery.data.gross_sales)} · {pnlQuery.data.paid_orders_count} đơn
                  </p>
                </div>

                <div className="rounded-2xl border border-emerald-200 bg-emerald-50/40 p-5 shadow-xs">
                  <div className="flex items-center justify-between">
                    <p className="text-xs font-semibold text-emerald-700 uppercase">Lợi nhuận gộp</p>
                    <span className="rounded-full bg-emerald-100 px-2 py-0.5 text-xs font-bold text-emerald-800">
                      {pnlQuery.data.gross_margin_percent.toFixed(1)}%
                    </span>
                  </div>
                  <p className="mt-2 text-2xl font-bold text-emerald-950 tabular-nums">
                    {formatVnd(pnlQuery.data.gross_profit)}
                  </p>
                  <p className="mt-1 text-xs text-emerald-700">
                    COGS: {formatVnd(pnlQuery.data.total_cogs)} (Hao hụt: {formatVnd(pnlQuery.data.inventory_waste_cost)})
                  </p>
                </div>

                <div className="rounded-2xl border border-amber-200 bg-amber-50/40 p-5 shadow-xs">
                  <p className="text-xs font-semibold text-amber-800 uppercase">Tổng chi phí (OPEX)</p>
                  <p className="mt-2 text-2xl font-bold text-amber-950 tabular-nums">
                    {formatVnd(pnlQuery.data.total_opex)}
                  </p>
                  <p className="mt-1 text-xs text-amber-800">
                    Định phí: {formatVnd(pnlQuery.data.fixed_expenses)} · Biến phí: {formatVnd(pnlQuery.data.variable_expenses)}
                  </p>
                </div>

                <div
                  className={`rounded-2xl border p-5 shadow-xs ${
                    pnlQuery.data.net_profit >= 0
                      ? 'border-sky-200 bg-sky-50/50'
                      : 'border-rose-200 bg-rose-50/60'
                  }`}
                >
                  <div className="flex items-center justify-between">
                    <p
                      className={`text-xs font-semibold uppercase ${
                        pnlQuery.data.net_profit >= 0 ? 'text-sky-700' : 'text-rose-700'
                      }`}
                    >
                      Lợi nhuận ròng
                    </p>
                    <span
                      className={`inline-flex items-center gap-1 rounded-full px-2 py-0.5 text-xs font-bold ${
                        pnlQuery.data.net_profit >= 0
                          ? 'bg-sky-100 text-sky-800'
                          : 'bg-rose-100 text-rose-800'
                      }`}
                    >
                      {pnlQuery.data.net_profit >= 0 ? (
                        <TrendingUp className="h-3 w-3" />
                      ) : (
                        <TrendingDown className="h-3 w-3" />
                      )}
                      {pnlQuery.data.net_margin_percent.toFixed(1)}%
                    </span>
                  </div>
                  <p
                    className={`mt-2 text-2xl font-bold tabular-nums ${
                      pnlQuery.data.net_profit >= 0 ? 'text-sky-950' : 'text-rose-900'
                    }`}
                  >
                    {formatVnd(pnlQuery.data.net_profit)}
                  </p>
                  <p className="mt-1 text-xs text-espresso-600">
                    Hòa vốn/kỳ: <strong className="tabular-nums">{formatVnd(pnlQuery.data.break_even_revenue)}</strong>
                    {pnlQuery.data.daily_break_even_revenue > 0 && (
                      <> ({formatVnd(pnlQuery.data.daily_break_even_revenue)}/ngày)</>
                    )}
                  </p>
                </div>
              </div>

              {/* Break-even Progress Banner */}
              <div className="rounded-2xl border border-cream-200 bg-white p-5 shadow-xs">
                <div className="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
                  <div>
                    <h3 className="text-sm font-bold text-espresso-950">
                      Phân tích Điểm hòa vốn (Break-even Analysis)
                    </h3>
                    <p className="text-xs text-espresso-500">
                      Tỷ suất số dư đảm phí (Contribution Margin Ratio):{' '}
                      <strong className="text-espresso-800">
                        {pnlQuery.data.contribution_margin_ratio.toFixed(1)}%
                      </strong>{' '}
                      · Số dư đảm phí: <strong className="tabular-nums">{formatVnd(pnlQuery.data.contribution_margin)}</strong>
                      {' '}· Lương ước tính chấm công (tham chiếu):{' '}
                      <strong className="tabular-nums">{formatVnd(pnlQuery.data.estimated_payroll)}</strong>
                    </p>
                  </div>
                  <button
                    type="button"
                    onClick={() => handleExport('pnl')}
                    disabled={exporting === 'pnl'}
                    className="inline-flex shrink-0 items-center gap-2 rounded-xl bg-roast-600 px-4 py-2 text-xs font-semibold text-white transition hover:bg-roast-700 disabled:opacity-60"
                  >
                    <Download className="h-4 w-4" />
                    {exporting === 'pnl' ? 'Đang xuất…' : 'Xuất CSV P&L'}
                  </button>
                </div>
                {pnlQuery.data.break_even_revenue > 0 && (
                  <div className="mt-3">
                    <div className="mb-1 flex justify-between text-xs font-medium text-espresso-600">
                      <span>Tiến độ đạt điểm hòa vốn</span>
                      <span className="tabular-nums">
                        {Math.min(
                          100,
                          Math.round(
                            (pnlQuery.data.net_revenue / pnlQuery.data.break_even_revenue) * 100,
                          ),
                        )}
                        % ({formatVnd(pnlQuery.data.net_revenue)} / {formatVnd(pnlQuery.data.break_even_revenue)})
                      </span>
                    </div>
                    <div className="h-2.5 overflow-hidden rounded-full bg-cream-200">
                      <div
                        className={`h-full rounded-full transition-all ${
                          pnlQuery.data.net_revenue >= pnlQuery.data.break_even_revenue
                            ? 'bg-emerald-500'
                            : 'bg-amber-500'
                        }`}
                        style={{
                          width: `${Math.min(
                            100,
                            Math.max(
                              0,
                              (pnlQuery.data.net_revenue / pnlQuery.data.break_even_revenue) * 100,
                            ),
                          )}%`,
                        }}
                      />
                    </div>
                  </div>
                )}
              </div>

              {/* Chart + Statement Table */}
              <div className="grid grid-cols-1 gap-5 xl:grid-cols-12">
                {/* Daily P&L Chart */}
                <div className="rounded-2xl border border-cream-200 bg-white p-5 shadow-xs xl:col-span-7">
                  <h3 className="mb-4 text-sm font-bold text-espresso-950">
                    Biểu đồ Doanh thu, Giá vốn, OPEX &amp; Lãi ròng theo ngày
                  </h3>
                  <div className="h-80 w-full">
                    <ResponsiveContainer width="100%" height="100%">
                      <ComposedChart data={pnlQuery.data.daily_series}>
                        <CartesianGrid strokeDasharray="3 3" stroke="#f0e8dc" />
                        <XAxis
                          dataKey="date"
                          tick={{ fontSize: 11, fill: '#6b5344' }}
                          tickFormatter={(d: string) => d.slice(5)}
                        />
                        <YAxis
                          tick={{ fontSize: 11, fill: '#6b5344' }}
                          tickFormatter={(v: number) =>
                            Math.abs(v) >= 1_000_000
                              ? `${(v / 1_000_000).toFixed(1)}tr`
                              : `${Math.round(v / 1000)}k`
                          }
                        />
                        <Tooltip
                          formatter={(val: unknown) => formatVnd(Number(val ?? 0))}
                          labelFormatter={(l: unknown) => `Ngày ${String(l)}`}
                        />
                        <Legend wrapperStyle={{ fontSize: 12 }} />
                        <Bar dataKey="net_revenue" name="DT thuần" fill="#0284c7" radius={[4, 4, 0, 0]} />
                        <Bar dataKey="total_cogs" name="Giá vốn (COGS)" fill="#f59e0b" radius={[4, 4, 0, 0]} />
                        <Bar dataKey="opex" name="Chi phí (OPEX)" fill="#e11d48" radius={[4, 4, 0, 0]} />
                        <Line
                          type="monotone"
                          dataKey="net_profit"
                          name="Lợi nhuận ròng"
                          stroke="#059669"
                          strokeWidth={2.5}
                          dot={{ r: 3 }}
                        />
                      </ComposedChart>
                    </ResponsiveContainer>
                  </div>
                </div>

                {/* Accounting P&L Statement Table */}
                <div className="rounded-2xl border border-cream-200 bg-white p-5 shadow-xs xl:col-span-5">
                  <h3 className="mb-3 text-sm font-bold text-espresso-950">
                    Báo cáo Kết quả Kinh doanh (P&amp;L Statement)
                  </h3>
                  <div className="divide-y divide-cream-100 text-sm">
                    <PnlLine label="1. Doanh thu gộp (Gross Sales)" value={pnlQuery.data.gross_sales} bold />
                    <PnlLine label="  (−) Giảm giá thủ công" value={-pnlQuery.data.manual_discounts} muted />
                    <PnlLine label="  (−) Giảm giá khuyến mãi (KM)" value={-pnlQuery.data.promotion_discounts} muted />
                    <PnlLine label="  (−) Giảm giá đổi điểm" value={-pnlQuery.data.points_discounts} muted />
                    <PnlLine label="2. Doanh thu thuần (Net Revenue)" value={pnlQuery.data.net_revenue} bold highlight="bg-sky-50/70" />
                    <PnlLine label="  (−) Giá vốn bán hàng (COGS Snapshot)" value={-pnlQuery.data.cogs_from_sales} muted />
                    <PnlLine label="  (−) Hao hụt hủy & kiểm kho âm" value={-pnlQuery.data.inventory_waste_cost} muted />
                    <PnlLine
                      label={`3. Lợi nhuận gộp (${pnlQuery.data.gross_margin_percent.toFixed(1)}%)`}
                      value={pnlQuery.data.gross_profit}
                      bold
                      highlight="bg-emerald-50/70"
                    />
                    <PnlLine label="  (−) Định phí (Fixed OPEX)" value={-pnlQuery.data.fixed_expenses} />
                    <PnlLine label="  (−) Biến phí (Variable OPEX)" value={-pnlQuery.data.variable_expenses} />
                    {pnlQuery.data.expense_breakdown.map((b) => (
                      <PnlLine
                        key={`${b.category_id}-${b.cost_type}`}
                        label={`     • ${b.category_name} (${b.cost_type === 'fixed' ? 'Định' : 'Biến'})`}
                        value={-b.amount}
                        muted
                        small
                      />
                    ))}
                    <PnlLine
                      label={`4. Lợi nhuận ròng (${pnlQuery.data.net_margin_percent.toFixed(1)}%)`}
                      value={pnlQuery.data.net_profit}
                      bold
                      highlight={pnlQuery.data.net_profit >= 0 ? 'bg-sky-50' : 'bg-rose-50'}
                    />
                    <div className="pt-2.5 text-xs text-espresso-500">
                      <div className="flex justify-between py-0.5">
                        <span>Hoàn tiền tham chiếu ({pnlQuery.data.refunded_orders_count} đơn)</span>
                        <span className="tabular-nums">{formatVnd(pnlQuery.data.refunded_amount)}</span>
                      </div>
                      <div className="flex justify-between py-0.5">
                        <span>VAT đã thu (tham chiếu)</span>
                        <span className="tabular-nums">{formatVnd(pnlQuery.data.vat_collected)}</span>
                      </div>
                      <div className="flex justify-between py-0.5">
                        <span>Lương ước tính từ chấm công (tách riêng)</span>
                        <span className="tabular-nums">{formatVnd(pnlQuery.data.estimated_payroll)}</span>
                      </div>
                    </div>
                  </div>
                </div>
              </div>
            </>
          ) : (
            <div className="rounded-2xl border border-rose-200 bg-rose-50 p-6 text-sm text-rose-700">
              Không thể tải báo cáo P&amp;L.
            </div>
          )}
        </div>
      )}

      {/* ========================= TAB 2: CASHBOOK & FUNDS ========================= */}
      {tab === 'cashbook' && (
        <div className="space-y-5">
          {/* Fund Balance Cards */}
          <div className="grid grid-cols-1 gap-4 sm:grid-cols-2 xl:grid-cols-4">
            {(fundsQuery.data ?? []).map((acc) => {
              const style = FUND_CARD_STYLE[acc.account_type] ?? FUND_CARD_STYLE.main_cash;
              return (
                <div
                  key={acc.id}
                  onClick={() => {
                    setTxFundId((prev) => (prev === acc.id ? '' : acc.id));
                    setTxPage(1);
                  }}
                  className={`cursor-pointer rounded-2xl border bg-white p-5 shadow-xs transition hover:shadow-md ${
                    txFundId === acc.id ? 'ring-2 ring-roast-500 ' + style.border : style.border
                  }`}
                >
                  <div className="flex items-start justify-between gap-2">
                    <div className={`flex h-9 w-9 items-center justify-center rounded-xl ${style.iconBg}`}>
                      <Wallet className="h-4 w-4" />
                    </div>
                    <span className="rounded-full bg-cream-100 px-2 py-0.5 text-[10px] font-semibold text-espresso-600">
                      {acc.code}
                    </span>
                  </div>
                  <p className="mt-3 text-sm font-semibold text-espresso-800">{acc.name}</p>
                  <p
                    className={`mt-1 text-2xl font-bold tabular-nums ${
                      acc.current_balance < 0 ? 'text-rose-700' : 'text-espresso-950'
                    }`}
                  >
                    {formatVnd(acc.current_balance)}
                  </p>
                  <p className="mt-1 text-[11px] text-espresso-500">
                    Số dư đầu: {formatVnd(acc.opening_balance)}
                  </p>
                </div>
              );
            })}
          </div>

          {/* Actions + Summary */}
          <div className="flex flex-col gap-3 rounded-2xl border border-cream-200 bg-white p-4 shadow-xs lg:flex-row lg:items-center lg:justify-between">
            <div className="flex flex-wrap items-center gap-4 text-sm">
              <div>
                <span className="text-xs text-espresso-500">Tổng tiền thực có: </span>
                <strong className="text-espresso-950 tabular-nums">{formatVnd(totalCashOnHand)}</strong>
              </div>
              {txQuery.data && (
                <>
                  <div>
                    <span className="text-xs text-emerald-700">Thu trong kỳ: </span>
                    <strong className="text-emerald-800 tabular-nums">
                      +{formatVnd(txQuery.data.total_inflow)}
                    </strong>
                  </div>
                  <div>
                    <span className="text-xs text-rose-700">Chi trong kỳ: </span>
                    <strong className="text-rose-800 tabular-nums">
                      -{formatVnd(txQuery.data.total_outflow)}
                    </strong>
                  </div>
                </>
              )}
            </div>
            <div className="flex flex-wrap gap-2">
              <button
                type="button"
                onClick={() => setShowTransfer(true)}
                className="inline-flex items-center gap-2 rounded-xl bg-espresso-900 px-3.5 py-2 text-xs font-semibold text-cream-50 transition hover:bg-espresso-800"
              >
                <ArrowLeftRight className="h-4 w-4" />
                Chuyển quỹ nội bộ
              </button>
              <button
                type="button"
                onClick={() => setShowManualTx(true)}
                className="inline-flex items-center gap-2 rounded-xl bg-roast-600 px-3.5 py-2 text-xs font-semibold text-white transition hover:bg-roast-700"
              >
                <Plus className="h-4 w-4" />
                Thu / Chi thủ công
              </button>
            </div>
          </div>

          {/* Filter & Ledger Table */}
          <div className="rounded-2xl border border-cream-200 bg-white shadow-xs">
            <div className="flex flex-wrap items-center gap-2 border-b border-cream-200 p-4">
              <div className="relative min-w-[200px] flex-1">
                <Search className="pointer-events-none absolute top-1/2 left-3 h-4 w-4 -translate-y-1/2 text-espresso-400" />
                <input
                  value={txSearch}
                  onChange={(e) => {
                    setTxSearch(e.target.value);
                    setTxPage(1);
                  }}
                  placeholder="Tìm ghi chú, quỹ, nhân viên…"
                  className="w-full rounded-xl border border-cream-300 bg-cream-50 py-1.5 pr-3 pl-9 text-sm outline-none focus:border-roast-500"
                />
              </div>
              <select
                value={txFundId}
                onChange={(e) => {
                  setTxFundId(e.target.value);
                  setTxPage(1);
                }}
                className="rounded-xl border border-cream-300 bg-cream-50 px-3 py-1.5 text-xs font-medium outline-none"
              >
                <option value="">Tất cả tài khoản quỹ</option>
                {(fundsQuery.data ?? []).map((f) => (
                  <option key={f.id} value={f.id}>
                    {f.name}
                  </option>
                ))}
              </select>
              <select
                value={txType}
                onChange={(e) => {
                  setTxType(e.target.value as FundTxType | '');
                  setTxPage(1);
                }}
                className="rounded-xl border border-cream-300 bg-cream-50 px-3 py-1.5 text-xs font-medium outline-none"
              >
                <option value="">Tất cả loại GD</option>
                {Object.entries(FUND_TX_TYPE_META).map(([k, v]) => (
                  <option key={k} value={k}>
                    {v.label}
                  </option>
                ))}
              </select>
              <select
                value={txCategory}
                onChange={(e) => {
                  setTxCategory(e.target.value as FundTxCategory | '');
                  setTxPage(1);
                }}
                className="rounded-xl border border-cream-300 bg-cream-50 px-3 py-1.5 text-xs font-medium outline-none"
              >
                <option value="">Tất cả danh mục</option>
                {Object.entries(FUND_TX_CATEGORY_LABELS).map(([k, label]) => (
                  <option key={k} value={k}>
                    {label}
                  </option>
                ))}
              </select>
            </div>

            <div className="overflow-x-auto">
              <table className="min-w-full divide-y divide-cream-100 text-sm">
                <thead className="bg-cream-50 text-left text-xs font-semibold text-espresso-600">
                  <tr>
                    <th className="px-4 py-3">Thời gian</th>
                    <th className="px-4 py-3">Tài khoản quỹ</th>
                    <th className="px-4 py-3">Loại / Nguồn</th>
                    <th className="px-4 py-3">Nội dung</th>
                    <th className="px-4 py-3 text-right">Số tiền</th>
                    <th className="px-4 py-3 text-right">Số dư sau GD</th>
                    <th className="px-4 py-3">Người thực hiện</th>
                  </tr>
                </thead>
                <tbody className="divide-y divide-cream-100">
                  {(txQuery.data?.items ?? []).length === 0 ? (
                    <tr>
                      <td colSpan={7} className="px-4 py-8 text-center text-sm text-espresso-500">
                        Chưa có giao dịch sổ quỹ nào trong bộ lọc này.
                      </td>
                    </tr>
                  ) : (
                    (txQuery.data?.items ?? []).map((tx) => {
                      const meta = FUND_TX_TYPE_META[tx.tx_type];
                      return (
                        <tr key={tx.id} className="hover:bg-cream-50/60">
                          <td className="whitespace-nowrap px-4 py-3 text-xs text-espresso-600 tabular-nums">
                            <div>{tx.tx_date}</div>
                            <div className="text-[11px] text-espresso-400">
                              {formatDateTimeVN(tx.created_at).slice(0, 8)}
                            </div>
                          </td>
                          <td className="px-4 py-3 text-xs font-semibold text-espresso-900">
                            {tx.fund_account_name}
                          </td>
                          <td className="px-4 py-3">
                            <span className={`inline-flex rounded-full px-2 py-0.5 text-[11px] font-semibold ${meta.badgeClass}`}>
                              {meta.label}
                            </span>
                            <div className="mt-0.5 text-[11px] text-espresso-500">
                              {FUND_TX_CATEGORY_LABELS[tx.category] ?? tx.category}
                            </div>
                          </td>
                          <td className="max-w-xs px-4 py-3 text-xs text-espresso-700">{tx.note}</td>
                          <td
                            className={`whitespace-nowrap px-4 py-3 text-right font-semibold tabular-nums ${
                              meta.sign === '+' ? 'text-emerald-700' : 'text-rose-700'
                            }`}
                          >
                            {meta.sign}
                            {formatVnd(tx.amount)}
                          </td>
                          <td className="whitespace-nowrap px-4 py-3 text-right text-xs font-medium text-espresso-800 tabular-nums">
                            {formatVnd(tx.balance_after)}
                          </td>
                          <td className="px-4 py-3 text-xs text-espresso-600">
                            {tx.created_by_name ?? 'Hệ thống'}
                          </td>
                        </tr>
                      );
                    })
                  )}
                </tbody>
              </table>
            </div>
            {txQuery.data && txQuery.data.total > txQuery.data.page_size && (
              <PaginationBar
                page={txPage}
                pageSize={txQuery.data.page_size}
                total={txQuery.data.total}
                onChange={setTxPage}
              />
            )}
          </div>
        </div>
      )}

      {/* ========================= TAB 3: OPERATING EXPENSES ========================= */}
      {tab === 'expenses' && (
        <div className="space-y-5">
          {/* Expense Summary */}
          <div className="grid grid-cols-1 gap-4 sm:grid-cols-3">
            <div className="rounded-2xl border border-cream-200 bg-white p-4 shadow-xs">
              <p className="text-xs font-semibold text-espresso-500 uppercase">Tổng phiếu chi (theo lọc)</p>
              <p className="mt-1 text-2xl font-bold text-espresso-950 tabular-nums">
                {formatVnd(expensesQuery.data?.total_amount ?? 0)}
              </p>
            </div>
            <div className="rounded-2xl border border-indigo-200 bg-indigo-50/40 p-4 shadow-xs">
              <p className="text-xs font-semibold text-indigo-700 uppercase">Định phí (Fixed)</p>
              <p className="mt-1 text-2xl font-bold text-indigo-950 tabular-nums">
                {formatVnd(expensesQuery.data?.fixed_total ?? 0)}
              </p>
            </div>
            <div className="rounded-2xl border border-amber-200 bg-amber-50/40 p-4 shadow-xs">
              <p className="text-xs font-semibold text-amber-800 uppercase">Biến phí (Variable)</p>
              <p className="mt-1 text-2xl font-bold text-amber-950 tabular-nums">
                {formatVnd(expensesQuery.data?.variable_total ?? 0)}
              </p>
            </div>
          </div>

          <div className="rounded-2xl border border-cream-200 bg-white shadow-xs">
            <div className="flex flex-wrap items-center justify-between gap-2 border-b border-cream-200 p-4">
              <div className="flex flex-wrap items-center gap-2">
                <div className="relative min-w-[200px]">
                  <Search className="pointer-events-none absolute top-1/2 left-3 h-4 w-4 -translate-y-1/2 text-espresso-400" />
                  <input
                    value={expSearch}
                    onChange={(e) => {
                      setExpSearch(e.target.value);
                      setExpPage(1);
                    }}
                    placeholder="Tìm mã phiếu, tiêu đề…"
                    className="w-full rounded-xl border border-cream-300 bg-cream-50 py-1.5 pr-3 pl-9 text-sm outline-none focus:border-roast-500"
                  />
                </div>
                <select
                  value={expCostType}
                  onChange={(e) => {
                    setExpCostType(e.target.value as CostType | '');
                    setExpPage(1);
                  }}
                  className="rounded-xl border border-cream-300 bg-cream-50 px-3 py-1.5 text-xs font-medium outline-none"
                >
                  <option value="">Định &amp; Biến phí</option>
                  <option value="fixed">Định phí</option>
                  <option value="variable">Biến phí</option>
                </select>
                <select
                  value={expCategoryId}
                  onChange={(e) => {
                    setExpCategoryId(e.target.value);
                    setExpPage(1);
                  }}
                  className="rounded-xl border border-cream-300 bg-cream-50 px-3 py-1.5 text-xs font-medium outline-none"
                >
                  <option value="">Tất cả danh mục</option>
                  {(categoriesQuery.data ?? []).map((c) => (
                    <option key={c.id} value={c.id}>
                      {c.name}
                    </option>
                  ))}
                </select>
              </div>
              <div className="flex gap-2">
                <button
                  type="button"
                  onClick={() => setShowCategoryModal(true)}
                  className="inline-flex items-center gap-1.5 rounded-xl border border-cream-300 bg-cream-50 px-3 py-2 text-xs font-semibold text-espresso-800 hover:bg-cream-100"
                >
                  <Plus className="h-3.5 w-3.5" />
                  Danh mục chi
                </button>
                <button
                  type="button"
                  onClick={() => {
                    setEditingExpense(null);
                    setShowExpenseModal(true);
                  }}
                  className="inline-flex items-center gap-1.5 rounded-xl bg-roast-600 px-3.5 py-2 text-xs font-semibold text-white hover:bg-roast-700"
                >
                  <Plus className="h-4 w-4" />
                  Lập phiếu chi
                </button>
              </div>
            </div>

            <div className="overflow-x-auto">
              <table className="min-w-full divide-y divide-cream-100 text-sm">
                <thead className="bg-cream-50 text-left text-xs font-semibold text-espresso-600">
                  <tr>
                    <th className="px-4 py-3">Mã / Ngày</th>
                    <th className="px-4 py-3">Nội dung chi phí</th>
                    <th className="px-4 py-3">Danh mục / Loại</th>
                    <th className="px-4 py-3">Nguồn quỹ</th>
                    <th className="px-4 py-3">Phân bổ / Định kỳ</th>
                    <th className="px-4 py-3 text-right">Số tiền</th>
                    <th className="px-4 py-3 text-right">Thao tác</th>
                  </tr>
                </thead>
                <tbody className="divide-y divide-cream-100">
                  {(expensesQuery.data?.items ?? []).length === 0 ? (
                    <tr>
                      <td colSpan={7} className="px-4 py-8 text-center text-sm text-espresso-500">
                        Chưa có phiếu chi phí vận hành nào trong khoảng ngày này.
                      </td>
                    </tr>
                  ) : (
                    (expensesQuery.data?.items ?? []).map((exp) => (
                      <tr key={exp.id} className="hover:bg-cream-50/60">
                        <td className="whitespace-nowrap px-4 py-3 text-xs">
                          <div className="font-semibold text-espresso-900">{exp.expense_code}</div>
                          <div className="text-espresso-500">{exp.expense_date}</div>
                        </td>
                        <td className="px-4 py-3">
                          <div className="font-medium text-espresso-900">{exp.title}</div>
                          {exp.note && <div className="text-xs text-espresso-500">{exp.note}</div>}
                        </td>
                        <td className="px-4 py-3 text-xs">
                          <div className="font-medium text-espresso-800">{exp.category_name}</div>
                          <span
                            className={`mt-0.5 inline-flex rounded-full px-2 py-0.5 text-[10px] font-semibold ${
                              COST_TYPE_META[exp.cost_type].badgeClass
                            }`}
                          >
                            {COST_TYPE_META[exp.cost_type].label}
                          </span>
                        </td>
                        <td className="px-4 py-3 text-xs text-espresso-700">
                          {exp.fund_account_name ?? <span className="text-espresso-400">Không trừ quỹ</span>}
                        </td>
                        <td className="px-4 py-3 text-xs text-espresso-600">
                          {exp.amortize_months > 1 ? (
                            <span className="inline-flex rounded-full bg-violet-50 px-2 py-0.5 text-[11px] font-semibold text-violet-700 ring-1 ring-violet-200">
                              Phân bổ {exp.amortize_months} tháng
                            </span>
                          ) : (
                            <span>1 kỳ</span>
                          )}
                          {exp.is_recurring && (
                            <div className="mt-0.5 text-[11px] text-espresso-500">
                              Lặp ngày {exp.recurrence_day ?? '—'} hàng tháng
                            </div>
                          )}
                        </td>
                        <td className="whitespace-nowrap px-4 py-3 text-right font-bold text-rose-700 tabular-nums">
                          {formatVnd(exp.amount)}
                        </td>
                        <td className="whitespace-nowrap px-4 py-3 text-right">
                          <div className="inline-flex gap-1">
                            <button
                              type="button"
                              onClick={() => {
                                setEditingExpense(exp);
                                setShowExpenseModal(true);
                              }}
                              className="rounded-lg p-1.5 text-espresso-600 hover:bg-cream-200"
                              title="Sửa phiếu chi"
                            >
                              <Pencil className="h-4 w-4" />
                            </button>
                            <button
                              type="button"
                              onClick={() => {
                                if (window.confirm(`Xóa phiếu chi ${exp.expense_code}? Nếu có trừ quỹ sẽ tự động hoàn lại số dư.`)) {
                                  deleteExpenseMut.mutate(exp.id);
                                }
                              }}
                              className="rounded-lg p-1.5 text-rose-600 hover:bg-rose-100"
                              title="Xóa phiếu chi"
                            >
                              <Trash2 className="h-4 w-4" />
                            </button>
                          </div>
                        </td>
                      </tr>
                    ))
                  )}
                </tbody>
              </table>
            </div>
            {expensesQuery.data && expensesQuery.data.total > expensesQuery.data.page_size && (
              <PaginationBar
                page={expPage}
                pageSize={expensesQuery.data.page_size}
                total={expensesQuery.data.total}
                onChange={setExpPage}
              />
            )}
          </div>
        </div>
      )}

      {/* ========================= TAB 4: ADVANCED REPORTS & CSV ========================= */}
      {tab === 'reports' && (
        <div className="space-y-5">
          {/* Export CSV Bar */}
          <div className="rounded-2xl border border-cream-200 bg-white p-5 shadow-xs">
            <div className="mb-3 flex items-center gap-2">
              <FileSpreadsheet className="h-5 w-5 text-emerald-700" />
              <div>
                <h3 className="text-sm font-bold text-espresso-950">Xuất báo cáo CSV (Chuẩn UTF-8 Excel)</h3>
                <p className="text-xs text-espresso-500">
                  Khoảng thời gian đang chọn: <strong>{from}</strong> → <strong>{to}</strong>
                </p>
              </div>
            </div>
            <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2 lg:grid-cols-3 xl:grid-cols-6">
              {EXPORT_BUTTONS.map((btn) => (
                <button
                  key={btn.key}
                  type="button"
                  disabled={exporting === btn.key}
                  onClick={() => handleExport(btn.key)}
                  className="flex flex-col items-start rounded-xl border border-cream-200 bg-cream-50/70 px-3.5 py-2.5 text-left transition hover:border-roast-400 hover:bg-roast-50 disabled:opacity-60"
                >
                  <span className="flex w-full items-center justify-between text-xs font-bold text-espresso-900">
                    {btn.label}
                    <Download className="h-3.5 w-3.5 text-roast-600" />
                  </span>
                  <span className="mt-0.5 text-[11px] text-espresso-500">
                    {exporting === btn.key ? 'Đang tạo file…' : btn.desc}
                  </span>
                </button>
              ))}
            </div>
          </div>

          {/* Menu Engineering */}
          <div className="rounded-2xl border border-cream-200 bg-white p-5 shadow-xs">
            <div className="mb-4 flex flex-wrap items-center justify-between gap-2">
              <div className="flex items-center gap-2">
                <Sparkles className="h-5 w-5 text-amber-600" />
                <div>
                  <h3 className="text-sm font-bold text-espresso-950">Ma trận Menu Engineering</h3>
                  {menuEngQuery.data && (
                    <p className="text-xs text-espresso-500">
                      Ngưỡng TB sản lượng:{' '}
                      <strong>{menuEngQuery.data.avg_quantity_threshold.toFixed(1)} ly/món</strong> · Ngưỡng TB lãi gộp/ly:{' '}
                      <strong>{formatVnd(menuEngQuery.data.avg_unit_margin_threshold)}</strong>
                    </p>
                  )}
                </div>
              </div>
              {menuEngQuery.data && (
                <div className="flex flex-wrap gap-1.5">
                  {(
                    [
                      ['star', menuEngQuery.data.stars_count],
                      ['plowhorse', menuEngQuery.data.plowhorses_count],
                      ['puzzle', menuEngQuery.data.puzzles_count],
                      ['dog', menuEngQuery.data.dogs_count],
                    ] as [MenuQuadrant, number][]
                  ).map(([q, count]) => (
                    <span
                      key={q}
                      className={`inline-flex items-center gap-1 rounded-full px-2.5 py-1 text-xs font-semibold ${MENU_QUADRANT_META[q].badgeClass}`}
                    >
                      {MENU_QUADRANT_META[q].label.split(' (')[0]}: {count}
                    </span>
                  ))}
                </div>
              )}
            </div>

            <div className="overflow-x-auto">
              <table className="min-w-full divide-y divide-cream-100 text-sm">
                <thead className="bg-cream-50 text-left text-xs font-semibold text-espresso-600">
                  <tr>
                    <th className="px-4 py-2.5">Món</th>
                    <th className="px-4 py-2.5">Danh mục</th>
                    <th className="px-4 py-2.5 text-right">SL bán</th>
                    <th className="px-4 py-2.5 text-right">Doanh thu</th>
                    <th className="px-4 py-2.5 text-right">Giá vốn TB</th>
                    <th className="px-4 py-2.5 text-right">Lãi gộp / ly</th>
                    <th className="px-4 py-2.5 text-right">Biên LN</th>
                    <th className="px-4 py-2.5">Phân nhóm</th>
                  </tr>
                </thead>
                <tbody className="divide-y divide-cream-100">
                  {(menuEngQuery.data?.items ?? []).length === 0 ? (
                    <tr>
                      <td colSpan={8} className="px-4 py-8 text-center text-sm text-espresso-500">
                        Chưa có dữ liệu bán hàng trong kỳ để phân tích Menu Engineering.
                      </td>
                    </tr>
                  ) : (
                    (menuEngQuery.data?.items ?? []).map((item, idx) => (
                      <tr key={`${item.product_id ?? idx}-${item.product_name}`} className="hover:bg-cream-50/60">
                        <td className="px-4 py-2.5 font-semibold text-espresso-900">{item.product_name}</td>
                        <td className="px-4 py-2.5 text-xs text-espresso-600">{item.category_name}</td>
                        <td className="px-4 py-2.5 text-right font-semibold tabular-nums">{item.quantity_sold}</td>
                        <td className="px-4 py-2.5 text-right tabular-nums">{formatVnd(item.revenue)}</td>
                        <td className="px-4 py-2.5 text-right text-xs text-espresso-600 tabular-nums">
                          {formatVnd(item.avg_unit_cost)}
                        </td>
                        <td className="px-4 py-2.5 text-right font-semibold text-emerald-700 tabular-nums">
                          {formatVnd(item.unit_margin)}
                        </td>
                        <td className="px-4 py-2.5 text-right text-xs font-semibold tabular-nums">
                          {item.margin_percent.toFixed(1)}%
                        </td>
                        <td className="px-4 py-2.5">
                          <span
                            className={`inline-flex rounded-full px-2.5 py-0.5 text-[11px] font-semibold ${
                              MENU_QUADRANT_META[item.quadrant].badgeClass
                            }`}
                          >
                            {MENU_QUADRANT_META[item.quadrant].label}
                          </span>
                        </td>
                      </tr>
                    ))
                  )}
                </tbody>
              </table>
            </div>
          </div>

          {/* Hourly Sales + Staff Performance */}
          <div className="grid grid-cols-1 gap-5 xl:grid-cols-12">
            <div className="rounded-2xl border border-cream-200 bg-white p-5 shadow-xs xl:col-span-7">
              <div className="mb-4 flex items-center justify-between">
                <div className="flex items-center gap-2">
                  <Clock className="h-5 w-5 text-sky-600" />
                  <div>
                    <h3 className="text-sm font-bold text-espresso-950">Doanh thu theo khung giờ (24h VN)</h3>
                    <p className="text-xs text-espresso-500">
                      {hourlyQuery.data?.peak_hour !== null && hourlyQuery.data?.peak_hour !== undefined
                        ? `Khung giờ cao điểm: ${String(hourlyQuery.data.peak_hour).padStart(2, '0')}:00–${String(hourlyQuery.data.peak_hour + 1).padStart(2, '0')}:00`
                        : 'Chưa có đơn hàng trong kỳ'}
                    </p>
                  </div>
                </div>
              </div>
              <div className="h-72 w-full">
                <ResponsiveContainer width="100%" height="100%">
                  <BarChart data={hourlyQuery.data?.hours ?? []}>
                    <CartesianGrid strokeDasharray="3 3" stroke="#f0e8dc" />
                    <XAxis dataKey="label" tick={{ fontSize: 10, fill: '#6b5344' }} interval={1} />
                    <YAxis
                      tick={{ fontSize: 11, fill: '#6b5344' }}
                      tickFormatter={(v: number) =>
                        v >= 1_000_000 ? `${(v / 1_000_000).toFixed(1)}tr` : `${Math.round(v / 1000)}k`
                      }
                    />
                    <Tooltip
                      formatter={(val: unknown, name: unknown) =>
                        String(name) === 'Doanh thu' ? formatVnd(Number(val ?? 0)) : `${val} đơn`
                      }
                    />
                    <Legend wrapperStyle={{ fontSize: 12 }} />
                    <Bar dataKey="revenue" name="Doanh thu" fill="#b45309" radius={[3, 3, 0, 0]} />
                  </BarChart>
                </ResponsiveContainer>
              </div>
            </div>

            <div className="rounded-2xl border border-cream-200 bg-white p-5 shadow-xs xl:col-span-5">
              <div className="mb-3 flex items-center gap-2">
                <Users className="h-5 w-5 text-violet-600" />
                <h3 className="text-sm font-bold text-espresso-950">Hiệu suất nhân viên</h3>
              </div>
              <div className="overflow-x-auto">
                <table className="min-w-full divide-y divide-cream-100 text-xs">
                  <thead className="bg-cream-50 text-left font-semibold text-espresso-600">
                    <tr>
                      <th className="px-3 py-2">Nhân viên</th>
                      <th className="px-3 py-2 text-right">Đơn bán</th>
                      <th className="px-3 py-2 text-right">Doanh thu</th>
                      <th className="px-3 py-2 text-right">TB/đơn</th>
                      <th className="px-3 py-2 text-right">Hủy/Hoàn</th>
                    </tr>
                  </thead>
                  <tbody className="divide-y divide-cream-100">
                    {(staffPerfQuery.data?.items ?? []).length === 0 ? (
                      <tr>
                        <td colSpan={5} className="px-3 py-6 text-center text-espresso-500">
                          Chưa có dữ liệu.
                        </td>
                      </tr>
                    ) : (
                      (staffPerfQuery.data?.items ?? []).map((s, i) => (
                        <tr key={`${s.user_id ?? i}`}>
                          <td className="px-3 py-2">
                            <div className="font-semibold text-espresso-900">{s.full_name}</div>
                            <div className="text-[10px] text-espresso-500">
                              {roleShortLabel(s.role as 'admin' | 'manager' | 'cashier' | 'barista')}
                            </div>
                          </td>
                          <td className="px-3 py-2 text-right tabular-nums">{s.paid_orders_count}</td>
                          <td className="px-3 py-2 text-right font-semibold tabular-nums">
                            {formatVnd(s.total_revenue)}
                          </td>
                          <td className="px-3 py-2 text-right tabular-nums">
                            {formatVnd(s.avg_order_value)}
                          </td>
                          <td className="px-3 py-2 text-right text-rose-700 tabular-nums">
                            {s.cancelled_orders_count}/{s.refunded_orders_count}
                          </td>
                        </tr>
                      ))
                    )}
                  </tbody>
                </table>
              </div>
            </div>
          </div>
        </div>
      )}

      {/* ========================= MODALS ========================= */}
      {showTransfer && (
        <TransferModal
          accounts={fundsQuery.data ?? []}
          onClose={() => setShowTransfer(false)}
          onSaved={() => {
            setShowTransfer(false);
            refreshAll();
            showMsg('ok', 'Đã chuyển quỹ nội bộ thành công.');
          }}
          onError={(msg) => showMsg('err', msg)}
        />
      )}

      {showManualTx && (
        <ManualTxModal
          accounts={fundsQuery.data ?? []}
          onClose={() => setShowManualTx(false)}
          onSaved={() => {
            setShowManualTx(false);
            refreshAll();
            showMsg('ok', 'Đã ghi nhận giao dịch sổ quỹ thủ công.');
          }}
          onError={(msg) => showMsg('err', msg)}
        />
      )}

      {showExpenseModal && (
        <ExpenseModal
          expense={editingExpense}
          categories={categoriesQuery.data ?? []}
          accounts={fundsQuery.data ?? []}
          onClose={() => {
            setShowExpenseModal(false);
            setEditingExpense(null);
          }}
          onSaved={(isEdit) => {
            setShowExpenseModal(false);
            setEditingExpense(null);
            refreshAll();
            showMsg('ok', isEdit ? 'Đã cập nhật phiếu chi.' : 'Đã lập phiếu chi thành công.');
          }}
          onError={(msg) => showMsg('err', msg)}
        />
      )}

      {showCategoryModal && (
        <ExpenseCategoryModal
          onClose={() => setShowCategoryModal(false)}
          onSaved={() => {
            setShowCategoryModal(false);
            qc.invalidateQueries({ queryKey: ['finance', 'expense-categories'] });
            showMsg('ok', 'Đã thêm danh mục chi phí mới.');
          }}
          onError={(msg) => showMsg('err', msg)}
        />
      )}
    </div>
  );
}

function PnlLine({
  label,
  value,
  bold,
  muted,
  small,
  highlight,
}: {
  label: string;
  value: number;
  bold?: boolean;
  muted?: boolean;
  small?: boolean;
  highlight?: string;
}) {
  return (
    <div
      className={`flex items-center justify-between gap-2 rounded-lg px-2 py-1.5 ${highlight ?? ''} ${
        small ? 'text-xs' : ''
      }`}
    >
      <span
        className={`${bold ? 'font-bold text-espresso-950' : muted ? 'text-espresso-500' : 'text-espresso-800'}`}
      >
        {label}
      </span>
      <span
        className={`whitespace-nowrap tabular-nums ${
          bold
            ? value < 0
              ? 'font-bold text-rose-700'
              : 'font-bold text-espresso-950'
            : value < 0
              ? 'text-rose-700'
              : 'text-espresso-700'
        }`}
      >
        {formatVnd(value)}
      </span>
    </div>
  );
}

function PaginationBar({
  page,
  pageSize,
  total,
  onChange,
}: {
  page: number;
  pageSize: number;
  total: number;
  onChange: (p: number) => void;
}) {
  const totalPages = Math.max(1, Math.ceil(total / pageSize));
  return (
    <div className="flex items-center justify-between border-t border-cream-200 px-4 py-3 text-xs text-espresso-600">
      <span>
        Tổng <strong>{total}</strong> bản ghi · Trang {page}/{totalPages}
      </span>
      <div className="flex gap-1.5">
        <button
          type="button"
          disabled={page <= 1}
          onClick={() => onChange(page - 1)}
          className="rounded-lg border border-cream-300 px-2.5 py-1 hover:bg-cream-100 disabled:opacity-40"
        >
          Trước
        </button>
        <button
          type="button"
          disabled={page >= totalPages}
          onClick={() => onChange(page + 1)}
          className="rounded-lg border border-cream-300 px-2.5 py-1 hover:bg-cream-100 disabled:opacity-40"
        >
          Sau
        </button>
      </div>
    </div>
  );
}

function TransferModal({
  accounts,
  onClose,
  onSaved,
  onError,
}: {
  accounts: FundAccount[];
  onClose: () => void;
  onSaved: () => void;
  onError: (m: string) => void;
}) {
  const [fromId, setFromId] = useState(accounts[0]?.id ?? '');
  const [toId, setToId] = useState(accounts[1]?.id ?? accounts[0]?.id ?? '');
  const [amount, setAmount] = useState('');
  const [note, setNote] = useState('');
  const [txDate, setTxDate] = useState(todayDateInputValue);

  const mut = useMutation({
    mutationFn: () =>
      api.transferFunds({
        from_account_id: fromId,
        to_account_id: toId,
        amount: Number(amount),
        note,
        tx_date: txDate,
      }),
    onSuccess: onSaved,
    onError: (e) => onError(e instanceof ApiError ? e.message : 'Chuyển quỹ thất bại.'),
  });

  const submit = (e: FormEvent) => {
    e.preventDefault();
    mut.mutate();
  };

  return (
    <ModalShell title="Chuyển quỹ nội bộ" onClose={onClose}>
      <form onSubmit={submit} className="space-y-3">
        <div>
          <label className="mb-1 block text-xs font-semibold text-espresso-700">Từ quỹ nguồn</label>
          <select value={fromId} onChange={(e) => setFromId(e.target.value)} className="w-full rounded-xl border border-cream-300 px-3 py-2 text-sm">
            {accounts.map((a) => (
              <option key={a.id} value={a.id}>
                {a.name} ({formatVnd(a.current_balance)})
              </option>
            ))}
          </select>
        </div>
        <div>
          <label className="mb-1 block text-xs font-semibold text-espresso-700">Đến quỹ đích</label>
          <select value={toId} onChange={(e) => setToId(e.target.value)} className="w-full rounded-xl border border-cream-300 px-3 py-2 text-sm">
            {accounts.map((a) => (
              <option key={a.id} value={a.id}>
                {a.name} ({formatVnd(a.current_balance)})
              </option>
            ))}
          </select>
        </div>
        <div className="grid grid-cols-2 gap-3">
          <div>
            <label className="mb-1 block text-xs font-semibold text-espresso-700">Số tiền (VNĐ)</label>
            <input required min={1} type="number" value={amount} onChange={(e) => setAmount(e.target.value)} className="w-full rounded-xl border border-cream-300 px-3 py-2 text-sm" />
          </div>
          <div>
            <label className="mb-1 block text-xs font-semibold text-espresso-700">Ngày ghi nhận</label>
            <input required type="date" value={txDate} onChange={(e) => setTxDate(e.target.value)} className="w-full rounded-xl border border-cream-300 px-3 py-2 text-sm" />
          </div>
        </div>
        <div>
          <label className="mb-1 block text-xs font-semibold text-espresso-700">Ghi chú</label>
          <input value={note} onChange={(e) => setNote(e.target.value)} placeholder="VD: Nộp doanh thu vào ngân hàng" className="w-full rounded-xl border border-cream-300 px-3 py-2 text-sm" />
        </div>
        <div className="flex justify-end gap-2 pt-2">
          <button type="button" onClick={onClose} className="rounded-xl border border-cream-300 px-4 py-2 text-xs font-semibold">
            Hủy
          </button>
          <button disabled={mut.isPending} type="submit" className="rounded-xl bg-espresso-900 px-4 py-2 text-xs font-semibold text-cream-50 disabled:opacity-60">
            {mut.isPending ? 'Đang chuyển…' : 'Xác nhận chuyển'}
          </button>
        </div>
      </form>
    </ModalShell>
  );
}

function ManualTxModal({
  accounts,
  onClose,
  onSaved,
  onError,
}: {
  accounts: FundAccount[];
  onClose: () => void;
  onSaved: () => void;
  onError: (m: string) => void;
}) {
  const [fundId, setFundId] = useState(accounts[0]?.id ?? '');
  const [txType, setTxType] = useState<'manual_in' | 'manual_out'>('manual_in');
  const [amount, setAmount] = useState('');
  const [note, setNote] = useState('');
  const [txDate, setTxDate] = useState(todayDateInputValue);

  const mut = useMutation({
    mutationFn: () =>
      api.createManualTransaction({
        fund_account_id: fundId,
        tx_type: txType,
        amount: Number(amount),
        note,
        tx_date: txDate,
      }),
    onSuccess: onSaved,
    onError: (e) => onError(e instanceof ApiError ? e.message : 'Ghi giao dịch thất bại.'),
  });

  return (
    <ModalShell title="Thu / Chi sổ quỹ thủ công" onClose={onClose}>
      <form
        onSubmit={(e) => {
          e.preventDefault();
          mut.mutate();
        }}
        className="space-y-3"
      >
        <div className="grid grid-cols-2 gap-2">
          <button
            type="button"
            onClick={() => setTxType('manual_in')}
            className={`rounded-xl border py-2 text-xs font-semibold ${
              txType === 'manual_in'
                ? 'border-emerald-400 bg-emerald-50 text-emerald-800'
                : 'border-cream-300 bg-white text-espresso-600'
            }`}
          >
            + Phiếu Thu vào quỹ
          </button>
          <button
            type="button"
            onClick={() => setTxType('manual_out')}
            className={`rounded-xl border py-2 text-xs font-semibold ${
              txType === 'manual_out'
                ? 'border-rose-400 bg-rose-50 text-rose-800'
                : 'border-cream-300 bg-white text-espresso-600'
            }`}
          >
            − Phiếu Chi ra quỹ
          </button>
        </div>
        <div>
          <label className="mb-1 block text-xs font-semibold text-espresso-700">Tài khoản quỹ</label>
          <select value={fundId} onChange={(e) => setFundId(e.target.value)} className="w-full rounded-xl border border-cream-300 px-3 py-2 text-sm">
            {accounts.map((a) => (
              <option key={a.id} value={a.id}>
                {a.name} ({formatVnd(a.current_balance)})
              </option>
            ))}
          </select>
        </div>
        <div className="grid grid-cols-2 gap-3">
          <div>
            <label className="mb-1 block text-xs font-semibold text-espresso-700">Số tiền (VNĐ)</label>
            <input required min={1} type="number" value={amount} onChange={(e) => setAmount(e.target.value)} className="w-full rounded-xl border border-cream-300 px-3 py-2 text-sm" />
          </div>
          <div>
            <label className="mb-1 block text-xs font-semibold text-espresso-700">Ngày ghi nhận</label>
            <input required type="date" value={txDate} onChange={(e) => setTxDate(e.target.value)} className="w-full rounded-xl border border-cream-300 px-3 py-2 text-sm" />
          </div>
        </div>
        <div>
          <label className="mb-1 block text-xs font-semibold text-espresso-700">Lý do bắt buộc</label>
          <input required value={note} onChange={(e) => setNote(e.target.value)} placeholder="VD: Bổ sung vốn đầu tháng / Rút lợi nhuận" className="w-full rounded-xl border border-cream-300 px-3 py-2 text-sm" />
        </div>
        <div className="flex justify-end gap-2 pt-2">
          <button type="button" onClick={onClose} className="rounded-xl border border-cream-300 px-4 py-2 text-xs font-semibold">
            Hủy
          </button>
          <button disabled={mut.isPending} type="submit" className="rounded-xl bg-roast-600 px-4 py-2 text-xs font-semibold text-white disabled:opacity-60">
            {mut.isPending ? 'Đang lưu…' : 'Lưu giao dịch'}
          </button>
        </div>
      </form>
    </ModalShell>
  );
}

function ExpenseModal({
  expense,
  categories,
  accounts,
  onClose,
  onSaved,
  onError,
}: {
  expense: ExpenseRow | null;
  categories: { id: string; name: string; cost_type: CostType }[];
  accounts: FundAccount[];
  onClose: () => void;
  onSaved: (isEdit: boolean) => void;
  onError: (m: string) => void;
}) {
  const [categoryId, setCategoryId] = useState(expense?.category_id ?? categories[0]?.id ?? '');
  const [fundId, setFundId] = useState(expense?.fund_account_id ?? '');
  const [title, setTitle] = useState(expense?.title ?? '');
  const [amount, setAmount] = useState(expense ? String(expense.amount) : '');
  const [expenseDate, setExpenseDate] = useState(expense?.expense_date ?? todayDateInputValue());
  const [isRecurring, setIsRecurring] = useState(expense?.is_recurring ?? false);
  const [recurrenceDay, setRecurrenceDay] = useState(
    expense?.recurrence_day ? String(expense.recurrence_day) : '1',
  );
  const [amortizeMonths, setAmortizeMonths] = useState(
    String(expense?.amortize_months ?? 1),
  );
  const [note, setNote] = useState(expense?.note ?? '');

  const mut = useMutation({
    mutationFn: () => {
      const payload = {
        category_id: categoryId,
        fund_account_id: fundId || null,
        clear_fund_account: Boolean(expense && !fundId),
        title: title.trim(),
        amount: Number(amount),
        expense_date: expenseDate,
        is_recurring: isRecurring,
        recurrence_day: isRecurring ? Number(recurrenceDay) : null,
        clear_recurrence_day: Boolean(expense && !isRecurring),
        amortize_months: Math.max(1, Number(amortizeMonths) || 1),
        note: note.trim(),
      };
      return expense ? api.updateExpense(expense.id, payload) : api.createExpense(payload);
    },
    onSuccess: () => onSaved(Boolean(expense)),
    onError: (e) => onError(e instanceof ApiError ? e.message : 'Lưu phiếu chi thất bại.'),
  });

  return (
    <ModalShell title={expense ? `Sửa phiếu chi ${expense.expense_code}` : 'Lập phiếu chi phí vận hành'} onClose={onClose}>
      <form
        onSubmit={(e) => {
          e.preventDefault();
          mut.mutate();
        }}
        className="space-y-3"
      >
        <div>
          <label className="mb-1 block text-xs font-semibold text-espresso-700">Tiêu đề khoản chi</label>
          <input required value={title} onChange={(e) => setTitle(e.target.value)} placeholder="VD: Tiền thuê mặt bằng Q1/2027" className="w-full rounded-xl border border-cream-300 px-3 py-2 text-sm" />
        </div>
        <div className="grid grid-cols-2 gap-3">
          <div>
            <label className="mb-1 block text-xs font-semibold text-espresso-700">Danh mục chi phí</label>
            <select required value={categoryId} onChange={(e) => setCategoryId(e.target.value)} className="w-full rounded-xl border border-cream-300 px-3 py-2 text-sm">
              {categories.map((c) => (
                <option key={c.id} value={c.id}>
                  {c.name} ({c.cost_type === 'fixed' ? 'Định phí' : 'Biến phí'})
                </option>
              ))}
            </select>
          </div>
          <div>
            <label className="mb-1 block text-xs font-semibold text-espresso-700">Số tiền (VNĐ)</label>
            <input required min={1} type="number" value={amount} onChange={(e) => setAmount(e.target.value)} className="w-full rounded-xl border border-cream-300 px-3 py-2 text-sm" />
          </div>
        </div>
        <div className="grid grid-cols-2 gap-3">
          <div>
            <label className="mb-1 block text-xs font-semibold text-espresso-700">Ngày ghi nhận</label>
            <input required type="date" value={expenseDate} onChange={(e) => setExpenseDate(e.target.value)} className="w-full rounded-xl border border-cream-300 px-3 py-2 text-sm" />
          </div>
          <div>
            <label className="mb-1 block text-xs font-semibold text-espresso-700">Trừ từ tài khoản quỹ</label>
            <select value={fundId} onChange={(e) => setFundId(e.target.value)} className="w-full rounded-xl border border-cream-300 px-3 py-2 text-sm">
              <option value="">Không trừ quỹ trực tiếp</option>
              {accounts.map((a) => (
                <option key={a.id} value={a.id}>
                  {a.name} ({formatVnd(a.current_balance)})
                </option>
              ))}
            </select>
          </div>
        </div>
        <div className="grid grid-cols-2 gap-3">
          <div>
            <label className="mb-1 block text-xs font-semibold text-espresso-700">Phân bổ số tháng (P&amp;L)</label>
            <input min={1} type="number" value={amortizeMonths} onChange={(e) => setAmortizeMonths(e.target.value)} className="w-full rounded-xl border border-cream-300 px-3 py-2 text-sm" />
            <p className="mt-0.5 text-[10px] text-espresso-500">VD: tiền nhà 3 tháng → nhập 3</p>
          </div>
          <div className="flex flex-col justify-center">
            <label className="inline-flex cursor-pointer items-center gap-2 text-xs font-semibold text-espresso-700">
              <input type="checkbox" checked={isRecurring} onChange={(e) => setIsRecurring(e.target.checked)} className="h-4 w-4 rounded accent-roast-600" />
              Chi phí định kỳ hàng tháng
            </label>
            {isRecurring && (
              <input
                min={1}
                max={28}
                type="number"
                value={recurrenceDay}
                onChange={(e) => setRecurrenceDay(e.target.value)}
                placeholder="Ngày 1–28"
                className="mt-1.5 w-full rounded-xl border border-cream-300 px-3 py-1.5 text-xs"
              />
            )}
          </div>
        </div>
        <div>
          <label className="mb-1 block text-xs font-semibold text-espresso-700">Ghi chú</label>
          <input value={note} onChange={(e) => setNote(e.target.value)} className="w-full rounded-xl border border-cream-300 px-3 py-2 text-sm" />
        </div>
        <div className="flex justify-end gap-2 pt-2">
          <button type="button" onClick={onClose} className="rounded-xl border border-cream-300 px-4 py-2 text-xs font-semibold">
            Hủy
          </button>
          <button disabled={mut.isPending} type="submit" className="rounded-xl bg-roast-600 px-4 py-2 text-xs font-semibold text-white disabled:opacity-60">
            {mut.isPending ? 'Đang lưu…' : 'Lưu phiếu chi'}
          </button>
        </div>
      </form>
    </ModalShell>
  );
}

function ExpenseCategoryModal({
  onClose,
  onSaved,
  onError,
}: {
  onClose: () => void;
  onSaved: () => void;
  onError: (m: string) => void;
}) {
  const [code, setCode] = useState('');
  const [name, setName] = useState('');
  const [costType, setCostType] = useState<CostType>('variable');

  const mut = useMutation({
    mutationFn: () => api.createExpenseCategory({ code, name, cost_type: costType }),
    onSuccess: onSaved,
    onError: (e) => onError(e instanceof ApiError ? e.message : 'Tạo danh mục thất bại.'),
  });

  return (
    <ModalShell title="Thêm danh mục chi phí" onClose={onClose}>
      <form
        onSubmit={(e) => {
          e.preventDefault();
          mut.mutate();
        }}
        className="space-y-3"
      >
        <div>
          <label className="mb-1 block text-xs font-semibold text-espresso-700">Mã danh mục</label>
          <input required value={code} onChange={(e) => setCode(e.target.value.toUpperCase())} placeholder="VD: MUSIC_LICENSE" className="w-full rounded-xl border border-cream-300 px-3 py-2 text-sm uppercase" />
        </div>
        <div>
          <label className="mb-1 block text-xs font-semibold text-espresso-700">Tên danh mục</label>
          <input required value={name} onChange={(e) => setName(e.target.value)} placeholder="VD: Bản quyền âm nhạc" className="w-full rounded-xl border border-cream-300 px-3 py-2 text-sm" />
        </div>
        <div>
          <label className="mb-1 block text-xs font-semibold text-espresso-700">Phân loại</label>
          <select value={costType} onChange={(e) => setCostType(e.target.value as CostType)} className="w-full rounded-xl border border-cream-300 px-3 py-2 text-sm">
            <option value="fixed">Định phí (Fixed Cost)</option>
            <option value="variable">Biến phí (Variable Cost)</option>
          </select>
        </div>
        <div className="flex justify-end gap-2 pt-2">
          <button type="button" onClick={onClose} className="rounded-xl border border-cream-300 px-4 py-2 text-xs font-semibold">
            Hủy
          </button>
          <button disabled={mut.isPending} type="submit" className="rounded-xl bg-roast-600 px-4 py-2 text-xs font-semibold text-white disabled:opacity-60">
            Lưu danh mục
          </button>
        </div>
      </form>
    </ModalShell>
  );
}

function ModalShell({
  title,
  onClose,
  children,
}: {
  title: string;
  onClose: () => void;
  children: React.ReactNode;
}) {
  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-4 backdrop-blur-xs">
      <div className="w-full max-w-lg rounded-2xl border border-cream-200 bg-white p-5 shadow-2xl">
        <div className="mb-4 flex items-center justify-between border-b border-cream-100 pb-3">
          <h3 className="text-base font-bold text-espresso-950">{title}</h3>
          <button type="button" onClick={onClose} className="rounded-lg p-1 text-espresso-500 hover:bg-cream-100">
            <X className="h-5 w-5" />
          </button>
        </div>
        {children}
      </div>
    </div>
  );
}
