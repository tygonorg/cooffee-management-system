import { useEffect, useState, type FormEvent } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import {
  Store,
  QrCode,
  Printer,
  Save,
  Loader2,
  CheckCircle2,
  AlertCircle,
  Award,
} from 'lucide-react';
import { api } from '../api/client';
import type { UpdateStoreSettingsPayload } from '../types';
import {
  VIETQR_BANKS,
  buildVietQrPreviewUrl,
  formatDateTimeVN,
  formatVnd,
} from '../utils/format';

export function SettingsPage() {
  const queryClient = useQueryClient();
  const { data: settings, isLoading, isError, error } = useQuery({
    queryKey: ['settings'],
    queryFn: api.getSettings,
  });

  const [form, setForm] = useState<UpdateStoreSettingsPayload>({
    store_name: '',
    address: '',
    phone: '',
    bank_bin: '970422',
    bank_account_no: '',
    bank_account_name: '',
    vat_percent: 0,
    receipt_paper_width: '80mm',
    receipt_footer: '',
    timezone: 'Asia/Ho_Chi_Minh',
    loyalty_earn_vnd_per_point: 10000,
    loyalty_redeem_vnd_per_point: 1000,
    loyalty_silver_threshold: 2000000,
    loyalty_gold_threshold: 5000000,
  });
  const [qrFailed, setQrFailed] = useState(false);
  const [message, setMessage] = useState<{ kind: 'success' | 'error'; text: string } | null>(null);

  useEffect(() => {
    if (settings) {
      setForm({
        store_name: settings.store_name,
        address: settings.address,
        phone: settings.phone,
        bank_bin: settings.bank_bin,
        bank_account_no: settings.bank_account_no,
        bank_account_name: settings.bank_account_name,
        vat_percent: settings.vat_percent,
        receipt_paper_width: settings.receipt_paper_width,
        receipt_footer: settings.receipt_footer,
        timezone: settings.timezone,
        loyalty_earn_vnd_per_point: settings.loyalty_earn_vnd_per_point,
        loyalty_redeem_vnd_per_point: settings.loyalty_redeem_vnd_per_point,
        loyalty_silver_threshold: settings.loyalty_silver_threshold,
        loyalty_gold_threshold: settings.loyalty_gold_threshold,
      });
    }
  }, [settings]);

  useEffect(() => {
    setQrFailed(false);
  }, [form.bank_bin, form.bank_account_no, form.bank_account_name]);

  const mutation = useMutation({
    mutationFn: (payload: UpdateStoreSettingsPayload) => api.updateSettings(payload),
    onSuccess: (updated) => {
      queryClient.setQueryData(['settings'], updated);
      void queryClient.invalidateQueries({ queryKey: ['overview'] });
      void queryClient.invalidateQueries({ queryKey: ['audit-logs'] });
      setMessage({
        kind: 'success',
        text: 'Đã lưu cài đặt quán thành công. Nhật ký thao tác đã được ghi nhận.',
      });
    },
    onError: (err) => {
      setMessage({
        kind: 'error',
        text: err instanceof Error ? err.message : 'Lưu cài đặt thất bại.',
      });
    },
  });

  const handleSubmit = (e: FormEvent) => {
    e.preventDefault();
    setMessage(null);
    mutation.mutate({
      ...form,
      bank_account_name: form.bank_account_name.toUpperCase(),
    });
  };

  if (isLoading) {
    return (
      <div className="flex items-center justify-center py-20 text-sm text-espresso-500">
        <Loader2 className="mr-2 h-5 w-5 animate-spin text-roast-600" />
        Đang tải cài đặt quán…
      </div>
    );
  }

  if (isError) {
    return (
      <div className="flex items-center gap-2 rounded-2xl border border-rose-200 bg-rose-50 p-5 text-sm text-rose-700">
        <AlertCircle className="h-5 w-5 shrink-0" />
        {error instanceof Error ? error.message : 'Không thể tải cài đặt.'}
      </div>
    );
  }

  const qrUrl = buildVietQrPreviewUrl({
    bankBin: form.bank_bin,
    accountNo: form.bank_account_no,
    accountName: form.bank_account_name,
    amount: 45000,
    addInfo: 'HD-DEMO-0001',
  });

  const sampleSubtotal = 45000;
  const sampleVat = Math.round((sampleSubtotal * form.vat_percent) / 100);
  const sampleTotal = sampleSubtotal + sampleVat;

  return (
    <form onSubmit={handleSubmit} className="grid grid-cols-1 gap-6 xl:grid-cols-12">
      {/* Left Form */}
      <div className="space-y-6 xl:col-span-7">
        {message && (
          <div
            className={`flex items-center gap-2.5 rounded-2xl border px-4 py-3 text-sm font-medium ${
              message.kind === 'success'
                ? 'border-emerald-200 bg-emerald-50 text-emerald-800'
                : 'border-rose-200 bg-rose-50 text-rose-800'
            }`}
          >
            {message.kind === 'success' ? (
              <CheckCircle2 className="h-4 w-4 shrink-0 text-emerald-600" />
            ) : (
              <AlertCircle className="h-4 w-4 shrink-0 text-rose-600" />
            )}
            <span>{message.text}</span>
          </div>
        )}

        {/* Store Info */}
        <section className="rounded-2xl border border-cream-200 bg-white p-6 shadow-xs">
          <div className="mb-4 flex items-center gap-2.5">
            <div className="flex h-9 w-9 items-center justify-center rounded-xl bg-roast-50 text-roast-600">
              <Store className="h-5 w-5" />
            </div>
            <div>
              <h2 className="text-base font-bold text-espresso-950">Thông tin quán</h2>
              <p className="text-xs text-espresso-500">
                Hiển thị trên đầu hóa đơn thanh toán và báo cáo Z-Report.
              </p>
            </div>
          </div>

          <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
            <div className="sm:col-span-2">
              <label className="mb-1 block text-xs font-semibold text-espresso-700">
                Tên quán
              </label>
              <input
                type="text"
                required
                value={form.store_name}
                onChange={(e) => setForm({ ...form, store_name: e.target.value })}
                className="w-full rounded-xl border border-cream-300 px-3.5 py-2.5 text-sm outline-none focus:border-roast-500 focus:ring-2 focus:ring-roast-500/20"
              />
            </div>
            <div className="sm:col-span-2">
              <label className="mb-1 block text-xs font-semibold text-espresso-700">
                Địa chỉ
              </label>
              <input
                type="text"
                value={form.address}
                onChange={(e) => setForm({ ...form, address: e.target.value })}
                className="w-full rounded-xl border border-cream-300 px-3.5 py-2.5 text-sm outline-none focus:border-roast-500 focus:ring-2 focus:ring-roast-500/20"
              />
            </div>
            <div>
              <label className="mb-1 block text-xs font-semibold text-espresso-700">
                Số điện thoại
              </label>
              <input
                type="text"
                value={form.phone}
                onChange={(e) => setForm({ ...form, phone: e.target.value })}
                className="w-full rounded-xl border border-cream-300 px-3.5 py-2.5 text-sm tabular-nums outline-none focus:border-roast-500 focus:ring-2 focus:ring-roast-500/20"
              />
            </div>
            <div>
              <label className="mb-1 block text-xs font-semibold text-espresso-700">
                Múi giờ
              </label>
              <input
                type="text"
                required
                value={form.timezone}
                onChange={(e) => setForm({ ...form, timezone: e.target.value })}
                className="w-full rounded-xl border border-cream-300 px-3.5 py-2.5 text-sm outline-none focus:border-roast-500 focus:ring-2 focus:ring-roast-500/20"
              />
            </div>
          </div>
        </section>

        {/* VietQR Config */}
        <section className="rounded-2xl border border-cream-200 bg-white p-6 shadow-xs">
          <div className="mb-4 flex items-center gap-2.5">
            <div className="flex h-9 w-9 items-center justify-center rounded-xl bg-emerald-50 text-emerald-700">
              <QrCode className="h-5 w-5" />
            </div>
            <div>
              <h2 className="text-base font-bold text-espresso-950">
                Tài khoản ngân hàng VietQR
              </h2>
              <p className="text-xs text-espresso-500">
                Dùng để tự động sinh mã QR chuyển khoản kèm đúng số tiền &amp; mã hóa đơn ở Phase 1.
              </p>
            </div>
          </div>

          <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
            <div>
              <label className="mb-1 block text-xs font-semibold text-espresso-700">
                Chọn ngân hàng
              </label>
              <select
                value={
                  VIETQR_BANKS.some((b) => b.bin === form.bank_bin)
                    ? form.bank_bin
                    : 'custom'
                }
                onChange={(e) => {
                  if (e.target.value !== 'custom') {
                    setForm({ ...form, bank_bin: e.target.value });
                  }
                }}
                className="w-full rounded-xl border border-cream-300 bg-white px-3.5 py-2.5 text-sm outline-none focus:border-roast-500 focus:ring-2 focus:ring-roast-500/20"
              >
                {VIETQR_BANKS.map((bank) => (
                  <option key={bank.bin} value={bank.bin}>
                    {bank.shortName} ({bank.bin})
                  </option>
                ))}
                <option value="custom">Mã BIN khác…</option>
              </select>
            </div>
            <div>
              <label className="mb-1 block text-xs font-semibold text-espresso-700">
                Mã BIN ngân hàng
              </label>
              <input
                type="text"
                inputMode="numeric"
                value={form.bank_bin}
                onChange={(e) =>
                  setForm({ ...form, bank_bin: e.target.value.replace(/\D/g, '') })
                }
                placeholder="VD: 970422"
                className="w-full rounded-xl border border-cream-300 px-3.5 py-2.5 text-sm tabular-nums outline-none focus:border-roast-500 focus:ring-2 focus:ring-roast-500/20"
              />
            </div>
            <div>
              <label className="mb-1 block text-xs font-semibold text-espresso-700">
                Số tài khoản nhận tiền
              </label>
              <input
                type="text"
                value={form.bank_account_no}
                onChange={(e) => setForm({ ...form, bank_account_no: e.target.value })}
                placeholder="VD: 0901234567"
                className="w-full rounded-xl border border-cream-300 px-3.5 py-2.5 text-sm tabular-nums outline-none focus:border-roast-500 focus:ring-2 focus:ring-roast-500/20"
              />
            </div>
            <div>
              <label className="mb-1 block text-xs font-semibold text-espresso-700">
                Tên chủ tài khoản (IN HOA, không dấu)
              </label>
              <input
                type="text"
                value={form.bank_account_name}
                onChange={(e) =>
                  setForm({ ...form, bank_account_name: e.target.value.toUpperCase() })
                }
                placeholder="VD: NGUYEN MINH QUAN"
                className="w-full rounded-xl border border-cream-300 px-3.5 py-2.5 text-sm uppercase outline-none focus:border-roast-500 focus:ring-2 focus:ring-roast-500/20"
              />
            </div>
          </div>
        </section>

        {/* Tax & Receipt Config */}
        <section className="rounded-2xl border border-cream-200 bg-white p-6 shadow-xs">
          <div className="mb-4 flex items-center gap-2.5">
            <div className="flex h-9 w-9 items-center justify-center rounded-xl bg-sky-50 text-sky-700">
              <Printer className="h-5 w-5" />
            </div>
            <div>
              <h2 className="text-base font-bold text-espresso-950">
                Thuế VAT &amp; Hóa đơn nhiệt
              </h2>
              <p className="text-xs text-espresso-500">
                Hỗ trợ chuẩn máy in bill nhiệt khổ 80mm và 58mm.
              </p>
            </div>
          </div>

          <div className="space-y-4">
            <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
              <div>
                <label className="mb-1 block text-xs font-semibold text-espresso-700">
                  Thuế VAT mặc định (%)
                </label>
                <input
                  type="number"
                  min={0}
                  max={100}
                  value={form.vat_percent}
                  onChange={(e) =>
                    setForm({
                      ...form,
                      vat_percent: Math.max(
                        0,
                        Math.min(100, Number.parseInt(e.target.value || '0', 10)),
                      ),
                    })
                  }
                  className="w-full rounded-xl border border-cream-300 px-3.5 py-2.5 text-sm tabular-nums outline-none focus:border-roast-500 focus:ring-2 focus:ring-roast-500/20"
                />
                <p className="mt-1 text-[11px] text-espresso-500">
                  Thường dùng: 0% (không thu VAT), 8% hoặc 10%.
                </p>
              </div>

              <div>
                <label className="mb-1 block text-xs font-semibold text-espresso-700">
                  Khổ giấy in bill
                </label>
                <div className="grid grid-cols-2 gap-2">
                  {(['80mm', '58mm'] as const).map((width) => (
                    <button
                      key={width}
                      type="button"
                      onClick={() => setForm({ ...form, receipt_paper_width: width })}
                      className={`rounded-xl border px-3 py-2.5 text-sm font-semibold transition ${
                        form.receipt_paper_width === width
                          ? 'border-roast-500 bg-roast-50 text-roast-800 ring-1 ring-roast-400/50'
                          : 'border-cream-300 bg-white text-espresso-600 hover:bg-cream-50'
                      }`}
                    >
                      Khổ {width}
                    </button>
                  ))}
                </div>
              </div>
            </div>

            <div>
              <label className="mb-1 block text-xs font-semibold text-espresso-700">
                Lời cảm ơn chân hóa đơn
              </label>
              <textarea
                rows={2}
                value={form.receipt_footer}
                onChange={(e) => setForm({ ...form, receipt_footer: e.target.value })}
                placeholder="Cảm ơn quý khách đã ghé thăm!"
                className="w-full rounded-xl border border-cream-300 px-3.5 py-2.5 text-sm outline-none focus:border-roast-500 focus:ring-2 focus:ring-roast-500/20"
              />
            </div>
          </div>
        </section>

        {/* Loyalty & Membership Policy */}
        <section className="rounded-2xl border border-cream-200 bg-white p-6 shadow-xs">
          <div className="mb-4 flex items-center gap-2.5">
            <div className="flex h-9 w-9 items-center justify-center rounded-xl bg-amber-50 text-amber-700">
              <Award className="h-5 w-5" />
            </div>
            <div>
              <h2 className="text-base font-bold text-espresso-950">
                Chính sách Tích điểm &amp; Hạng thành viên
              </h2>
              <p className="text-xs text-espresso-500">
                Tự động tích điểm, quy đổi giảm giá và nâng hạng Thành viên / Bạc / Vàng ngay trên POS.
              </p>
            </div>
          </div>

          <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
            <div>
              <label className="mb-1 block text-xs font-semibold text-espresso-700">
                Chi tiêu để tích 1 điểm (VNĐ)
              </label>
              <input
                type="number"
                min={0}
                step={1000}
                value={form.loyalty_earn_vnd_per_point ?? 10000}
                onChange={(e) =>
                  setForm({
                    ...form,
                    loyalty_earn_vnd_per_point: Math.max(0, Number.parseInt(e.target.value || '0', 10)),
                  })
                }
                className="w-full rounded-xl border border-cream-300 px-3.5 py-2.5 text-sm tabular-nums outline-none focus:border-roast-500 focus:ring-2 focus:ring-roast-500/20"
              />
              <p className="mt-1 text-[11px] text-espresso-500">
                Mặc định: {formatVnd(form.loyalty_earn_vnd_per_point ?? 10000)} = 1 điểm (0 để tắt tích).
              </p>
            </div>
            <div>
              <label className="mb-1 block text-xs font-semibold text-espresso-700">
                Giá trị quy đổi 1 điểm (VNĐ)
              </label>
              <input
                type="number"
                min={0}
                step={500}
                value={form.loyalty_redeem_vnd_per_point ?? 1000}
                onChange={(e) =>
                  setForm({
                    ...form,
                    loyalty_redeem_vnd_per_point: Math.max(0, Number.parseInt(e.target.value || '0', 10)),
                  })
                }
                className="w-full rounded-xl border border-cream-300 px-3.5 py-2.5 text-sm tabular-nums outline-none focus:border-roast-500 focus:ring-2 focus:ring-roast-500/20"
              />
              <p className="mt-1 text-[11px] text-espresso-500">
                Mặc định: 1 điểm = {formatVnd(form.loyalty_redeem_vnd_per_point ?? 1000)}.
              </p>
            </div>
            <div>
              <label className="mb-1 block text-xs font-semibold text-espresso-700">
                Ngưỡng lên hạng Bạc (VNĐ)
              </label>
              <input
                type="number"
                min={0}
                step={100000}
                value={form.loyalty_silver_threshold ?? 2000000}
                onChange={(e) =>
                  setForm({
                    ...form,
                    loyalty_silver_threshold: Math.max(0, Number.parseInt(e.target.value || '0', 10)),
                  })
                }
                className="w-full rounded-xl border border-cream-300 px-3.5 py-2.5 text-sm tabular-nums outline-none focus:border-roast-500 focus:ring-2 focus:ring-roast-500/20"
              />
            </div>
            <div>
              <label className="mb-1 block text-xs font-semibold text-espresso-700">
                Ngưỡng lên hạng Vàng (VNĐ)
              </label>
              <input
                type="number"
                min={0}
                step={100000}
                value={form.loyalty_gold_threshold ?? 5000000}
                onChange={(e) =>
                  setForm({
                    ...form,
                    loyalty_gold_threshold: Math.max(0, Number.parseInt(e.target.value || '0', 10)),
                  })
                }
                className="w-full rounded-xl border border-cream-300 px-3.5 py-2.5 text-sm tabular-nums outline-none focus:border-roast-500 focus:ring-2 focus:ring-roast-500/20"
              />
            </div>
          </div>
        </section>

        <div className="flex flex-wrap items-center justify-between gap-3">
          <p className="text-xs text-espresso-500">
            {settings
              ? `Lần cập nhật gần nhất: ${formatDateTimeVN(settings.updated_at, settings.timezone)}`
              : ''}
          </p>
          <button
            type="submit"
            disabled={mutation.isPending}
            className="inline-flex items-center gap-2 rounded-xl bg-espresso-900 px-5 py-3 text-sm font-semibold text-cream-50 shadow-md transition hover:bg-espresso-800 disabled:opacity-60"
          >
            {mutation.isPending ? (
              <Loader2 className="h-4 w-4 animate-spin" />
            ) : (
              <Save className="h-4 w-4" />
            )}
            Lưu cài đặt quán
          </button>
        </div>
      </div>

      {/* Right Preview Panel */}
      <div className="space-y-6 xl:col-span-5">
        <div className="sticky top-24 space-y-5">
          {/* Receipt Preview */}
          <section className="rounded-2xl border border-cream-200 bg-cream-100/70 p-5">
            <div className="mb-3 flex items-center justify-between">
              <h3 className="text-sm font-bold text-espresso-900">
                Xem trước hóa đơn ({form.receipt_paper_width})
              </h3>
              <span className="rounded-md bg-white px-2 py-0.5 text-[10px] font-semibold text-espresso-600 ring-1 ring-cream-200">
                Mẫu minh họa
              </span>
            </div>

            <div
              className={`mx-auto rounded-lg border border-dashed border-espresso-300 bg-white p-4 font-mono text-[11px] leading-relaxed text-espresso-900 shadow-sm transition-all ${
                form.receipt_paper_width === '58mm' ? 'max-w-[230px]' : 'max-w-[300px]'
              }`}
            >
              <div className="border-b border-dashed border-espresso-300 pb-2 text-center">
                <p className="text-xs font-bold uppercase">
                  {form.store_name || 'TÊN QUÁN CÀ PHÊ'}
                </p>
                {form.address && <p className="mt-0.5 text-[10px]">{form.address}</p>}
                {form.phone && <p className="text-[10px]">SĐT: {form.phone}</p>}
              </div>

              <div className="space-y-1 border-b border-dashed border-espresso-300 py-2">
                <div className="flex justify-between">
                  <span>HĐ: HD-DEMO-0001</span>
                  <span>Tại quán</span>
                </div>
                <div className="flex justify-between">
                  <span>1x Cà phê sữa đá (L)</span>
                  <span className="tabular-nums">{formatVnd(sampleSubtotal)}</span>
                </div>
              </div>

              <div className="space-y-0.5 border-b border-dashed border-espresso-300 py-2">
                <div className="flex justify-between">
                  <span>Tạm tính:</span>
                  <span className="tabular-nums">{formatVnd(sampleSubtotal)}</span>
                </div>
                <div className="flex justify-between">
                  <span>VAT ({form.vat_percent}%):</span>
                  <span className="tabular-nums">{formatVnd(sampleVat)}</span>
                </div>
                <div className="flex justify-between pt-1 text-xs font-bold">
                  <span>TỔNG CỘNG:</span>
                  <span className="tabular-nums">{formatVnd(sampleTotal)}</span>
                </div>
              </div>

              {qrUrl && !qrFailed ? (
                <div className="flex flex-col items-center py-3">
                  <img
                    src={qrUrl}
                    alt="Xem trước mã VietQR"
                    onError={() => setQrFailed(true)}
                    className="h-32 w-32 rounded border border-cream-200 object-contain"
                  />
                  <span className="mt-1 text-[9px] text-espresso-500">
                    Quét VietQR · {form.bank_account_no}
                  </span>
                </div>
              ) : qrUrl && qrFailed ? (
                <div className="my-2 rounded bg-cream-50 p-2 text-center text-[10px] text-espresso-500">
                  Không tải được ảnh xem trước VietQR (ngoại tuyến hoặc mã BIN/STK chưa hợp lệ).
                </div>
              ) : (
                <div className="my-2 rounded bg-cream-50 p-2 text-center text-[10px] text-espresso-500">
                  Nhập mã BIN &amp; STK để xem trước VietQR.
                </div>
              )}

              <p className="border-t border-dashed border-espresso-300 pt-2 text-center text-[10px] italic">
                {form.receipt_footer || 'Cảm ơn quý khách!'}
              </p>
            </div>
          </section>
        </div>
      </div>
    </form>
  );
}
