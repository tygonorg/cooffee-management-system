import { Printer } from 'lucide-react';
import type { ShiftDetail, StoreSettings } from '../types';
import {
  MOVEMENT_TYPE_META,
  VND_DENOMINATIONS,
  formatDateTimeVN,
  formatVnd,
} from '../utils/format';

interface ShiftZReportReceiptProps {
  shift: ShiftDetail;
  store: StoreSettings;
  paperWidth?: '80mm' | '58mm';
  onChangePaperWidth?: (w: '80mm' | '58mm') => void;
  showPrintButton?: boolean;
  printable?: boolean;
}

export function ShiftZReportReceipt({
  shift,
  store,
  paperWidth,
  onChangePaperWidth,
  showPrintButton = true,
  printable = true,
}: ShiftZReportReceiptProps) {
  const width = paperWidth ?? store.receipt_paper_width;
  const variance =
    shift.cash_variance !== null
      ? shift.cash_variance
      : shift.actual_cash !== null
        ? shift.actual_cash - shift.expected_cash
        : null;

  const totalSalesAllChannels =
    shift.total_cash_sales +
    shift.total_bank_transfer +
    shift.total_card_sales +
    shift.total_ewallet_sales;

  const denomRows = VND_DENOMINATIONS.map((value) => ({
    value,
    count: shift.denominations[String(value)] ?? 0,
  })).filter((row) => row.count > 0);

  return (
    <div className="flex flex-col items-center gap-4">
      {(onChangePaperWidth || showPrintButton) && (
        <div className="flex flex-wrap items-center justify-center gap-2">
          {onChangePaperWidth && (
            <div className="inline-flex rounded-xl border border-cream-200 bg-cream-100 p-1">
              {(['80mm', '58mm'] as const).map((w) => (
                <button
                  key={w}
                  type="button"
                  onClick={() => onChangePaperWidth(w)}
                  className={`rounded-lg px-3 py-1.5 text-xs font-semibold transition ${
                    width === w
                      ? 'bg-espresso-900 text-cream-50 shadow-xs'
                      : 'text-espresso-700 hover:bg-white'
                  }`}
                >
                  Khổ {w}
                </button>
              ))}
            </div>
          )}
          {showPrintButton && (
            <button
              type="button"
              onClick={() => window.print()}
              className="inline-flex items-center gap-1.5 rounded-xl bg-roast-600 px-4 py-2 text-xs font-bold text-white shadow-xs transition hover:bg-roast-700"
            >
              <Printer className="h-4 w-4" />
              In Z-Report ({width})
            </button>
          )}
        </div>
      )}

      <div
        id={printable ? 'thermal-receipt-print' : undefined}
        data-paper={width}
        className={`rounded-xl border border-dashed border-espresso-300 bg-white p-4 font-mono text-black shadow-sm ${
          width === '80mm' ? 'w-[302px] text-[12px]' : 'w-[224px] text-[10.5px]'
        }`}
      >
        {/* Header */}
        <div className="text-center">
          <p className="text-sm font-bold tracking-tight uppercase">{store.store_name}</p>
          {store.address && <p className="mt-0.5 leading-snug">{store.address}</p>}
          {store.phone && <p className="mt-0.5">ĐT: {store.phone}</p>}
          <p className="mt-2 border-y border-dashed border-black/40 py-1 font-bold uppercase">
            {shift.status === 'closed'
              ? 'Biên bản bàn giao ca (Z-Report)'
              : 'Báo cáo tạm tính ca (X-Report)'}
          </p>
        </div>

        {/* Meta */}
        <div className="mt-2 space-y-0.5 leading-snug">
          <div className="flex justify-between gap-2">
            <span>Mã ca:</span>
            <span className="font-bold tabular-nums">{shift.shift_code}</span>
          </div>
          <div className="flex justify-between gap-2">
            <span>Mở ca:</span>
            <span className="tabular-nums">{formatDateTimeVN(shift.opened_at, store.timezone)}</span>
          </div>
          <div className="flex justify-between gap-2">
            <span>Người mở:</span>
            <span>{shift.opened_by_name ?? '—'}</span>
          </div>
          {shift.closed_at && (
            <div className="flex justify-between gap-2">
              <span>Đóng ca:</span>
              <span className="tabular-nums">{formatDateTimeVN(shift.closed_at, store.timezone)}</span>
            </div>
          )}
          {shift.closed_by_name && (
            <div className="flex justify-between gap-2">
              <span>Người chốt:</span>
              <span>{shift.closed_by_name}</span>
            </div>
          )}
          {shift.handover_to_user_name && (
            <div className="flex justify-between gap-2 font-bold">
              <span>Nhận ca (PIN):</span>
              <span>{shift.handover_to_user_name}</span>
            </div>
          )}
          {shift.handover_verified_at && (
            <div className="flex justify-between gap-2 text-[0.9em]">
              <span>Xác nhận PIN:</span>
              <span className="tabular-nums">
                {formatDateTimeVN(shift.handover_verified_at, store.timezone)}
              </span>
            </div>
          )}
        </div>

        {/* Sales by Channel */}
        <div className="mt-2 space-y-0.5 border-t border-dashed border-black/40 pt-2 tabular-nums">
          <p className="mb-1 font-bold uppercase">1. Doanh thu theo kênh</p>
          <div className="flex justify-between">
            <span>Số hóa đơn:</span>
            <span className="font-bold">{shift.total_orders_count}</span>
          </div>
          <div className="flex justify-between">
            <span>Tiền mặt (HĐ):</span>
            <span>{formatVnd(shift.total_cash_sales)}</span>
          </div>
          <div className="flex justify-between">
            <span>Chuyển khoản:</span>
            <span>{formatVnd(shift.total_bank_transfer)}</span>
          </div>
          <div className="flex justify-between">
            <span>Thẻ ngân hàng:</span>
            <span>{formatVnd(shift.total_card_sales)}</span>
          </div>
          <div className="flex justify-between">
            <span>Ví điện tử:</span>
            <span>{formatVnd(shift.total_ewallet_sales)}</span>
          </div>
          <div className="flex justify-between border-t border-dotted border-black/30 pt-1 font-bold">
            <span>Tổng thu bán:</span>
            <span>{formatVnd(totalSalesAllChannels)}</span>
          </div>
        </div>

        {/* Cash Drawer Reconciliation */}
        <div className="mt-2 space-y-0.5 border-t border-dashed border-black/40 pt-2 tabular-nums">
          <p className="mb-1 font-bold uppercase">2. Đối soát két tiền mặt</p>
          <div className="flex justify-between">
            <span>Tiền lẻ đầu ca:</span>
            <span>{formatVnd(shift.opening_float)}</span>
          </div>
          <div className="flex justify-between">
            <span>(+) Thu TM theo HĐ:</span>
            <span>{formatVnd(shift.total_cash_sales)}</span>
          </div>
          <div className="flex justify-between">
            <span>(-) Hoàn TM theo HĐ:</span>
            <span>-{formatVnd(shift.total_cash_refunds)}</span>
          </div>
          <div className="flex justify-between">
            <span>(+) Thu lẻ khác:</span>
            <span>{formatVnd(shift.total_cash_in)}</span>
          </div>
          <div className="flex justify-between">
            <span>(-) Chi lẻ trong ca:</span>
            <span>-{formatVnd(shift.total_cash_out)}</span>
          </div>
          <div className="flex justify-between">
            <span>(-) Nộp giữa ca:</span>
            <span>-{formatVnd(shift.total_cash_drop)}</span>
          </div>
          <div className="mt-1 flex justify-between border-t border-dashed border-black/40 pt-1 font-bold">
            <span>LÝ THUYẾT KÉT:</span>
            <span>{formatVnd(shift.expected_cash)}</span>
          </div>
          {shift.actual_cash !== null && (
            <>
              <div className="flex justify-between font-bold">
                <span>THỰC ĐẾM:</span>
                <span>{formatVnd(shift.actual_cash)}</span>
              </div>
              <div className="flex justify-between font-bold">
                <span>CHÊNH LỆCH:</span>
                <span>
                  {variance !== null && variance > 0 ? '+' : ''}
                  {formatVnd(variance ?? 0)}
                </span>
              </div>
            </>
          )}
          {shift.variance_reason && (
            <p className="mt-1 text-[0.92em] italic">Giải trình: {shift.variance_reason}</p>
          )}
        </div>

        {/* Denominations */}
        {denomRows.length > 0 && (
          <div className="mt-2 space-y-0.5 border-t border-dashed border-black/40 pt-2 tabular-nums">
            <p className="mb-1 font-bold uppercase">3. Kiểm đếm mệnh giá VNĐ</p>
            {denomRows.map((row) => (
              <div key={row.value} className="flex justify-between text-[0.92em]">
                <span>
                  {formatVnd(row.value)} x {row.count}
                </span>
                <span>{formatVnd(row.value * row.count)}</span>
              </div>
            ))}
          </div>
        )}

        {/* Handover Split */}
        {shift.status === 'closed' && (
          <div className="mt-2 space-y-0.5 border-t border-dashed border-black/40 pt-2 tabular-nums">
            <p className="mb-1 font-bold uppercase">4. Phân bổ bàn giao</p>
            <div className="flex justify-between font-bold">
              <span>Rút nộp chủ:</span>
              <span>{formatVnd(shift.cash_dropped_to_safe)}</span>
            </div>
            <div className="flex justify-between font-bold">
              <span>Đầu két ca sau:</span>
              <span>{formatVnd(shift.next_shift_float)}</span>
            </div>
          </div>
        )}

        {/* Cash Movements Brief */}
        {shift.cash_movements.length > 0 && (
          <div className="mt-2 space-y-0.5 border-t border-dashed border-black/40 pt-2 tabular-nums">
            <p className="mb-1 font-bold uppercase">5. Phiếu thu/chi lẻ ({shift.cash_movements.length})</p>
            {shift.cash_movements.map((m) => (
              <div key={m.id} className="text-[0.9em]">
                <div className="flex justify-between gap-2">
                  <span>{MOVEMENT_TYPE_META[m.movement_type]?.shortLabel ?? m.movement_type}</span>
                  <span>
                    {MOVEMENT_TYPE_META[m.movement_type]?.sign ?? ''}
                    {formatVnd(m.amount)}
                  </span>
                </div>
                <p className="truncate pl-2 text-black/70">{m.reason}</p>
              </div>
            ))}
          </div>
        )}

        {shift.closing_note && (
          <div className="mt-2 border-t border-dashed border-black/40 pt-1.5 text-[0.9em]">
            <p>Ghi chú: {shift.closing_note}</p>
          </div>
        )}

        {/* Signatures */}
        <div className="mt-4 grid grid-cols-2 gap-3 border-t border-dashed border-black/40 pt-3 text-center text-[0.9em]">
          <div>
            <p className="font-bold">Người giao ca</p>
            <p className="mt-7 border-t border-dotted border-black/40 pt-1">
              {shift.closed_by_name ?? shift.opened_by_name ?? '—'}
            </p>
          </div>
          <div>
            <p className="font-bold">Người nhận ca</p>
            <p className="mt-7 border-t border-dotted border-black/40 pt-1">
              {shift.handover_to_user_name ?? 'Chưa xác nhận'}
            </p>
          </div>
        </div>
      </div>
    </div>
  );
}
