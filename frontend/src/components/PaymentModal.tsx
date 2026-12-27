import { useEffect, useState } from 'react';
import {
  Banknote,
  CheckCircle2,
  CreditCard,
  Loader2,
  Plus,
  QrCode,
  Smartphone,
  Trash2,
  X,
} from 'lucide-react';
import type { PaymentInput, PaymentMethod, StoreSettings } from '../types';
import {
  PAYMENT_METHOD_META,
  buildVietQrPreviewUrl,
  formatVnd,
  getSuggestedCashAmounts,
} from '../utils/format';

interface PaymentModalProps {
  open: boolean;
  totalAmount: number;
  invoiceLabel: string;
  store: StoreSettings;
  submitting: boolean;
  error: string | null;
  onClose: () => void;
  onSubmit: (payments: PaymentInput[]) => void;
}

interface SplitLeg {
  id: string;
  method: PaymentMethod;
  amount: number;
  cashReceived: number;
  referenceCode: string;
}

const METHODS: { id: PaymentMethod; label: string; icon: React.ReactNode }[] = [
  { id: 'cash', label: 'Tiền mặt', icon: <Banknote className="h-5 w-5" /> },
  { id: 'bank_transfer', label: 'VietQR', icon: <QrCode className="h-5 w-5" /> },
  { id: 'card', label: 'Thẻ', icon: <CreditCard className="h-5 w-5" /> },
  { id: 'ewallet', label: 'Ví điện tử', icon: <Smartphone className="h-5 w-5" /> },
];

export function PaymentModal({
  open,
  totalAmount,
  invoiceLabel,
  store,
  submitting,
  error,
  onClose,
  onSubmit,
}: PaymentModalProps) {
  const [splitMode, setSplitMode] = useState(false);
  const [method, setMethod] = useState<PaymentMethod>('cash');
  const [cashReceived, setCashReceived] = useState<number>(totalAmount);
  const [referenceCode, setReferenceCode] = useState('');
  const [legs, setLegs] = useState<SplitLeg[]>([]);
  const [qrFailed, setQrFailed] = useState(false);
  const [localError, setLocalError] = useState<string | null>(null);

  useEffect(() => {
    if (!open) return;
    setSplitMode(false);
    setMethod('cash');
    setCashReceived(totalAmount);
    setReferenceCode('');
    setLegs([
      {
        id: 'leg-1',
        method: 'cash',
        amount: totalAmount,
        cashReceived: totalAmount,
        referenceCode: '',
      },
    ]);
    setQrFailed(false);
    setLocalError(null);
  }, [open, totalAmount]);

  if (!open) return null;

  const suggestedCash = getSuggestedCashAmounts(totalAmount);
  const singleChange = cashReceived - totalAmount;

  const splitSum = legs.reduce((s, l) => s + (Number.isFinite(l.amount) ? l.amount : 0), 0);
  const splitRemaining = totalAmount - splitSum;

  const transferAmountForQr = splitMode
    ? legs.filter((l) => l.method === 'bank_transfer').reduce((s, l) => s + l.amount, 0)
    : method === 'bank_transfer'
      ? totalAmount
      : 0;

  const qrUrl =
    transferAmountForQr > 0
      ? buildVietQrPreviewUrl({
          bankBin: store.bank_bin,
          accountNo: store.bank_account_no,
          accountName: store.bank_account_name,
          amount: transferAmountForQr,
          addInfo: invoiceLabel,
        })
      : null;

  const addLeg = () => {
    const used = new Set(legs.map((l) => l.method));
    const nextMethod: PaymentMethod = !used.has('bank_transfer')
      ? 'bank_transfer'
      : !used.has('card')
        ? 'card'
        : 'ewallet';
    const rem = Math.max(0, splitRemaining);
    setLegs((prev) => [
      ...prev,
      {
        id: `leg-${Date.now()}`,
        method: nextMethod,
        amount: rem,
        cashReceived: rem,
        referenceCode: '',
      },
    ]);
  };

  const updateLeg = (id: string, patch: Partial<SplitLeg>) => {
    setLegs((prev) => prev.map((l) => (l.id === id ? { ...l, ...patch } : l)));
    setLocalError(null);
  };

  const removeLeg = (id: string) => {
    if (legs.length <= 1) return;
    setLegs((prev) => prev.filter((l) => l.id !== id));
  };

  const handleConfirm = () => {
    setLocalError(null);
    if (totalAmount === 0) {
      onSubmit([]);
      return;
    }

    if (!splitMode) {
      if (method === 'cash' && cashReceived < totalAmount) {
        setLocalError('Tiền mặt khách đưa phải lớn hơn hoặc bằng tổng tiền cần thu.');
        return;
      }
      onSubmit([
        {
          method,
          amount: totalAmount,
          cash_received: method === 'cash' ? cashReceived : undefined,
          reference_code:
            method !== 'cash' && referenceCode.trim() ? referenceCode.trim() : undefined,
        },
      ]);
      return;
    }

    if (splitRemaining !== 0) {
      setLocalError(
        `Tổng các khoản thanh toán kết hợp đang lệch ${formatVnd(Math.abs(splitRemaining))}.`,
      );
      return;
    }
    for (const l of legs) {
      if (l.amount <= 0) {
        setLocalError('Mỗi phương thức thanh toán kết hợp phải có số tiền lớn hơn 0.');
        return;
      }
      if (l.method === 'cash' && l.cashReceived < l.amount) {
        setLocalError('Tiền mặt khách đưa trong phần tiền mặt nhỏ hơn số tiền cần thu.');
        return;
      }
    }
    onSubmit(
      legs.map((l) => ({
        method: l.method,
        amount: l.amount,
        cash_received: l.method === 'cash' ? l.cashReceived : undefined,
        reference_code:
          l.method !== 'cash' && l.referenceCode.trim()
            ? l.referenceCode.trim()
            : undefined,
      })),
    );
  };

  const displayError = localError || error;

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-4 backdrop-blur-xs">
      <div className="flex max-h-[92vh] w-full max-w-2xl flex-col overflow-hidden rounded-3xl bg-white shadow-2xl">
        {/* Header */}
        <div className="flex items-center justify-between border-b border-cream-200 bg-espresso-900 px-6 py-4 text-cream-50">
          <div>
            <p className="text-xs font-medium text-roast-300">
              Thanh toán · {invoiceLabel}
            </p>
            <p className="mt-0.5 text-2xl font-bold tabular-nums">
              {formatVnd(totalAmount)}
            </p>
          </div>
          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={() => setSplitMode((v) => !v)}
              className={`rounded-xl px-3.5 py-2 text-xs font-bold transition ${
                splitMode
                  ? 'bg-roast-500 text-espresso-950'
                  : 'bg-espresso-800 text-cream-100 ring-1 ring-espresso-700 hover:bg-espresso-700'
              }`}
            >
              {splitMode ? 'Đang bật Split Payment' : 'Thanh toán kết hợp'}
            </button>
            <button
              type="button"
              onClick={onClose}
              className="rounded-xl p-2 text-espresso-300 hover:bg-espresso-800 hover:text-white"
            >
              <X className="h-5 w-5" />
            </button>
          </div>
        </div>

        {/* Body */}
        <div className="flex-1 space-y-5 overflow-y-auto px-6 py-5">
          {!splitMode ? (
            <>
              <div className="grid grid-cols-2 gap-2.5 sm:grid-cols-4">
                {METHODS.map((m) => (
                  <button
                    key={m.id}
                    type="button"
                    onClick={() => {
                      setMethod(m.id);
                      setLocalError(null);
                      setQrFailed(false);
                    }}
                    className={`flex flex-col items-center gap-1.5 rounded-2xl border px-3 py-3.5 text-xs font-bold transition ${
                      method === m.id
                        ? 'border-roast-500 bg-roast-50 text-roast-900 ring-2 ring-roast-500/30'
                        : 'border-cream-200 bg-cream-50/50 text-espresso-700 hover:border-roast-300'
                    }`}
                  >
                    {m.icon}
                    <span>{m.label}</span>
                  </button>
                ))}
              </div>

              {method === 'cash' && (
                <div className="space-y-4 rounded-2xl bg-cream-50 p-4 ring-1 ring-cream-200">
                  <div>
                    <label className="mb-1.5 block text-xs font-bold text-espresso-700 uppercase">
                      Tiền khách đưa (VNĐ)
                    </label>
                    <input
                      type="number"
                      min={0}
                      step={1000}
                      value={cashReceived}
                      onChange={(e) => {
                        setCashReceived(Math.max(0, Number(e.target.value) || 0));
                        setLocalError(null);
                      }}
                      className="w-full rounded-xl border border-cream-300 bg-white px-4 py-3 text-xl font-bold text-espresso-950 tabular-nums outline-none focus:border-roast-500"
                    />
                  </div>
                  <div className="flex flex-wrap gap-2">
                    {suggestedCash.map((amt) => (
                      <button
                        key={amt}
                        type="button"
                        onClick={() => {
                          setCashReceived(amt);
                          setLocalError(null);
                        }}
                        className={`rounded-xl border px-3.5 py-2 text-xs font-bold tabular-nums transition ${
                          cashReceived === amt
                            ? 'border-espresso-900 bg-espresso-900 text-cream-50'
                            : 'border-cream-300 bg-white text-espresso-800 hover:border-roast-400'
                        }`}
                      >
                        {formatVnd(amt)}
                      </button>
                    ))}
                  </div>
                  <div
                    className={`flex items-center justify-between rounded-xl px-4 py-3 ${
                      singleChange >= 0
                        ? 'bg-emerald-50 text-emerald-900 ring-1 ring-emerald-200'
                        : 'bg-rose-50 text-rose-800 ring-1 ring-rose-200'
                    }`}
                  >
                    <span className="text-sm font-semibold">
                      {singleChange >= 0 ? 'Tiền thối lại khách' : 'Còn thiếu'}
                    </span>
                    <span className="text-xl font-bold tabular-nums">
                      {formatVnd(Math.abs(singleChange))}
                    </span>
                  </div>
                </div>
              )}

              {method === 'bank_transfer' && (
                <div className="flex flex-col items-center gap-3 rounded-2xl bg-sky-50/60 p-5 text-center ring-1 ring-sky-200">
                  {qrUrl && !qrFailed ? (
                    <>
                      <p className="text-sm font-bold text-espresso-900">
                        Quét mã VietQR động — Tự điền số tiền &amp; nội dung
                      </p>
                      <img
                        src={qrUrl}
                        alt="VietQR động"
                        onError={() => setQrFailed(true)}
                        className="h-56 w-56 rounded-2xl bg-white object-contain p-2 shadow-sm ring-1 ring-sky-200"
                      />
                      <p className="text-xs text-espresso-600 tabular-nums">
                        Số tiền: <strong>{formatVnd(totalAmount)}</strong> · Nội dung:{' '}
                        <strong>{invoiceLabel}</strong>
                      </p>
                    </>
                  ) : (
                    <div className="py-4 text-sm text-espresso-700">
                      <QrCode className="mx-auto mb-2 h-10 w-10 text-sky-600" />
                      <p className="font-semibold">
                        {qrFailed
                          ? 'Không tải được ảnh VietQR (kiểm tra kết nối internet).'
                          : 'Chưa cấu hình tài khoản ngân hàng VietQR trong Cài đặt quán.'}
                      </p>
                      <p className="mt-1 text-xs text-espresso-500">
                        Bạn vẫn có thể xác nhận chuyển khoản thủ công và ghi mã tham chiếu bên dưới.
                      </p>
                    </div>
                  )}
                  <input
                    type="text"
                    value={referenceCode}
                    onChange={(e) => setReferenceCode(e.target.value)}
                    placeholder="Mã giao dịch ngân hàng (tùy chọn)…"
                    className="w-full max-w-sm rounded-xl border border-sky-200 bg-white px-3.5 py-2 text-sm text-espresso-900 outline-none focus:border-sky-500"
                  />
                </div>
              )}

              {(method === 'card' || method === 'ewallet') && (
                <div className="space-y-3 rounded-2xl bg-cream-50 p-4 ring-1 ring-cream-200">
                  <p className="text-sm font-semibold text-espresso-800">
                    Xác nhận thanh toán qua {PAYMENT_METHOD_META[method].label}
                  </p>
                  <input
                    type="text"
                    value={referenceCode}
                    onChange={(e) => setReferenceCode(e.target.value)}
                    placeholder="Mã chuẩn chi / Mã giao dịch (tùy chọn)…"
                    className="w-full rounded-xl border border-cream-300 bg-white px-3.5 py-2.5 text-sm text-espresso-900 outline-none focus:border-roast-500"
                  />
                </div>
              )}
            </>
          ) : (
            <div className="space-y-4">
              <div className="flex items-center justify-between">
                <p className="text-xs font-bold tracking-wider text-espresso-700 uppercase">
                  Các khoản thanh toán kết hợp
                </p>
                <button
                  type="button"
                  onClick={addLeg}
                  className="inline-flex items-center gap-1 rounded-xl bg-espresso-900 px-3 py-1.5 text-xs font-semibold text-cream-50 hover:bg-espresso-800"
                >
                  <Plus className="h-3.5 w-3.5" />
                  Thêm phương thức
                </button>
              </div>

              <div className="space-y-3">
                {legs.map((leg, idx) => (
                  <div
                    key={leg.id}
                    className="rounded-2xl border border-cream-200 bg-cream-50/60 p-3.5"
                  >
                    <div className="flex flex-wrap items-center gap-2">
                      <span className="text-xs font-bold text-espresso-500">#{idx + 1}</span>
                      <select
                        value={leg.method}
                        onChange={(e) =>
                          updateLeg(leg.id, { method: e.target.value as PaymentMethod })
                        }
                        className="rounded-xl border border-cream-300 bg-white px-3 py-2 text-xs font-semibold text-espresso-900 outline-none"
                      >
                        {METHODS.map((m) => (
                          <option key={m.id} value={m.id}>
                            {PAYMENT_METHOD_META[m.id].label}
                          </option>
                        ))}
                      </select>
                      <input
                        type="number"
                        min={0}
                        step={1000}
                        value={leg.amount}
                        onChange={(e) => {
                          const val = Math.max(0, Number(e.target.value) || 0);
                          updateLeg(leg.id, {
                            amount: val,
                            cashReceived: leg.method === 'cash' ? Math.max(leg.cashReceived, val) : val,
                          });
                        }}
                        className="w-36 rounded-xl border border-cream-300 bg-white px-3 py-2 text-sm font-bold text-espresso-950 tabular-nums outline-none focus:border-roast-500"
                      />
                      {legs.length > 1 && (
                        <button
                          type="button"
                          onClick={() => removeLeg(leg.id)}
                          className="ml-auto rounded-lg p-1.5 text-rose-500 hover:bg-rose-50"
                        >
                          <Trash2 className="h-4 w-4" />
                        </button>
                      )}
                    </div>

                    {leg.method === 'cash' && (
                      <div className="mt-2.5 flex flex-wrap items-center gap-3 text-xs">
                        <label className="text-espresso-600">Khách đưa:</label>
                        <input
                          type="number"
                          min={0}
                          step={1000}
                          value={leg.cashReceived}
                          onChange={(e) =>
                            updateLeg(leg.id, {
                              cashReceived: Math.max(0, Number(e.target.value) || 0),
                            })
                          }
                          className="w-36 rounded-lg border border-cream-300 bg-white px-2.5 py-1.5 font-bold tabular-nums outline-none focus:border-roast-500"
                        />
                        <span className="font-semibold text-emerald-700 tabular-nums">
                          Thối: {formatVnd(Math.max(0, leg.cashReceived - leg.amount))}
                        </span>
                      </div>
                    )}
                    {leg.method !== 'cash' && (
                      <input
                        type="text"
                        value={leg.referenceCode}
                        onChange={(e) => updateLeg(leg.id, { referenceCode: e.target.value })}
                        placeholder="Mã giao dịch / tham chiếu (tùy chọn)"
                        className="mt-2.5 w-full rounded-lg border border-cream-300 bg-white px-2.5 py-1.5 text-xs outline-none focus:border-roast-500"
                      />
                    )}
                  </div>
                ))}
              </div>

              {transferAmountForQr > 0 && qrUrl && !qrFailed && (
                <div className="flex flex-col items-center gap-2 rounded-2xl bg-sky-50/70 p-3 text-center ring-1 ring-sky-200">
                  <p className="text-xs font-bold text-sky-900">
                    VietQR cho phần chuyển khoản: {formatVnd(transferAmountForQr)}
                  </p>
                  <img
                    src={qrUrl}
                    alt="VietQR split"
                    onError={() => setQrFailed(true)}
                    className="h-40 w-40 rounded-xl bg-white object-contain p-1 ring-1 ring-sky-200"
                  />
                </div>
              )}

              <div
                className={`flex items-center justify-between rounded-xl px-4 py-3 text-sm font-bold tabular-nums ${
                  splitRemaining === 0
                    ? 'bg-emerald-50 text-emerald-800 ring-1 ring-emerald-200'
                    : 'bg-amber-50 text-amber-900 ring-1 ring-amber-200'
                }`}
              >
                <span>
                  {splitRemaining === 0
                    ? 'Tổng khớp hóa đơn'
                    : splitRemaining > 0
                      ? 'Còn thiếu'
                      : 'Đang dư'}
                </span>
                <span>
                  {splitRemaining === 0
                    ? formatVnd(totalAmount)
                    : formatVnd(Math.abs(splitRemaining))}
                </span>
              </div>
            </div>
          )}

          {displayError && (
            <div className="rounded-xl bg-rose-50 px-4 py-2.5 text-xs font-semibold text-rose-700 ring-1 ring-rose-200">
              {displayError}
            </div>
          )}
        </div>

        {/* Footer */}
        <div className="flex items-center justify-end gap-3 border-t border-cream-200 bg-cream-50 px-6 py-4">
          <button
            type="button"
            onClick={onClose}
            disabled={submitting}
            className="rounded-2xl border border-cream-300 bg-white px-5 py-3 text-sm font-semibold text-espresso-700 hover:bg-cream-100"
          >
            Hủy
          </button>
          <button
            type="button"
            disabled={submitting}
            onClick={handleConfirm}
            className="inline-flex items-center gap-2 rounded-2xl bg-roast-600 px-6 py-3 text-sm font-bold text-white shadow-md transition hover:bg-roast-700 disabled:opacity-60"
          >
            {submitting ? (
              <Loader2 className="h-4 w-4 animate-spin" />
            ) : (
              <CheckCircle2 className="h-4 w-4" />
            )}
            Xác nhận thu {formatVnd(totalAmount)}
          </button>
        </div>
      </div>
    </div>
  );
}
