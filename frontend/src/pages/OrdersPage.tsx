import { useState } from 'react';
import { useNavigate } from 'react-router-dom';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import {
  Ban,
  ChevronLeft,
  ChevronRight,
  Eye,
  Loader2,
  RotateCcw,
  Search,
  Wallet,
  X,
} from 'lucide-react';
import { api } from '../api/client';
import { useAuth } from '../contexts/AuthContext';
import { ThermalReceipt } from '../components/ThermalReceipt';
import type {
  CashLedgerEntryType,
  OrderChannel,
  OrderDetail,
  OrderStatus,
} from '../types';
import {
  CHANNEL_META,
  LEDGER_ENTRY_META,
  ORDER_STATUS_META,
  PAYMENT_METHOD_META,
  formatDateTimeVN,
  formatTimeVN,
  formatVnd,
  isManagementRole,
  todayDateInputValue,
} from '../utils/format';

type TabId = 'orders' | 'cash-ledger';

export function OrdersPage() {
  const { user } = useAuth();
  const canRefund = user ? isManagementRole(user.role) : false;
  const canViewLedger = user
    ? ['admin', 'manager', 'cashier'].includes(user.role)
    : false;
  const navigate = useNavigate();
  const queryClient = useQueryClient();

  const [tab, setTab] = useState<TabId>('orders');

  // Orders filters
  const [date, setDate] = useState('');
  const [statusFilter, setStatusFilter] = useState<OrderStatus | ''>('');
  const [channelFilter, setChannelFilter] = useState<OrderChannel | ''>('');
  const [search, setSearch] = useState('');
  const [page, setPage] = useState(1);

  // Cash ledger filters
  const [ledgerDate, setLedgerDate] = useState('');
  const [ledgerType, setLedgerType] = useState<CashLedgerEntryType | ''>('');
  const [ledgerSearch, setLedgerSearch] = useState('');
  const [ledgerPage, setLedgerPage] = useState(1);

  // Detail & action modals
  const [selectedOrder, setSelectedOrder] = useState<OrderDetail | null>(null);
  const [receiptWidth, setReceiptWidth] = useState<'80mm' | '58mm'>('80mm');
  const [reasonModal, setReasonModal] = useState<{
    mode: 'cancel' | 'refund';
    order: OrderDetail;
  } | null>(null);
  const [reasonText, setReasonText] = useState('');
  const [restoreInventory, setRestoreInventory] = useState(false);
  const [feedback, setFeedback] = useState<{ kind: 'success' | 'error'; text: string } | null>(null);

  const { data: store } = useQuery({
    queryKey: ['settings'],
    queryFn: api.getSettings,
  });

  const { data: ordersData, isLoading: ordersLoading } = useQuery({
    queryKey: ['orders', date, statusFilter, channelFilter, search, page],
    queryFn: () =>
      api.listOrders({
        date: date || undefined,
        status: statusFilter || undefined,
        channel: channelFilter || undefined,
        search: search || undefined,
        page,
        page_size: 15,
      }),
    enabled: tab === 'orders',
  });

  const { data: ledgerData, isLoading: ledgerLoading } = useQuery({
    queryKey: ['cash-ledger', ledgerDate, ledgerType, ledgerSearch, ledgerPage],
    queryFn: () =>
      api.listCashLedger({
        date: ledgerDate || undefined,
        entry_type: ledgerType || undefined,
        search: ledgerSearch || undefined,
        page: ledgerPage,
        page_size: 20,
      }),
    enabled: tab === 'cash-ledger' && canViewLedger,
  });

  const refresh = () => {
    void queryClient.invalidateQueries({ queryKey: ['orders'] });
    void queryClient.invalidateQueries({ queryKey: ['cash-ledger'] });
    void queryClient.invalidateQueries({ queryKey: ['tables'] });
    void queryClient.invalidateQueries({ queryKey: ['sales-summary'] });
    void queryClient.invalidateQueries({ queryKey: ['overview'] });
  };

  const openOrderDetail = async (orderId: string) => {
    try {
      const detail = await api.getOrder(orderId);
      setReceiptWidth(store?.receipt_paper_width ?? '80mm');
      setSelectedOrder(detail);
    } catch (err) {
      setFeedback({
        kind: 'error',
        text: err instanceof Error ? err.message : 'Không thể tải chi tiết hóa đơn.',
      });
    }
  };

  const actionMutation = useMutation({
    mutationFn: async () => {
      if (!reasonModal) throw new Error('Thiếu thông tin đơn hàng.');
      if (reasonModal.mode === 'cancel') {
        return api.cancelOrder(reasonModal.order.id, reasonText);
      }
      return api.refundOrder(reasonModal.order.id, reasonText, restoreInventory);
    },
    onSuccess: (updated) => {
      setSelectedOrder(updated);
      setReasonModal(null);
      setReasonText('');
      setRestoreInventory(false);
      setFeedback({
        kind: 'success',
        text:
          updated.status === 'refunded'
            ? `Đã hoàn tiền hóa đơn ${updated.invoice_number} và ghi bút toán đảo trên sổ tiền mặt (nếu có tiền mặt).`
            : `Đã hủy đơn nháp ${updated.invoice_number}.`,
      });
      refresh();
      void queryClient.invalidateQueries({ queryKey: ['ingredients'] });
      void queryClient.invalidateQueries({ queryKey: ['inventory-alerts'] });
    },
    onError: (err) => {
      setFeedback({
        kind: 'error',
        text: err instanceof Error ? err.message : 'Thao tác thất bại.',
      });
    },
  });

  return (
    <div className="space-y-5">
      {feedback && (
        <div
          className={`flex items-center justify-between rounded-2xl border px-4 py-3 text-sm font-medium ${
            feedback.kind === 'success'
              ? 'border-emerald-200 bg-emerald-50 text-emerald-800'
              : 'border-rose-200 bg-rose-50 text-rose-800'
          }`}
        >
          <span>{feedback.text}</span>
          <button type="button" onClick={() => setFeedback(null)}>
            <X className="h-4 w-4" />
          </button>
        </div>
      )}

      {/* Tabs */}
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="inline-flex rounded-2xl border border-cream-200 bg-white p-1 shadow-xs">
          <button
            type="button"
            onClick={() => setTab('orders')}
            className={`rounded-xl px-4 py-2 text-xs font-bold transition ${
              tab === 'orders'
                ? 'bg-espresso-900 text-cream-50'
                : 'text-espresso-600 hover:text-espresso-950'
            }`}
          >
            Lịch sử Hóa đơn
          </button>
          {canViewLedger && (
            <button
              type="button"
              onClick={() => setTab('cash-ledger')}
              className={`inline-flex items-center gap-1.5 rounded-xl px-4 py-2 text-xs font-bold transition ${
                tab === 'cash-ledger'
                  ? 'bg-espresso-900 text-cream-50'
                  : 'text-espresso-600 hover:text-espresso-950'
              }`}
            >
              <Wallet className="h-3.5 w-3.5" />
              Sổ cái Tiền mặt theo Hóa đơn
            </button>
          )}
        </div>
      </div>

      {/* ORDERS TAB */}
      {tab === 'orders' && (
        <div className="space-y-4">
          <div className="grid grid-cols-1 gap-3 rounded-2xl border border-cream-200 bg-white p-4 shadow-xs sm:grid-cols-2 lg:grid-cols-5">
            <div className="relative lg:col-span-2">
              <Search className="pointer-events-none absolute top-1/2 left-3.5 h-4 w-4 -translate-y-1/2 text-espresso-400" />
              <input
                type="text"
                value={search}
                onChange={(e) => {
                  setSearch(e.target.value);
                  setPage(1);
                }}
                placeholder="Tìm mã HD-..., bàn, nhân viên, ghi chú…"
                className="w-full rounded-xl border border-cream-200 bg-cream-50/60 py-2.5 pr-4 pl-10 text-sm outline-none focus:border-roast-500 focus:bg-white"
              />
            </div>

            <div className="flex gap-1.5">
              <input
                type="date"
                value={date}
                onChange={(e) => {
                  setDate(e.target.value);
                  setPage(1);
                }}
                className="w-full rounded-xl border border-cream-200 bg-cream-50/60 px-3 py-2 text-xs font-semibold outline-none"
              />
              <button
                type="button"
                onClick={() => {
                  setDate(todayDateInputValue());
                  setPage(1);
                }}
                className="shrink-0 rounded-xl bg-cream-100 px-2.5 text-[11px] font-bold text-espresso-700 hover:bg-cream-200"
              >
                Hôm nay
              </button>
            </div>

            <select
              value={statusFilter}
              onChange={(e) => {
                setStatusFilter(e.target.value as OrderStatus | '');
                setPage(1);
              }}
              className="rounded-xl border border-cream-200 bg-cream-50/60 px-3 py-2 text-xs font-semibold outline-none"
            >
              <option value="">Tất cả trạng thái</option>
              <option value="open">Đang mở</option>
              <option value="paid">Đã thanh toán</option>
              <option value="cancelled">Đã hủy</option>
              <option value="refunded">Đã hoàn tiền</option>
            </select>

            <select
              value={channelFilter}
              onChange={(e) => {
                setChannelFilter(e.target.value as OrderChannel | '');
                setPage(1);
              }}
              className="rounded-xl border border-cream-200 bg-cream-50/60 px-3 py-2 text-xs font-semibold outline-none"
            >
              <option value="">Tất cả kênh</option>
              <option value="dine_in">Tại bàn</option>
              <option value="take_away">Mang về</option>
              <option value="delivery">Giao hàng</option>
            </select>
          </div>

          <div className="overflow-hidden rounded-2xl border border-cream-200 bg-white shadow-xs">
            <div className="overflow-x-auto">
              <table className="w-full min-w-[820px] text-left text-sm">
                <thead className="border-b border-cream-200 bg-cream-50 text-[11px] font-bold tracking-wider text-espresso-600 uppercase">
                  <tr>
                    <th className="px-4 py-3">Mã HĐ</th>
                    <th className="px-4 py-3">Thời gian</th>
                    <th className="px-4 py-3">Kênh / Bàn</th>
                    <th className="px-4 py-3 text-center">SL</th>
                    <th className="px-4 py-3">Thanh toán</th>
                    <th className="px-4 py-3 text-right">Tổng tiền</th>
                    <th className="px-4 py-3">Trạng thái</th>
                    <th className="px-4 py-3 text-right">Thao tác</th>
                  </tr>
                </thead>
                <tbody className="divide-y divide-cream-100">
                  {ordersLoading ? (
                    <tr>
                      <td colSpan={8} className="px-4 py-12 text-center text-espresso-500">
                        <Loader2 className="mr-2 inline h-4 w-4 animate-spin" />
                        Đang tải…
                      </td>
                    </tr>
                  ) : !ordersData || ordersData.items.length === 0 ? (
                    <tr>
                      <td colSpan={8} className="px-4 py-12 text-center text-espresso-500">
                        Chưa có hóa đơn nào.
                      </td>
                    </tr>
                  ) : (
                    ordersData.items.map((o) => (
                      <tr key={o.id} className="hover:bg-cream-50/60">
                        <td className="px-4 py-3 font-mono text-xs font-bold text-espresso-950">
                          {o.invoice_number}
                        </td>
                        <td className="px-4 py-3 text-xs text-espresso-600 tabular-nums">
                          {formatDateTimeVN(o.paid_at ?? o.created_at, store?.timezone)}
                        </td>
                        <td className="px-4 py-3 text-xs">
                          <span
                            className={`inline-flex rounded-full px-2 py-0.5 text-[10px] font-bold ${CHANNEL_META[o.channel].badgeClass}`}
                          >
                            {CHANNEL_META[o.channel].label}
                          </span>
                          {o.table_name && (
                            <span className="ml-1.5 font-semibold text-espresso-700">
                              {o.table_name}
                            </span>
                          )}
                          {o.delivery_source && (
                            <span className="ml-1.5 text-espresso-500">{o.delivery_source}</span>
                          )}
                        </td>
                        <td className="px-4 py-3 text-center text-xs font-semibold tabular-nums">
                          {o.item_count}
                        </td>
                        <td className="px-4 py-3 text-xs text-espresso-700">
                          {o.payment_methods.length > 0
                            ? o.payment_methods
                                .map((m) => PAYMENT_METHOD_META[m]?.shortLabel ?? m)
                                .join(' + ')
                            : '—'}
                        </td>
                        <td className="px-4 py-3 text-right font-extrabold text-roast-700 tabular-nums">
                          {formatVnd(o.total_amount)}
                        </td>
                        <td className="px-4 py-3">
                          <span
                            className={`inline-flex rounded-full px-2.5 py-0.5 text-[11px] font-bold ${ORDER_STATUS_META[o.status].badgeClass}`}
                          >
                            {ORDER_STATUS_META[o.status].label}
                          </span>
                        </td>
                        <td className="px-4 py-3">
                          <div className="flex justify-end gap-1.5">
                            {o.status === 'open' && (
                              <button
                                type="button"
                                onClick={() => navigate(`/pos?orderId=${encodeURIComponent(o.id)}`)}
                                className="rounded-lg bg-roast-50 px-2.5 py-1 text-[11px] font-bold text-roast-800 ring-1 ring-roast-200 hover:bg-roast-100"
                              >
                                Mở POS
                              </button>
                            )}
                            <button
                              type="button"
                              onClick={() => void openOrderDetail(o.id)}
                              className="inline-flex items-center gap-1 rounded-lg border border-cream-300 bg-white px-2.5 py-1 text-[11px] font-bold text-espresso-800 hover:bg-cream-100"
                            >
                              <Eye className="h-3.5 w-3.5" />
                              Chi tiết
                            </button>
                          </div>
                        </td>
                      </tr>
                    ))
                  )}
                </tbody>
              </table>
            </div>

            {ordersData && ordersData.total_pages > 1 && (
              <div className="flex items-center justify-between border-t border-cream-200 bg-cream-50/60 px-4 py-3 text-xs">
                <span className="text-espresso-600 tabular-nums">
                  Trang {ordersData.page}/{ordersData.total_pages} · Tổng {ordersData.total} hóa đơn
                </span>
                <div className="flex gap-1.5">
                  <button
                    type="button"
                    disabled={page <= 1}
                    onClick={() => setPage((p) => p - 1)}
                    className="rounded-lg border border-cream-300 bg-white p-1.5 disabled:opacity-40"
                  >
                    <ChevronLeft className="h-4 w-4" />
                  </button>
                  <button
                    type="button"
                    disabled={page >= ordersData.total_pages}
                    onClick={() => setPage((p) => p + 1)}
                    className="rounded-lg border border-cream-300 bg-white p-1.5 disabled:opacity-40"
                  >
                    <ChevronRight className="h-4 w-4" />
                  </button>
                </div>
              </div>
            )}
          </div>
        </div>
      )}

      {/* CASH LEDGER TAB */}
      {tab === 'cash-ledger' && canViewLedger && (
        <div className="space-y-4">
          {/* Summary KPI cards */}
          <div className="grid grid-cols-1 gap-4 sm:grid-cols-2 xl:grid-cols-4">
            <div className="rounded-2xl border border-cream-200 bg-white p-4 shadow-xs">
              <p className="text-xs font-semibold text-espresso-500">Tổng thu tiền mặt</p>
              <p className="mt-2 text-2xl font-extrabold text-emerald-700 tabular-nums">
                {formatVnd(ledgerData?.total_cash_in ?? 0)}
              </p>
            </div>
            <div className="rounded-2xl border border-cream-200 bg-white p-4 shadow-xs">
              <p className="text-xs font-semibold text-espresso-500">Tổng hoàn tiền mặt</p>
              <p className="mt-2 text-2xl font-extrabold text-rose-700 tabular-nums">
                -{formatVnd(ledgerData?.total_cash_refund ?? 0)}
              </p>
            </div>
            <div className="rounded-2xl border border-cream-200 bg-white p-4 shadow-xs">
              <p className="text-xs font-semibold text-espresso-500">Biến động kỳ lọc</p>
              <p className="mt-2 text-2xl font-extrabold text-espresso-950 tabular-nums">
                {formatVnd(ledgerData?.period_net_delta ?? 0)}
              </p>
            </div>
            <div className="rounded-2xl border border-roast-300 bg-roast-50/70 p-4 shadow-xs">
              <p className="text-xs font-bold text-roast-800">Số dư két hiện tại</p>
              <p className="mt-2 text-2xl font-extrabold text-roast-900 tabular-nums">
                {formatVnd(ledgerData?.current_balance ?? 0)}
              </p>
            </div>
          </div>

          <div className="grid grid-cols-1 gap-3 rounded-2xl border border-cream-200 bg-white p-4 shadow-xs sm:grid-cols-3">
            <div className="relative">
              <Search className="pointer-events-none absolute top-1/2 left-3.5 h-4 w-4 -translate-y-1/2 text-espresso-400" />
              <input
                type="text"
                value={ledgerSearch}
                onChange={(e) => {
                  setLedgerSearch(e.target.value);
                  setLedgerPage(1);
                }}
                placeholder="Tìm mã HD-..., thu ngân, ghi chú…"
                className="w-full rounded-xl border border-cream-200 bg-cream-50/60 py-2.5 pr-4 pl-10 text-sm outline-none focus:border-roast-500 focus:bg-white"
              />
            </div>
            <div className="flex gap-1.5">
              <input
                type="date"
                value={ledgerDate}
                onChange={(e) => {
                  setLedgerDate(e.target.value);
                  setLedgerPage(1);
                }}
                className="w-full rounded-xl border border-cream-200 bg-cream-50/60 px-3 py-2 text-xs font-semibold outline-none"
              />
              <button
                type="button"
                onClick={() => {
                  setLedgerDate(todayDateInputValue());
                  setLedgerPage(1);
                }}
                className="shrink-0 rounded-xl bg-cream-100 px-2.5 text-[11px] font-bold text-espresso-700 hover:bg-cream-200"
              >
                Hôm nay
              </button>
            </div>
            <select
              value={ledgerType}
              onChange={(e) => {
                setLedgerType(e.target.value as CashLedgerEntryType | '');
                setLedgerPage(1);
              }}
              className="rounded-xl border border-cream-200 bg-cream-50/60 px-3 py-2 text-xs font-semibold outline-none"
            >
              <option value="">Tất cả loại bút toán</option>
              <option value="sale_cash">Thu tiền mặt</option>
              <option value="refund_cash">Hoàn tiền mặt</option>
              <option value="adjustment">Điều chỉnh</option>
            </select>
          </div>

          <div className="overflow-hidden rounded-2xl border border-cream-200 bg-white shadow-xs">
            <div className="overflow-x-auto">
              <table className="w-full min-w-[920px] text-left text-xs">
                <thead className="border-b border-cream-200 bg-cream-50 text-[11px] font-bold tracking-wider text-espresso-600 uppercase">
                  <tr>
                    <th className="px-4 py-3">Mã HĐ</th>
                    <th className="px-4 py-3">Giờ</th>
                    <th className="px-4 py-3">Loại</th>
                    <th className="px-4 py-3 text-right">Cần thu</th>
                    <th className="px-4 py-3 text-right">Khách đưa</th>
                    <th className="px-4 py-3 text-right">Tiền thối</th>
                    <th className="px-4 py-3 text-right">Biến động két</th>
                    <th className="px-4 py-3 text-right">Số dư két</th>
                    <th className="px-4 py-3">Thu ngân</th>
                  </tr>
                </thead>
                <tbody className="divide-y divide-cream-100 tabular-nums">
                  {ledgerLoading ? (
                    <tr>
                      <td colSpan={9} className="px-4 py-12 text-center text-espresso-500">
                        <Loader2 className="mr-2 inline h-4 w-4 animate-spin" />
                        Đang tải…
                      </td>
                    </tr>
                  ) : !ledgerData || ledgerData.items.length === 0 ? (
                    <tr>
                      <td colSpan={9} className="px-4 py-12 text-center text-espresso-500">
                        Chưa có bút toán tiền mặt nào.
                      </td>
                    </tr>
                  ) : (
                    ledgerData.items.map((row) => (
                      <tr key={row.id} className="hover:bg-cream-50/60">
                        <td className="px-4 py-3">
                          <button
                            type="button"
                            onClick={() => void openOrderDetail(row.order_id)}
                            className="font-mono font-bold text-roast-700 hover:underline"
                          >
                            {row.invoice_number}
                          </button>
                        </td>
                        <td className="px-4 py-3 text-espresso-600">
                          {formatTimeVN(row.created_at, store?.timezone)}
                        </td>
                        <td className="px-4 py-3">
                          <span
                            className={`inline-flex rounded-full px-2 py-0.5 text-[10px] font-bold ${LEDGER_ENTRY_META[row.entry_type].badgeClass}`}
                          >
                            {LEDGER_ENTRY_META[row.entry_type].label}
                          </span>
                        </td>
                        <td className="px-4 py-3 text-right font-semibold text-espresso-800">
                          {formatVnd(row.cash_due)}
                        </td>
                        <td className="px-4 py-3 text-right text-espresso-700">
                          {row.cash_received > 0 ? formatVnd(row.cash_received) : '—'}
                        </td>
                        <td className="px-4 py-3 text-right text-espresso-700">
                          {row.change_given > 0 ? formatVnd(row.change_given) : '—'}
                        </td>
                        <td
                          className={`px-4 py-3 text-right font-extrabold ${
                            row.net_cash_delta >= 0 ? 'text-emerald-700' : 'text-rose-700'
                          }`}
                        >
                          {row.net_cash_delta >= 0 ? '+' : ''}
                          {formatVnd(row.net_cash_delta)}
                        </td>
                        <td className="px-4 py-3 text-right font-bold text-espresso-950">
                          {formatVnd(row.running_balance)}
                        </td>
                        <td className="px-4 py-3 font-medium text-espresso-700">
                          {row.cashier_name ?? '—'}
                        </td>
                      </tr>
                    ))
                  )}
                </tbody>
              </table>
            </div>

            {ledgerData && ledgerData.total_pages > 1 && (
              <div className="flex items-center justify-between border-t border-cream-200 bg-cream-50/60 px-4 py-3 text-xs">
                <span className="text-espresso-600 tabular-nums">
                  Trang {ledgerData.page}/{ledgerData.total_pages} · Tổng {ledgerData.total} bút toán
                </span>
                <div className="flex gap-1.5">
                  <button
                    type="button"
                    disabled={ledgerPage <= 1}
                    onClick={() => setLedgerPage((p) => p - 1)}
                    className="rounded-lg border border-cream-300 bg-white p-1.5 disabled:opacity-40"
                  >
                    <ChevronLeft className="h-4 w-4" />
                  </button>
                  <button
                    type="button"
                    disabled={ledgerPage >= ledgerData.total_pages}
                    onClick={() => setLedgerPage((p) => p + 1)}
                    className="rounded-lg border border-cream-300 bg-white p-1.5 disabled:opacity-40"
                  >
                    <ChevronRight className="h-4 w-4" />
                  </button>
                </div>
              </div>
            )}
          </div>
        </div>
      )}

      {/* ORDER DETAIL & REPRINT MODAL */}
      {selectedOrder && store && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-4 backdrop-blur-xs">
          <div className="flex max-h-[92vh] w-full max-w-4xl flex-col overflow-hidden rounded-3xl bg-cream-50 shadow-2xl">
            <div className="flex items-center justify-between border-b border-cream-200 bg-espresso-900 px-6 py-4 text-cream-50">
              <div>
                <p className="font-mono text-sm font-bold text-roast-300">
                  {selectedOrder.invoice_number}
                </p>
                <p className="text-xs text-espresso-300">
                  {ORDER_STATUS_META[selectedOrder.status].label} ·{' '}
                  {CHANNEL_META[selectedOrder.channel].label}
                  {selectedOrder.table_name ? ` · ${selectedOrder.table_name}` : ''}
                </p>
              </div>
              <button
                type="button"
                onClick={() => setSelectedOrder(null)}
                className="rounded-xl p-2 text-espresso-300 hover:bg-espresso-800 hover:text-white"
              >
                <X className="h-5 w-5" />
              </button>
            </div>

            <div className="grid flex-1 grid-cols-1 gap-6 overflow-y-auto p-6 lg:grid-cols-12">
              <div className="flex flex-col items-center lg:col-span-6">
                <ThermalReceipt
                  order={selectedOrder}
                  store={store}
                  paperWidth={receiptWidth}
                  onChangePaperWidth={setReceiptWidth}
                />
              </div>

              <div className="space-y-4 lg:col-span-6">
                {/* Cash Ledger Trace */}
                {canRefund && selectedOrder.items.some((it) => it.unit_cost_snapshot > 0) && (
                  <div className="rounded-2xl border border-roast-200 bg-roast-50/50 p-4">
                    <h4 className="mb-2 text-xs font-bold tracking-wider text-roast-900 uppercase">
                      Snapshot Giá vốn (COGS lúc bán)
                    </h4>
                    <div className="space-y-1 text-xs tabular-nums">
                      {selectedOrder.items.map((it) => (
                        <div key={it.id} className="flex justify-between">
                          <span className="text-espresso-700">
                            {it.quantity}× {it.product_name_snapshot}
                            {it.variant_name_snapshot ? ` (${it.variant_name_snapshot})` : ''}
                          </span>
                          <span className="font-bold text-roast-800">
                            {formatVnd(it.unit_cost_snapshot * it.quantity)} ({formatVnd(it.unit_cost_snapshot)}/ly)
                          </span>
                        </div>
                      ))}
                      <div className="mt-1 flex justify-between border-t border-roast-200 pt-1 font-extrabold text-roast-950">
                        <span>Tổng COGS hóa đơn:</span>
                        <span>
                          {formatVnd(
                            selectedOrder.items.reduce(
                              (sum, it) => sum + it.unit_cost_snapshot * it.quantity,
                              0,
                            ),
                          )}
                        </span>
                      </div>
                    </div>
                  </div>
                )}

                <div className="rounded-2xl border border-cream-200 bg-white p-4">
                  <h4 className="mb-2.5 text-xs font-bold tracking-wider text-espresso-700 uppercase">
                    Lưu vết Sổ cái Tiền mặt
                  </h4>
                  {selectedOrder.cash_ledger_entries.length === 0 ? (
                    <p className="text-xs text-espresso-500">
                      Hóa đơn này không có biến động tiền mặt.
                    </p>
                  ) : (
                    <div className="space-y-2 text-xs tabular-nums">
                      {selectedOrder.cash_ledger_entries.map((entry) => (
                        <div
                          key={entry.id}
                          className="rounded-xl bg-cream-50 p-3 ring-1 ring-cream-200"
                        >
                          <div className="flex items-center justify-between font-bold">
                            <span
                              className={`rounded-full px-2 py-0.5 text-[10px] ${LEDGER_ENTRY_META[entry.entry_type].badgeClass}`}
                            >
                              {LEDGER_ENTRY_META[entry.entry_type].label}
                            </span>
                            <span
                              className={
                                entry.net_cash_delta >= 0
                                  ? 'text-emerald-700'
                                  : 'text-rose-700'
                              }
                            >
                              {entry.net_cash_delta >= 0 ? '+' : ''}
                              {formatVnd(entry.net_cash_delta)}
                            </span>
                          </div>
                          <p className="mt-1.5 text-espresso-600">
                            Cần thu: {formatVnd(entry.cash_due)} · Khách đưa:{' '}
                            {formatVnd(entry.cash_received)} · Thối:{' '}
                            {formatVnd(entry.change_given)}
                          </p>
                          <p className="mt-0.5 text-espresso-500">
                            Số dư sau bút toán: <strong>{formatVnd(entry.running_balance)}</strong>
                            {entry.cashier_name ? ` · ${entry.cashier_name}` : ''}
                          </p>
                        </div>
                      ))}
                    </div>
                  )}
                </div>

                {/* Actions */}
                <div className="flex flex-wrap gap-2">
                  {selectedOrder.status === 'open' && (
                    <>
                      <button
                        type="button"
                        onClick={() => {
                          setSelectedOrder(null);
                          navigate(`/pos?orderId=${encodeURIComponent(selectedOrder.id)}`);
                        }}
                        className="rounded-xl bg-roast-600 px-4 py-2.5 text-xs font-bold text-white hover:bg-roast-700"
                      >
                        Mở trên POS để thanh toán
                      </button>
                      {['admin', 'manager', 'cashier'].includes(user?.role ?? '') && (
                        <button
                          type="button"
                          onClick={() => {
                            setReasonText('');
                            setReasonModal({ mode: 'cancel', order: selectedOrder });
                          }}
                          className="inline-flex items-center gap-1.5 rounded-xl border border-orange-300 bg-orange-50 px-4 py-2.5 text-xs font-bold text-orange-800 hover:bg-orange-100"
                        >
                          <Ban className="h-3.5 w-3.5" />
                          Hủy đơn nháp
                        </button>
                      )}
                    </>
                  )}
                  {selectedOrder.status === 'paid' && canRefund && (
                    <button
                      type="button"
                      onClick={() => {
                        setReasonText('');
                        setRestoreInventory(false);
                        setReasonModal({ mode: 'refund', order: selectedOrder });
                      }}
                      className="inline-flex items-center gap-1.5 rounded-xl border border-rose-300 bg-rose-50 px-4 py-2.5 text-xs font-bold text-rose-800 hover:bg-rose-100"
                    >
                      <RotateCcw className="h-3.5 w-3.5" />
                      Hoàn tiền hóa đơn
                    </button>
                  )}
                </div>
              </div>
            </div>
          </div>
        </div>
      )}

      {/* CANCEL / REFUND REASON MODAL */}
      {reasonModal && (
        <div className="fixed inset-0 z-[60] flex items-center justify-center bg-black/60 p-4">
          <div className="w-full max-w-md rounded-3xl bg-white p-6 shadow-2xl">
            <h3 className="text-lg font-bold text-espresso-950">
              {reasonModal.mode === 'refund'
                ? `Hoàn tiền ${reasonModal.order.invoice_number}`
                : `Hủy đơn nháp ${reasonModal.order.invoice_number}`}
            </h3>
            <p className="mt-1 text-xs text-espresso-500">
              {reasonModal.mode === 'refund'
                ? 'Hóa đơn không bị xóa vật lý. Hệ thống sẽ ghi nhật ký thao tác và sinh bút toán đảo trên sổ tiền mặt nếu có thanh toán tiền mặt.'
                : 'Bắt buộc nhập lý do hủy đơn để lưu vết kiểm toán.'}
            </p>
            <textarea
              rows={3}
              value={reasonText}
              onChange={(e) => setReasonText(e.target.value)}
              placeholder="Nhập lý do chi tiết…"
              className="mt-4 w-full rounded-xl border border-cream-300 p-3 text-sm outline-none focus:border-roast-500"
            />
            {reasonModal.mode === 'refund' && (
              <label className="mt-3 flex cursor-pointer items-center gap-2 rounded-xl bg-cream-50 px-3 py-2.5 text-xs font-semibold text-espresso-800 ring-1 ring-cream-200">
                <input
                  type="checkbox"
                  checked={restoreInventory}
                  onChange={(e) => setRestoreInventory(e.target.checked)}
                  className="h-4 w-4 accent-emerald-600"
                />
                Hoàn lại nguyên liệu đã trừ vào kho (nếu chưa pha chế)
              </label>
            )}
            <div className="mt-5 flex justify-end gap-2">
              <button
                type="button"
                onClick={() => setReasonModal(null)}
                className="rounded-xl border border-cream-300 px-4 py-2 text-xs font-bold text-espresso-700"
              >
                Đóng
              </button>
              <button
                type="button"
                disabled={!reasonText.trim() || actionMutation.isPending}
                onClick={() => actionMutation.mutate()}
                className={`rounded-xl px-5 py-2 text-xs font-bold text-white disabled:opacity-50 ${
                  reasonModal.mode === 'refund' ? 'bg-rose-600' : 'bg-orange-600'
                }`}
              >
                {reasonModal.mode === 'refund' ? 'Xác nhận hoàn tiền' : 'Xác nhận hủy đơn'}
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
