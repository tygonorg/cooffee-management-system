import { useCallback, useEffect, useMemo, useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import {
  AlertCircle,
  ArrowDownCircle,
  ArrowUpCircle,
  Banknote,
  Calculator,
  CheckCircle2,
  Clock,
  CreditCard,
  History,
  KeyRound,
  Loader2,
  Lock,
  Plus,
  Printer,
  Receipt,
  ShieldCheck,
  Wallet,
  X,
} from 'lucide-react';
import { api } from '../api/client';
import { ShiftZReportReceipt } from '../components/ShiftZReportReceipt';
import { useAuth } from '../contexts/AuthContext';
import { useRealtimeEvents } from '../hooks/useRealtimeEvents';
import type { CashMovementType, ShiftDetail } from '../types';
import {
  LEDGER_ENTRY_META,
  MOVEMENT_TYPE_META,
  VND_DENOMINATIONS,
  formatDateTimeVN,
  formatTimeVN,
  formatVnd,
} from '../utils/format';

function emptyDenominations(): Record<string, number> {
  const obj: Record<string, number> = {};
  for (const d of VND_DENOMINATIONS) {
    obj[String(d)] = 0;
  }
  return obj;
}

export function ShiftsPage() {
  const { user } = useAuth();
  const queryClient = useQueryClient();

  const [tab, setTab] = useState<'current' | 'history'>('current');
  const [feedback, setFeedback] = useState<{ kind: 'success' | 'error'; text: string } | null>(null);

  // Open shift form
  const [openingFloatInput, setOpeningFloatInput] = useState<string>('0');
  const [openingNote, setOpeningNote] = useState<string>('');
  const [initializedOpeningFloat, setInitializedOpeningFloat] = useState(false);

  // Movement modal
  const [movementModalOpen, setMovementModalOpen] = useState(false);
  const [movementType, setMovementType] = useState<CashMovementType>('cash_out');
  const [movementAmount, setMovementAmount] = useState<string>('');
  const [movementReason, setMovementReason] = useState<string>('');
  const [movementPin, setMovementPin] = useState<string>('');

  // Close shift modal
  const [closeModalOpen, setCloseModalOpen] = useState(false);
  const [denoms, setDenoms] = useState<Record<string, number>>(emptyDenominations);
  const [varianceReason, setVarianceReason] = useState('');
  const [nextShiftFloatInput, setNextShiftFloatInput] = useState<string>('0');
  const [cashDroppedInput, setCashDroppedInput] = useState<string>('0');
  const [handoverPin, setHandoverPin] = useState('');
  const [closingNote, setClosingNote] = useState('');

  // Z-Report print modal
  const [reportShift, setReportShift] = useState<ShiftDetail | null>(null);
  const [paperWidth, setPaperWidth] = useState<'80mm' | '58mm'>('80mm');

  // History filter
  const [historyDate, setHistoryDate] = useState('');
  const [historyPage, setHistoryPage] = useState(1);

  const handleRealtime = useCallback(
    (eventName: string) => {
      if (
        eventName === 'shift.opened' ||
        eventName === 'shift.closed' ||
        eventName === 'shift.movement_created' ||
        eventName === 'order.paid' ||
        eventName === 'order.refunded'
      ) {
        void queryClient.invalidateQueries({ queryKey: ['current-shift'] });
        void queryClient.invalidateQueries({ queryKey: ['shifts-history'] });
      }
    },
    [queryClient],
  );

  useRealtimeEvents(handleRealtime, Boolean(user));

  const { data: store } = useQuery({
    queryKey: ['settings'],
    queryFn: api.getSettings,
  });

  useEffect(() => {
    if (store?.receipt_paper_width) {
      setPaperWidth(store.receipt_paper_width);
    }
  }, [store?.receipt_paper_width]);

  const { data: currentShiftData, isLoading } = useQuery({
    queryKey: ['current-shift'],
    queryFn: api.getCurrentShift,
  });

  const activeShift = currentShiftData?.active_shift ?? null;
  const lastClosed = currentShiftData?.last_closed_shift ?? null;

  useEffect(() => {
    if (!initializedOpeningFloat && currentShiftData) {
      setOpeningFloatInput(String(currentShiftData.suggested_opening_float ?? 0));
      setInitializedOpeningFloat(true);
    }
  }, [currentShiftData, initializedOpeningFloat]);

  const { data: historyData, isLoading: historyLoading } = useQuery({
    queryKey: ['shifts-history', historyDate, historyPage],
    queryFn: () =>
      api.listShifts({
        date: historyDate || undefined,
        page: historyPage,
        page_size: 15,
      }),
    enabled: tab === 'history',
  });

  const actualCashTotal = useMemo(
    () =>
      VND_DENOMINATIONS.reduce(
        (sum, denom) => sum + denom * Math.max(0, Math.floor(denoms[String(denom)] || 0)),
        0,
      ),
    [denoms],
  );

  const expectedCash = activeShift?.expected_cash ?? 0;
  const cashVariance = actualCashTotal - expectedCash;
  const nextShiftFloat = Math.max(0, Math.floor(Number(nextShiftFloatInput) || 0));
  const cashDropped = Math.max(0, Math.floor(Number(cashDroppedInput) || 0));
  const splitMatches = cashDropped + nextShiftFloat === actualCashTotal;

  const openShiftMutation = useMutation({
    mutationFn: () =>
      api.openShift({
        opening_float: Math.max(0, Math.floor(Number(openingFloatInput) || 0)),
        opening_note: openingNote.trim(),
      }),
    onSuccess: (shift) => {
      setFeedback({ kind: 'success', text: `Đã mở ca ${shift.shift_code} thành công!` });
      setOpeningNote('');
      void queryClient.invalidateQueries({ queryKey: ['current-shift'] });
      void queryClient.invalidateQueries({ queryKey: ['shifts-history'] });
    },
    onError: (err) => {
      setFeedback({
        kind: 'error',
        text: err instanceof Error ? err.message : 'Mở ca thất bại.',
      });
    },
  });

  const movementMutation = useMutation({
    mutationFn: () =>
      api.createCashMovement({
        movement_type: movementType,
        amount: Math.floor(Number(movementAmount) || 0),
        reason: movementReason.trim(),
        approved_by_pin: movementPin.trim() || undefined,
      }),
    onSuccess: (res) => {
      setMovementModalOpen(false);
      setMovementAmount('');
      setMovementReason('');
      setMovementPin('');
      setFeedback({
        kind: 'success',
        text: `Đã lập phiếu ${MOVEMENT_TYPE_META[res.movement.movement_type].label} (${formatVnd(res.movement.amount)}).`,
      });
      void queryClient.invalidateQueries({ queryKey: ['current-shift'] });
    },
    onError: (err) => {
      setFeedback({
        kind: 'error',
        text: err instanceof Error ? err.message : 'Không thể lập phiếu thu/chi lẻ.',
      });
    },
  });

  const closeShiftMutation = useMutation({
    mutationFn: () =>
      api.closeShift({
        denominations: denoms,
        actual_cash: actualCashTotal,
        variance_reason: varianceReason.trim(),
        cash_dropped_to_safe: cashDropped,
        next_shift_float: nextShiftFloat,
        handover_to_pin: handoverPin.trim() || undefined,
        closing_note: closingNote.trim(),
      }),
    onSuccess: (closed) => {
      setCloseModalOpen(false);
      setHandoverPin('');
      setClosingNote('');
      setVarianceReason('');
      setDenoms(emptyDenominations());
      setInitializedOpeningFloat(false);
      setReportShift(closed);
      setFeedback({
        kind: 'success',
        text: `Đã chốt & bàn giao ca ${closed.shift_code} thành công!`,
      });
      void queryClient.invalidateQueries({ queryKey: ['current-shift'] });
      void queryClient.invalidateQueries({ queryKey: ['shifts-history'] });
    },
    onError: (err) => {
      setFeedback({
        kind: 'error',
        text: err instanceof Error ? err.message : 'Chốt ca thất bại.',
      });
    },
  });

  const handleOpenCloseModal = () => {
    setFeedback(null);
    setDenoms(emptyDenominations());
    setVarianceReason('');
    setNextShiftFloatInput(String(activeShift?.opening_float ?? 0));
    setCashDroppedInput('0');
    setHandoverPin('');
    setClosingNote('');
    setCloseModalOpen(true);
  };

  const handleAutoSplitKeepFloat = (keepAmount: number) => {
    const keep = Math.max(0, Math.min(actualCashTotal, keepAmount));
    setNextShiftFloatInput(String(keep));
    setCashDroppedInput(String(actualCashTotal - keep));
  };

  const handleOpenHistoryDetail = async (id: string) => {
    try {
      const detail = await api.getShift(id);
      setReportShift(detail);
    } catch (err) {
      setFeedback({
        kind: 'error',
        text: err instanceof Error ? err.message : 'Không tải được biên bản ca.',
      });
    }
  };

  return (
    <div className="space-y-5">
      {/* Tabs */}
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="inline-flex rounded-xl border border-cream-200 bg-white p-1 shadow-xs">
          <button
            type="button"
            onClick={() => setTab('current')}
            className={`inline-flex items-center gap-1.5 rounded-lg px-4 py-2 text-xs font-bold transition ${
              tab === 'current'
                ? 'bg-espresso-900 text-cream-50 shadow-xs'
                : 'text-espresso-700 hover:bg-cream-100'
            }`}
          >
            <Clock className="h-4 w-4" />
            Ca hiện tại
            {activeShift && (
              <span className="ml-1 rounded-full bg-emerald-500 px-1.5 py-0.5 text-[10px] text-white">
                MỞ
              </span>
            )}
          </button>
          <button
            type="button"
            onClick={() => setTab('history')}
            className={`inline-flex items-center gap-1.5 rounded-lg px-4 py-2 text-xs font-bold transition ${
              tab === 'history'
                ? 'bg-espresso-900 text-cream-50 shadow-xs'
                : 'text-espresso-700 hover:bg-cream-100'
            }`}
          >
            <History className="h-4 w-4" />
            Lịch sử Ca &amp; Z-Report
          </button>
        </div>

        {activeShift && tab === 'current' && (
          <div className="flex flex-wrap items-center gap-2">
            <button
              type="button"
              onClick={() => setReportShift(activeShift)}
              className="inline-flex items-center gap-1.5 rounded-xl border border-cream-300 bg-white px-3.5 py-2 text-xs font-bold text-espresso-800 hover:bg-cream-100"
            >
              <Printer className="h-4 w-4" />
              In X-Report tạm
            </button>
            <button
              type="button"
              onClick={() => {
                setMovementType('cash_out');
                setMovementModalOpen(true);
              }}
              className="inline-flex items-center gap-1.5 rounded-xl bg-amber-500 px-3.5 py-2 text-xs font-bold text-white hover:bg-amber-600"
            >
              <Plus className="h-4 w-4" />
              Thu/Chi lẻ &amp; Nộp giữa ca
            </button>
            <button
              type="button"
              onClick={handleOpenCloseModal}
              className="inline-flex items-center gap-1.5 rounded-xl bg-espresso-900 px-4 py-2 text-xs font-bold text-cream-50 shadow-xs hover:bg-espresso-800"
            >
              <Lock className="h-4 w-4 text-roast-400" />
              Đóng ca &amp; Bàn giao PIN
            </button>
          </div>
        )}
      </div>

      {feedback && (
        <div
          className={`flex items-center justify-between gap-3 rounded-2xl px-4 py-3 text-sm font-medium ${
            feedback.kind === 'success'
              ? 'border border-emerald-200 bg-emerald-50 text-emerald-800'
              : 'border border-rose-200 bg-rose-50 text-rose-800'
          }`}
        >
          <span className="flex items-center gap-2">
            {feedback.kind === 'success' ? (
              <CheckCircle2 className="h-4 w-4 shrink-0" />
            ) : (
              <AlertCircle className="h-4 w-4 shrink-0" />
            )}
            {feedback.text}
          </span>
          <button type="button" onClick={() => setFeedback(null)}>
            <X className="h-4 w-4" />
          </button>
        </div>
      )}

      {tab === 'current' ? (
        isLoading ? (
          <div className="flex items-center justify-center rounded-3xl border border-cream-200 bg-white py-20 text-sm text-espresso-500">
            <Loader2 className="mr-2 h-5 w-5 animate-spin text-roast-600" />
            Đang tải thông tin ca làm việc…
          </div>
        ) : !activeShift ? (
          /* OPEN SHIFT FORM */
          <div className="mx-auto max-w-xl rounded-3xl border border-cream-200 bg-white p-6 shadow-xs sm:p-8">
            <div className="flex items-center gap-3">
              <div className="flex h-12 w-12 items-center justify-center rounded-2xl bg-roast-100 text-roast-700">
                <Clock className="h-6 w-6" />
              </div>
              <div>
                <h2 className="text-xl font-bold text-espresso-950">Mở ca làm việc mới</h2>
                <p className="text-xs text-espresso-500">
                  Mọi hóa đơn thanh toán khi ca đang mở sẽ tự động gắn vào sổ két ca này.
                </p>
              </div>
            </div>

            {lastClosed && (
              <div className="mt-5 rounded-2xl border border-sky-200 bg-sky-50/70 p-4 text-xs text-sky-900">
                <p className="font-bold">Kế thừa từ ca trước: {lastClosed.shift_code}</p>
                <p className="mt-1">
                  Đóng lúc {lastClosed.closed_at ? formatDateTimeVN(lastClosed.closed_at) : '—'} ·
                  Người giao: <strong>{lastClosed.closed_by_name ?? lastClosed.opened_by_name ?? '—'}</strong>
                  {lastClosed.handover_to_user_name
                    ? ` · Người nhận PIN: ${lastClosed.handover_to_user_name}`
                    : ''}
                </p>
                <p className="mt-1 text-sm font-extrabold text-sky-800 tabular-nums">
                  Tiền lẻ để lại đầu két gợi ý: {formatVnd(lastClosed.next_shift_float)}
                </p>
              </div>
            )}

            <div className="mt-5 space-y-4">
              <div>
                <label className="mb-1.5 block text-xs font-bold text-espresso-800">
                  Tiền lẻ đầu két (VNĐ)
                </label>
                <input
                  type="number"
                  min={0}
                  step={1000}
                  value={openingFloatInput}
                  onChange={(e) => setOpeningFloatInput(e.target.value)}
                  className="w-full rounded-xl border border-cream-300 bg-cream-50/70 px-4 py-3 text-lg font-extrabold text-espresso-950 tabular-nums outline-none focus:border-roast-500 focus:bg-white"
                />
                <div className="mt-2 flex flex-wrap gap-2">
                  {[0, 500_000, 1_000_000, 2_000_000].map((preset) => (
                    <button
                      key={preset}
                      type="button"
                      onClick={() => setOpeningFloatInput(String(preset))}
                      className="rounded-lg bg-cream-100 px-3 py-1.5 text-xs font-bold text-espresso-700 hover:bg-cream-200 tabular-nums"
                    >
                      {formatVnd(preset)}
                    </button>
                  ))}
                  {lastClosed && lastClosed.next_shift_float > 0 && (
                    <button
                      type="button"
                      onClick={() => setOpeningFloatInput(String(lastClosed.next_shift_float))}
                      className="rounded-lg bg-sky-100 px-3 py-1.5 text-xs font-bold text-sky-800 hover:bg-sky-200 tabular-nums"
                    >
                      Kế thừa {formatVnd(lastClosed.next_shift_float)}
                    </button>
                  )}
                </div>
              </div>

              <div>
                <label className="mb-1.5 block text-xs font-bold text-espresso-800">
                  Ghi chú mở ca (tùy chọn)
                </label>
                <input
                  type="text"
                  value={openingNote}
                  onChange={(e) => setOpeningNote(e.target.value)}
                  placeholder="VD: Đã kiểm khớp tiền lẻ đầu ca sáng…"
                  className="w-full rounded-xl border border-cream-300 bg-cream-50/70 px-4 py-2.5 text-sm outline-none focus:border-roast-500 focus:bg-white"
                />
              </div>

              <button
                type="button"
                disabled={openShiftMutation.isPending}
                onClick={() => openShiftMutation.mutate()}
                className="inline-flex w-full items-center justify-center gap-2 rounded-2xl bg-espresso-900 py-3.5 text-sm font-bold text-cream-50 shadow-sm transition hover:bg-espresso-800 disabled:opacity-50"
              >
                {openShiftMutation.isPending && <Loader2 className="h-4 w-4 animate-spin" />}
                Mở ca làm việc ngay
              </button>
            </div>
          </div>
        ) : (
          /* ACTIVE SHIFT DASHBOARD */
          <div className="space-y-5">
            {/* Shift Info Banner */}
            <div className="rounded-3xl bg-espresso-900 p-5 text-cream-50 shadow-sm">
              <div className="flex flex-wrap items-center justify-between gap-4">
                <div>
                  <span className="inline-flex items-center gap-1.5 rounded-full bg-emerald-500/20 px-3 py-1 text-xs font-bold text-emerald-300 ring-1 ring-emerald-400/40">
                    <span className="h-2 w-2 rounded-full bg-emerald-400" />
                    Ca đang hoạt động
                  </span>
                  <h2 className="mt-2 text-2xl font-extrabold tracking-tight tabular-nums">
                    {activeShift.shift_code}
                  </h2>
                  <p className="mt-0.5 text-xs text-espresso-300">
                    Người mở: <strong className="text-cream-100">{activeShift.opened_by_name ?? '—'}</strong> ·
                    Bắt đầu lúc <span className="tabular-nums">{formatDateTimeVN(activeShift.opened_at)}</span>
                    {activeShift.opening_note ? ` · ${activeShift.opening_note}` : ''}
                  </p>
                </div>

                <div className="rounded-2xl bg-espresso-950/60 px-5 py-3 text-right ring-1 ring-espresso-700">
                  <p className="text-[11px] font-semibold tracking-wider text-espresso-300 uppercase">
                    Tiền mặt lý thuyết trong két
                  </p>
                  <p className="mt-1 text-2xl font-extrabold text-roast-300 tabular-nums">
                    {formatVnd(activeShift.expected_cash)}
                  </p>
                </div>
              </div>

              <div className="mt-4 rounded-xl bg-espresso-950/40 px-4 py-2.5 text-[11px] text-espresso-200 tabular-nums">
                Công thức két: <strong>{formatVnd(activeShift.opening_float)}</strong> (đầu ca) +{' '}
                <strong className="text-emerald-300">{formatVnd(activeShift.total_cash_sales)}</strong> (thu TM HĐ) −{' '}
                <strong className="text-rose-300">{formatVnd(activeShift.total_cash_refunds)}</strong> (hoàn TM) +{' '}
                <strong className="text-emerald-300">{formatVnd(activeShift.total_cash_in)}</strong> (thu lẻ) −{' '}
                <strong className="text-rose-300">{formatVnd(activeShift.total_cash_out)}</strong> (chi lẻ) −{' '}
                <strong className="text-indigo-300">{formatVnd(activeShift.total_cash_drop)}</strong> (nộp giữa ca) ={' '}
                <strong className="text-roast-300">{formatVnd(activeShift.expected_cash)}</strong>
              </div>
            </div>

            {/* KPI Grid */}
            <div className="grid grid-cols-2 gap-3 lg:grid-cols-4">
              <div className="rounded-2xl border border-cream-200 bg-white p-4 shadow-xs">
                <div className="flex items-center justify-between text-xs text-espresso-500">
                  <span>Tiền đầu két</span>
                  <Wallet className="h-4 w-4 text-roast-600" />
                </div>
                <p className="mt-2 text-lg font-extrabold text-espresso-950 tabular-nums">
                  {formatVnd(activeShift.opening_float)}
                </p>
              </div>
              <div className="rounded-2xl border border-cream-200 bg-white p-4 shadow-xs">
                <div className="flex items-center justify-between text-xs text-espresso-500">
                  <span>Thu tiền mặt (HĐ)</span>
                  <Banknote className="h-4 w-4 text-emerald-600" />
                </div>
                <p className="mt-2 text-lg font-extrabold text-emerald-700 tabular-nums">
                  +{formatVnd(activeShift.total_cash_sales)}
                </p>
                <p className="text-[11px] text-espresso-400">
                  Hoàn TM: -{formatVnd(activeShift.total_cash_refunds)}
                </p>
              </div>
              <div className="rounded-2xl border border-cream-200 bg-white p-4 shadow-xs">
                <div className="flex items-center justify-between text-xs text-espresso-500">
                  <span>VietQR / Thẻ / Ví</span>
                  <CreditCard className="h-4 w-4 text-sky-600" />
                </div>
                <p className="mt-2 text-lg font-extrabold text-sky-700 tabular-nums">
                  {formatVnd(
                    activeShift.total_bank_transfer +
                      activeShift.total_card_sales +
                      activeShift.total_ewallet_sales,
                  )}
                </p>
                <p className="text-[11px] text-espresso-400 tabular-nums">
                  CK {formatVnd(activeShift.total_bank_transfer)} · Thẻ {formatVnd(activeShift.total_card_sales)} · Ví {formatVnd(activeShift.total_ewallet_sales)}
                </p>
              </div>
              <div className="rounded-2xl border border-cream-200 bg-white p-4 shadow-xs">
                <div className="flex items-center justify-between text-xs text-espresso-500">
                  <span>Số hóa đơn &amp; Thu/Chi lẻ</span>
                  <Receipt className="h-4 w-4 text-indigo-600" />
                </div>
                <p className="mt-2 text-lg font-extrabold text-espresso-950 tabular-nums">
                  {activeShift.total_orders_count} hóa đơn
                </p>
                <p className="text-[11px] text-espresso-400 tabular-nums">
                  +{formatVnd(activeShift.total_cash_in)} / -{formatVnd(activeShift.total_cash_out + activeShift.total_cash_drop)}
                </p>
              </div>
            </div>

            {/* Cash Movements Table */}
            <div className="rounded-3xl border border-cream-200 bg-white shadow-xs">
              <div className="flex items-center justify-between border-b border-cream-200 px-5 py-4">
                <div>
                  <h3 className="text-sm font-bold text-espresso-950">
                    Phiếu Thu/Chi lẻ &amp; Nộp tiền giữa ca ({activeShift.cash_movements.length})
                  </h3>
                  <p className="text-xs text-espresso-500">
                    Tách biệt khỏi sổ cái tiền mặt hóa đơn để đối soát rõ ràng khi bàn giao
                  </p>
                </div>
                <button
                  type="button"
                  onClick={() => setMovementModalOpen(true)}
                  className="inline-flex items-center gap-1 rounded-xl bg-cream-100 px-3 py-1.5 text-xs font-bold text-espresso-800 hover:bg-cream-200"
                >
                  <Plus className="h-3.5 w-3.5" />
                  Lập phiếu
                </button>
              </div>
              {activeShift.cash_movements.length === 0 ? (
                <p className="px-5 py-8 text-center text-xs text-espresso-400">
                  Chưa có phiếu thu/chi lẻ hoặc nộp tiền giữa ca nào.
                </p>
              ) : (
                <div className="overflow-x-auto">
                  <table className="w-full text-left text-xs">
                    <thead className="bg-cream-50 text-[11px] font-bold text-espresso-600 uppercase">
                      <tr>
                        <th className="px-5 py-3">Giờ</th>
                        <th className="px-4 py-3">Loại phiếu</th>
                        <th className="px-4 py-3">Lý do</th>
                        <th className="px-4 py-3 text-right">Số tiền</th>
                        <th className="px-4 py-3">Người lập</th>
                        <th className="px-5 py-3">Người duyệt PIN</th>
                      </tr>
                    </thead>
                    <tbody className="divide-y divide-cream-100">
                      {activeShift.cash_movements.map((m) => {
                        const meta = MOVEMENT_TYPE_META[m.movement_type];
                        return (
                          <tr key={m.id} className="hover:bg-cream-50/60">
                            <td className="px-5 py-3 tabular-nums text-espresso-600">
                              {formatTimeVN(m.created_at)}
                            </td>
                            <td className="px-4 py-3">
                              <span className={`inline-flex rounded-full px-2.5 py-0.5 text-[11px] font-bold ${meta.badgeClass}`}>
                                {meta.label}
                              </span>
                            </td>
                            <td className="px-4 py-3 font-medium text-espresso-900">{m.reason}</td>
                            <td className="px-4 py-3 text-right font-extrabold tabular-nums">
                              <span
                                className={
                                  m.movement_type === 'cash_in'
                                    ? 'text-emerald-700'
                                    : 'text-rose-700'
                                }
                              >
                                {meta.sign}
                                {formatVnd(m.amount)}
                              </span>
                            </td>
                            <td className="px-4 py-3 text-espresso-600">{m.created_by_name ?? '—'}</td>
                            <td className="px-5 py-3 text-espresso-600">{m.approved_by_name ?? '—'}</td>
                          </tr>
                        );
                      })}
                    </tbody>
                  </table>
                </div>
              )}
            </div>

            {/* 100% Cash Invoices Table */}
            <div className="rounded-3xl border border-cream-200 bg-white shadow-xs">
              <div className="border-b border-cream-200 px-5 py-4">
                <h3 className="text-sm font-bold text-espresso-950">
                  Bảng kê 100% hóa đơn tiền mặt trong ca ({activeShift.cash_ledger_entries.length})
                </h3>
                <p className="text-xs text-espresso-500">
                  Truy vết chi tiết từng hóa đơn tiền mặt gắn shift_id = {activeShift.shift_code}
                </p>
              </div>
              {activeShift.cash_ledger_entries.length === 0 ? (
                <p className="px-5 py-8 text-center text-xs text-espresso-400">
                  Chưa phát sinh giao dịch tiền mặt theo hóa đơn trong ca này.
                </p>
              ) : (
                <div className="overflow-x-auto">
                  <table className="w-full text-left text-xs">
                    <thead className="bg-cream-50 text-[11px] font-bold text-espresso-600 uppercase">
                      <tr>
                        <th className="px-5 py-3">Mã HĐ</th>
                        <th className="px-4 py-3">Giờ</th>
                        <th className="px-4 py-3">Loại</th>
                        <th className="px-4 py-3 text-right">Cần thu</th>
                        <th className="px-4 py-3 text-right">Khách đưa</th>
                        <th className="px-4 py-3 text-right">Tiền thối</th>
                        <th className="px-4 py-3 text-right">Thực vào két</th>
                        <th className="px-5 py-3">Thu ngân</th>
                      </tr>
                    </thead>
                    <tbody className="divide-y divide-cream-100">
                      {activeShift.cash_ledger_entries.map((entry) => {
                        const meta = LEDGER_ENTRY_META[entry.entry_type];
                        return (
                          <tr key={entry.id} className="hover:bg-cream-50/60">
                            <td className="px-5 py-3 font-bold text-espresso-950 tabular-nums">
                              {entry.invoice_number}
                            </td>
                            <td className="px-4 py-3 text-espresso-600 tabular-nums">
                              {formatTimeVN(entry.created_at)}
                            </td>
                            <td className="px-4 py-3">
                              <span className={`inline-flex rounded-full px-2 py-0.5 text-[10px] font-bold ${meta.badgeClass}`}>
                                {meta.label}
                              </span>
                            </td>
                            <td className="px-4 py-3 text-right tabular-nums">
                              {formatVnd(entry.cash_due)}
                            </td>
                            <td className="px-4 py-3 text-right tabular-nums">
                              {formatVnd(entry.cash_received)}
                            </td>
                            <td className="px-4 py-3 text-right tabular-nums text-espresso-600">
                              {formatVnd(entry.change_given)}
                            </td>
                            <td className="px-4 py-3 text-right font-extrabold tabular-nums">
                              <span className={entry.net_cash_delta >= 0 ? 'text-emerald-700' : 'text-rose-700'}>
                                {entry.net_cash_delta >= 0 ? '+' : ''}
                                {formatVnd(entry.net_cash_delta)}
                              </span>
                            </td>
                            <td className="px-5 py-3 text-espresso-600">
                              {entry.cashier_name ?? '—'}
                            </td>
                          </tr>
                        );
                      })}
                    </tbody>
                  </table>
                </div>
              )}
            </div>
          </div>
        )
      ) : (
        /* SHIFT HISTORY TAB */
        <div className="space-y-4">
          <div className="flex flex-wrap items-center gap-3 rounded-2xl border border-cream-200 bg-white p-4 shadow-xs">
            <label className="text-xs font-bold text-espresso-700">Lọc theo ngày:</label>
            <input
              type="date"
              value={historyDate}
              onChange={(e) => {
                setHistoryDate(e.target.value);
                setHistoryPage(1);
              }}
              className="rounded-xl border border-cream-300 bg-cream-50 px-3 py-2 text-xs font-semibold outline-none focus:border-roast-500"
            />
            {historyDate && (
              <button
                type="button"
                onClick={() => setHistoryDate('')}
                className="text-xs font-semibold text-roast-700 hover:underline"
              >
                Xem tất cả
              </button>
            )}
          </div>

          <div className="overflow-hidden rounded-3xl border border-cream-200 bg-white shadow-xs">
            {historyLoading ? (
              <div className="flex justify-center py-16">
                <Loader2 className="h-6 w-6 animate-spin text-roast-600" />
              </div>
            ) : !historyData || historyData.items.length === 0 ? (
              <p className="py-16 text-center text-sm text-espresso-400">
                Chưa có lịch sử ca làm việc.
              </p>
            ) : (
              <div className="overflow-x-auto">
                <table className="w-full text-left text-xs">
                  <thead className="bg-cream-50 text-[11px] font-bold text-espresso-600 uppercase">
                    <tr>
                      <th className="px-5 py-3">Mã ca</th>
                      <th className="px-4 py-3">Trạng thái</th>
                      <th className="px-4 py-3">Mở ca</th>
                      <th className="px-4 py-3 text-right">Đầu két</th>
                      <th className="px-4 py-3 text-right">Lý thuyết</th>
                      <th className="px-4 py-3 text-right">Thực đếm</th>
                      <th className="px-4 py-3 text-right">Chênh lệch</th>
                      <th className="px-4 py-3">Bàn giao PIN</th>
                      <th className="px-5 py-3 text-right">Biên bản</th>
                    </tr>
                  </thead>
                  <tbody className="divide-y divide-cream-100">
                    {historyData.items.map((s) => (
                      <tr key={s.id} className="hover:bg-cream-50/70">
                        <td className="px-5 py-3 font-bold text-espresso-950 tabular-nums">
                          {s.shift_code}
                        </td>
                        <td className="px-4 py-3">
                          <span
                            className={`inline-flex rounded-full px-2 py-0.5 text-[10px] font-bold ${
                              s.status === 'open'
                                ? 'bg-emerald-50 text-emerald-700 ring-1 ring-emerald-200'
                                : 'bg-slate-100 text-slate-600 ring-1 ring-slate-200'
                            }`}
                          >
                            {s.status === 'open' ? 'Đang mở' : 'Đã chốt'}
                          </span>
                        </td>
                        <td className="px-4 py-3 text-espresso-600 tabular-nums">
                          {formatDateTimeVN(s.opened_at)}
                          <p className="text-[10px] text-espresso-400">{s.opened_by_name ?? '—'}</p>
                        </td>
                        <td className="px-4 py-3 text-right tabular-nums">
                          {formatVnd(s.opening_float)}
                        </td>
                        <td className="px-4 py-3 text-right font-semibold tabular-nums">
                          {formatVnd(s.expected_cash)}
                        </td>
                        <td className="px-4 py-3 text-right font-bold tabular-nums">
                          {s.actual_cash !== null ? formatVnd(s.actual_cash) : '—'}
                        </td>
                        <td className="px-4 py-3 text-right font-bold tabular-nums">
                          {s.cash_variance !== null ? (
                            <span
                              className={
                                s.cash_variance === 0
                                  ? 'text-emerald-700'
                                  : 'text-rose-700'
                              }
                            >
                              {s.cash_variance > 0 ? '+' : ''}
                              {formatVnd(s.cash_variance)}
                            </span>
                          ) : (
                            '—'
                          )}
                        </td>
                        <td className="px-4 py-3">
                          {s.handover_to_user_name ? (
                            <span className="inline-flex items-center gap-1 text-emerald-700 font-semibold">
                              <ShieldCheck className="h-3.5 w-3.5" />
                              {s.handover_to_user_name}
                            </span>
                          ) : (
                            <span className="text-espresso-400">—</span>
                          )}
                        </td>
                        <td className="px-5 py-3 text-right">
                          <button
                            type="button"
                            onClick={() => void handleOpenHistoryDetail(s.id)}
                            className="inline-flex items-center gap-1 rounded-lg bg-cream-100 px-2.5 py-1.5 font-bold text-espresso-800 hover:bg-cream-200"
                          >
                            <Printer className="h-3.5 w-3.5" />
                            Z-Report
                          </button>
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            )}

            {historyData && historyData.total_pages > 1 && (
              <div className="flex items-center justify-between border-t border-cream-200 px-5 py-3 text-xs">
                <span className="text-espresso-500">
                  Trang {historyData.page} / {historyData.total_pages} ({historyData.total} ca)
                </span>
                <div className="flex gap-2">
                  <button
                    type="button"
                    disabled={historyPage <= 1}
                    onClick={() => setHistoryPage((p) => p - 1)}
                    className="rounded-lg border border-cream-300 px-3 py-1.5 font-semibold disabled:opacity-40"
                  >
                    Trước
                  </button>
                  <button
                    type="button"
                    disabled={historyPage >= historyData.total_pages}
                    onClick={() => setHistoryPage((p) => p + 1)}
                    className="rounded-lg border border-cream-300 px-3 py-1.5 font-semibold disabled:opacity-40"
                  >
                    Sau
                  </button>
                </div>
              </div>
            )}
          </div>
        </div>
      )}

      {/* Cash Movement Modal */}
      {movementModalOpen && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/55 p-4 backdrop-blur-xs">
          <div className="w-full max-w-md rounded-3xl bg-white shadow-2xl overflow-hidden">
            <div className="flex items-center justify-between border-b border-cream-200 bg-espresso-900 px-5 py-4 text-cream-50">
              <h3 className="text-sm font-bold">Lập phiếu Thu / Chi lẻ &amp; Nộp giữa ca</h3>
              <button type="button" onClick={() => setMovementModalOpen(false)}>
                <X className="h-5 w-5" />
              </button>
            </div>
            <div className="space-y-4 p-5">
              <div className="grid grid-cols-3 gap-2">
                {(['cash_in', 'cash_out', 'cash_drop'] as CashMovementType[]).map((t) => (
                  <button
                    key={t}
                    type="button"
                    onClick={() => setMovementType(t)}
                    className={`flex flex-col items-center gap-1 rounded-xl border p-2.5 text-xs font-bold transition ${
                      movementType === t
                        ? 'border-roast-500 bg-roast-50 text-roast-900'
                        : 'border-cream-200 text-espresso-600 hover:bg-cream-50'
                    }`}
                  >
                    {t === 'cash_in' ? (
                      <ArrowDownCircle className="h-4 w-4 text-emerald-600" />
                    ) : t === 'cash_out' ? (
                      <ArrowUpCircle className="h-4 w-4 text-rose-600" />
                    ) : (
                      <Lock className="h-4 w-4 text-indigo-600" />
                    )}
                    {MOVEMENT_TYPE_META[t].shortLabel}
                  </button>
                ))}
              </div>
              <div>
                <label className="mb-1 block text-xs font-bold text-espresso-800">
                  Số tiền (VNĐ) *
                </label>
                <input
                  type="number"
                  min={1000}
                  step={1000}
                  value={movementAmount}
                  onChange={(e) => setMovementAmount(e.target.value)}
                  placeholder="VD: 50000"
                  className="w-full rounded-xl border border-cream-300 bg-cream-50 px-3.5 py-2.5 text-base font-bold tabular-nums outline-none focus:border-roast-500 focus:bg-white"
                />
              </div>
              <div>
                <label className="mb-1 block text-xs font-bold text-espresso-800">
                  Lý do bắt buộc *
                </label>
                <input
                  type="text"
                  value={movementReason}
                  onChange={(e) => setMovementReason(e.target.value)}
                  placeholder="VD: Mua đá viên gấp, rút tiền nộp két tổng…"
                  className="w-full rounded-xl border border-cream-300 bg-cream-50 px-3.5 py-2.5 text-sm outline-none focus:border-roast-500 focus:bg-white"
                />
              </div>
              <div>
                <label className="mb-1 block text-xs font-bold text-espresso-800">
                  PIN Quản lý / Chủ quán duyệt (tùy chọn)
                </label>
                <input
                  type="password"
                  inputMode="numeric"
                  maxLength={6}
                  value={movementPin}
                  onChange={(e) => setMovementPin(e.target.value.replace(/\D/g, ''))}
                  placeholder="4–6 chữ số"
                  className="w-full rounded-xl border border-cream-300 bg-cream-50 px-3.5 py-2 text-sm tracking-widest outline-none focus:border-roast-500 focus:bg-white"
                />
              </div>
              <div className="flex gap-2 pt-1">
                <button
                  type="button"
                  onClick={() => setMovementModalOpen(false)}
                  className="flex-1 rounded-xl border border-cream-300 py-2.5 text-xs font-bold text-espresso-700 hover:bg-cream-100"
                >
                  Hủy
                </button>
                <button
                  type="button"
                  disabled={
                    movementMutation.isPending ||
                    !movementReason.trim() ||
                    (Number(movementAmount) || 0) <= 0
                  }
                  onClick={() => movementMutation.mutate()}
                  className="inline-flex flex-1 items-center justify-center gap-1.5 rounded-xl bg-roast-600 py-2.5 text-xs font-bold text-white hover:bg-roast-700 disabled:opacity-50"
                >
                  {movementMutation.isPending && <Loader2 className="h-3.5 w-3.5 animate-spin" />}
                  Lưu phiếu
                </button>
              </div>
            </div>
          </div>
        </div>
      )}

      {/* Close Shift & Denomination Modal */}
      {closeModalOpen && activeShift && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-4 backdrop-blur-xs">
          <div className="flex max-h-[92vh] w-full max-w-3xl flex-col overflow-hidden rounded-3xl bg-white shadow-2xl">
            <div className="flex items-center justify-between border-b border-cream-200 bg-espresso-900 px-6 py-4 text-cream-50">
              <div className="flex items-center gap-2.5">
                <Calculator className="h-5 w-5 text-roast-400" />
                <div>
                  <h3 className="text-sm font-bold">
                    Đóng ca &amp; Kiểm đếm mệnh giá VNĐ — {activeShift.shift_code}
                  </h3>
                  <p className="text-[11px] text-espresso-300">
                    Nhập số tờ từng mệnh giá từ 500.000₫ → 1.000₫, phân bổ tiền bàn giao &amp; xác nhận PIN
                  </p>
                </div>
              </div>
              <button type="button" onClick={() => setCloseModalOpen(false)}>
                <X className="h-5 w-5" />
              </button>
            </div>

            <div className="flex-1 space-y-5 overflow-y-auto p-6">
              {/* Denomination Table */}
              <div>
                <p className="mb-2 text-xs font-bold tracking-wider text-espresso-700 uppercase">
                  1. Kiểm đếm số tờ tiền mặt thực tế trong két
                </p>
                <div className="grid grid-cols-1 gap-2 sm:grid-cols-3">
                  {VND_DENOMINATIONS.map((denom) => {
                    const key = String(denom);
                    const count = denoms[key] ?? 0;
                    return (
                      <div
                        key={denom}
                        className={`rounded-2xl border p-3 transition ${
                          count > 0
                            ? 'border-roast-400 bg-roast-50/70'
                            : 'border-cream-200 bg-cream-50/40'
                        }`}
                      >
                        <div className="flex items-center justify-between">
                          <span className="text-xs font-extrabold text-espresso-950 tabular-nums">
                            {formatVnd(denom)}
                          </span>
                          <span className="text-[11px] font-semibold text-roast-700 tabular-nums">
                            {formatVnd(denom * count)}
                          </span>
                        </div>
                        <div className="mt-2 flex items-center gap-1.5">
                          <button
                            type="button"
                            onClick={() =>
                              setDenoms((prev) => ({
                                ...prev,
                                [key]: Math.max(0, (prev[key] ?? 0) - 1),
                              }))
                            }
                            className="h-8 w-8 rounded-lg border border-cream-300 bg-white font-bold text-espresso-800 hover:bg-cream-100"
                          >
                            −
                          </button>
                          <input
                            type="number"
                            min={0}
                            value={count === 0 ? '' : count}
                            placeholder="0"
                            onChange={(e) =>
                              setDenoms((prev) => ({
                                ...prev,
                                [key]: Math.max(0, Math.floor(Number(e.target.value) || 0)),
                              }))
                            }
                            className="w-full rounded-lg border border-cream-300 bg-white px-2 py-1.5 text-center text-sm font-bold tabular-nums outline-none focus:border-roast-500"
                          />
                          <button
                            type="button"
                            onClick={() =>
                              setDenoms((prev) => ({
                                ...prev,
                                [key]: (prev[key] ?? 0) + 1,
                              }))
                            }
                            className="h-8 w-8 rounded-lg border border-cream-300 bg-white font-bold text-espresso-800 hover:bg-cream-100"
                          >
                            +
                          </button>
                        </div>
                      </div>
                    );
                  })}
                </div>
              </div>

              {/* Comparison */}
              <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
                <div className="rounded-2xl border border-cream-200 bg-cream-50 p-3.5">
                  <p className="text-[11px] font-semibold text-espresso-500">Lý thuyết hệ thống</p>
                  <p className="mt-1 text-lg font-extrabold text-espresso-950 tabular-nums">
                    {formatVnd(expectedCash)}
                  </p>
                </div>
                <div className="rounded-2xl border border-roast-300 bg-roast-50 p-3.5">
                  <p className="text-[11px] font-semibold text-roast-700">Thực đếm (Mệnh giá)</p>
                  <p className="mt-1 text-lg font-extrabold text-roast-900 tabular-nums">
                    {formatVnd(actualCashTotal)}
                  </p>
                </div>
                <div
                  className={`rounded-2xl border p-3.5 ${
                    cashVariance === 0
                      ? 'border-emerald-300 bg-emerald-50'
                      : 'border-rose-300 bg-rose-50'
                  }`}
                >
                  <p
                    className={`text-[11px] font-semibold ${
                      cashVariance === 0 ? 'text-emerald-700' : 'text-rose-700'
                    }`}
                  >
                    Chênh lệch (Thực − Lý thuyết)
                  </p>
                  <p
                    className={`mt-1 text-lg font-extrabold tabular-nums ${
                      cashVariance === 0 ? 'text-emerald-800' : 'text-rose-800'
                    }`}
                  >
                    {cashVariance > 0 ? '+' : ''}
                    {formatVnd(cashVariance)}
                  </p>
                </div>
              </div>

              {cashVariance !== 0 && (
                <div>
                  <label className="mb-1 block text-xs font-bold text-rose-700">
                    Lý do giải trình chênh lệch két * (bắt buộc khi lệch ≠ 0)
                  </label>
                  <input
                    type="text"
                    value={varianceReason}
                    onChange={(e) => setVarianceReason(e.target.value)}
                    placeholder="VD: Thối nhầm cho khách, thiếu hóa đơn mua thêm chanh…"
                    className="w-full rounded-xl border border-rose-300 bg-rose-50/40 px-3.5 py-2.5 text-sm outline-none focus:border-rose-500 focus:bg-white"
                  />
                </div>
              )}

              {/* Split Allocation */}
              <div className="space-y-3 rounded-2xl border border-cream-200 bg-cream-50/50 p-4">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <p className="text-xs font-bold tracking-wider text-espresso-700 uppercase">
                    2. Phân bổ tiền bàn giao (Tổng phải khớp Thực đếm)
                  </p>
                  <div className="flex flex-wrap gap-1.5">
                    <button
                      type="button"
                      onClick={() => handleAutoSplitKeepFloat(activeShift.opening_float)}
                      className="rounded-lg bg-white px-2.5 py-1 text-[11px] font-bold text-espresso-700 ring-1 ring-cream-300 hover:bg-cream-100"
                    >
                      Giữ lại bằng đầu ca
                    </button>
                    <button
                      type="button"
                      onClick={() => handleAutoSplitKeepFloat(1_000_000)}
                      className="rounded-lg bg-white px-2.5 py-1 text-[11px] font-bold text-espresso-700 ring-1 ring-cream-300 hover:bg-cream-100"
                    >
                      Giữ 1tr
                    </button>
                    <button
                      type="button"
                      onClick={() => handleAutoSplitKeepFloat(0)}
                      className="rounded-lg bg-white px-2.5 py-1 text-[11px] font-bold text-espresso-700 ring-1 ring-cream-300 hover:bg-cream-100"
                    >
                      Nộp toàn bộ
                    </button>
                  </div>
                </div>
                <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                  <div>
                    <label className="mb-1 block text-xs font-bold text-espresso-800">
                      Tiền rút nộp chủ (cash_dropped_to_safe)
                    </label>
                    <input
                      type="number"
                      min={0}
                      step={1000}
                      value={cashDroppedInput}
                      onChange={(e) => setCashDroppedInput(e.target.value)}
                      className="w-full rounded-xl border border-cream-300 bg-white px-3.5 py-2.5 text-sm font-bold tabular-nums outline-none focus:border-roast-500"
                    />
                  </div>
                  <div>
                    <label className="mb-1 block text-xs font-bold text-espresso-800">
                      Tiền giữ lại đầu két ca sau (next_shift_float)
                    </label>
                    <input
                      type="number"
                      min={0}
                      step={1000}
                      value={nextShiftFloatInput}
                      onChange={(e) => setNextShiftFloatInput(e.target.value)}
                      className="w-full rounded-xl border border-cream-300 bg-white px-3.5 py-2.5 text-sm font-bold tabular-nums outline-none focus:border-roast-500"
                    />
                  </div>
                </div>
                <p
                  className={`text-xs font-semibold tabular-nums ${
                    splitMatches ? 'text-emerald-700' : 'text-rose-700'
                  }`}
                >
                  {splitMatches
                    ? `✓ Đã phân bổ khớp 100%: ${formatVnd(cashDropped)} + ${formatVnd(nextShiftFloat)} = ${formatVnd(actualCashTotal)}`
                    : `⚠ Đang lệch ${formatVnd(cashDropped + nextShiftFloat - actualCashTotal)} (phải bằng Thực đếm ${formatVnd(actualCashTotal)})`}
                </p>
              </div>

              {/* Handover 2-party PIN */}
              <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                <div>
                  <label className="mb-1 flex items-center gap-1.5 text-xs font-bold text-espresso-800">
                    <KeyRound className="h-3.5 w-3.5 text-roast-600" />
                    Mã PIN người nhận ca / Quản lý (bàn giao 2 bên)
                  </label>
                  <input
                    type="password"
                    inputMode="numeric"
                    maxLength={6}
                    value={handoverPin}
                    onChange={(e) => setHandoverPin(e.target.value.replace(/\D/g, ''))}
                    placeholder="Nhập PIN 4–6 số (tùy chọn)"
                    className="w-full rounded-xl border border-cream-300 bg-cream-50 px-3.5 py-2.5 text-sm tracking-widest outline-none focus:border-roast-500 focus:bg-white"
                  />
                  <p className="mt-1 text-[11px] text-espresso-500">
                    Xác thực bằng Argon2 cho vai trò Admin / Quản lý / Thu ngân.
                  </p>
                </div>
                <div>
                  <label className="mb-1 block text-xs font-bold text-espresso-800">
                    Ghi chú chốt ca
                  </label>
                  <input
                    type="text"
                    value={closingNote}
                    onChange={(e) => setClosingNote(e.target.value)}
                    placeholder="VD: Đã dọn quầy, giao két đủ cho ca chiều…"
                    className="w-full rounded-xl border border-cream-300 bg-cream-50 px-3.5 py-2.5 text-sm outline-none focus:border-roast-500 focus:bg-white"
                  />
                </div>
              </div>
            </div>

            <div className="flex items-center justify-end gap-2.5 border-t border-cream-200 bg-cream-50 px-6 py-4">
              <button
                type="button"
                onClick={() => setCloseModalOpen(false)}
                className="rounded-xl border border-cream-300 bg-white px-4 py-2.5 text-xs font-bold text-espresso-700 hover:bg-cream-100"
              >
                Quay lại
              </button>
              <button
                type="button"
                disabled={
                  closeShiftMutation.isPending ||
                  !splitMatches ||
                  (cashVariance !== 0 && !varianceReason.trim())
                }
                onClick={() => closeShiftMutation.mutate()}
                className="inline-flex items-center gap-2 rounded-xl bg-espresso-900 px-5 py-2.5 text-xs font-bold text-cream-50 shadow-sm hover:bg-espresso-800 disabled:opacity-50"
              >
                {closeShiftMutation.isPending ? (
                  <Loader2 className="h-4 w-4 animate-spin" />
                ) : (
                  <Lock className="h-4 w-4 text-roast-400" />
                )}
                Xác nhận chốt ca &amp; In Z-Report
              </button>
            </div>
          </div>
        </div>
      )}

      {/* Z-Report Receipt Modal */}
      {reportShift && store && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-4 backdrop-blur-xs">
          <div className="flex max-h-[92vh] w-full max-w-md flex-col overflow-hidden rounded-3xl bg-cream-50 shadow-2xl">
            <div className="flex items-center justify-between border-b border-cream-200 bg-espresso-900 px-5 py-3.5 text-cream-50">
              <div>
                <p className="text-sm font-bold">
                  Biên bản ca {reportShift.shift_code}
                </p>
                <p className="text-[11px] text-espresso-300">
                  {reportShift.status === 'closed' ? 'Đã chốt ca (Z-Report)' : 'Tạm tính trong ca (X-Report)'}
                </p>
              </div>
              <button
                type="button"
                onClick={() => setReportShift(null)}
                className="rounded-lg p-1.5 hover:bg-espresso-800"
              >
                <X className="h-5 w-5" />
              </button>
            </div>
            <div className="flex-1 overflow-y-auto p-5">
              <ShiftZReportReceipt
                shift={reportShift}
                store={store}
                paperWidth={paperWidth}
                onChangePaperWidth={setPaperWidth}
              />
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
