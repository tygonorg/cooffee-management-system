import { useState } from 'react';
import { Printer } from 'lucide-react';
import type { OrderDetail, StoreSettings } from '../types';
import {
  CHANNEL_META,
  CUSTOMER_TIER_META,
  PAYMENT_METHOD_META,
  buildVietQrPreviewUrl,
  formatDateTimeVN,
  formatVnd,
} from '../utils/format';

interface ThermalReceiptProps {
  order: OrderDetail;
  store: StoreSettings;
  paperWidth?: '80mm' | '58mm';
  onChangePaperWidth?: (w: '80mm' | '58mm') => void;
  showPrintButton?: boolean;
  /** Only render the `#thermal-receipt-print` id on the active printable instance */
  printable?: boolean;
}

export function ThermalReceipt({
  order,
  store,
  paperWidth,
  onChangePaperWidth,
  showPrintButton = true,
  printable = true,
}: ThermalReceiptProps) {
  const [qrFailed, setQrFailed] = useState(false);
  const width = paperWidth ?? store.receipt_paper_width;

  const bankTransferPayment = order.payments.find((p) => p.method === 'bank_transfer');
  const qrAmount = bankTransferPayment
    ? bankTransferPayment.amount
    : order.status === 'open'
      ? order.total_amount
      : 0;

  const qrUrl =
    qrAmount > 0
      ? buildVietQrPreviewUrl({
          bankBin: store.bank_bin,
          accountNo: store.bank_account_no,
          accountName: store.bank_account_name,
          amount: qrAmount,
          addInfo: order.invoice_number,
        })
      : null;

  const handlePrint = () => {
    window.print();
  };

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
              onClick={handlePrint}
              className="inline-flex items-center gap-1.5 rounded-xl bg-roast-600 px-4 py-2 text-xs font-bold text-white shadow-xs transition hover:bg-roast-700"
            >
              <Printer className="h-4 w-4" />
              In hóa đơn ({width})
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
            {order.status === 'open'
              ? 'Phiếu tạm tính'
              : order.status === 'refunded'
                ? 'Hóa đơn đã hoàn tiền'
                : order.status === 'cancelled'
                  ? 'Hóa đơn đã hủy'
                  : 'Hóa đơn thanh toán'}
          </p>
        </div>

        {/* Meta */}
        <div className="mt-2 space-y-0.5 leading-snug">
          <div className="flex justify-between gap-2">
            <span>Số HĐ:</span>
            <span className="font-bold tabular-nums">{order.invoice_number}</span>
          </div>
          <div className="flex justify-between gap-2">
            <span>Ngày giờ:</span>
            <span className="tabular-nums">
              {formatDateTimeVN(order.paid_at ?? order.created_at, store.timezone)}
            </span>
          </div>
          <div className="flex justify-between gap-2">
            <span>Kênh:</span>
            <span>
              {CHANNEL_META[order.channel]?.label ?? order.channel}
              {order.table_name ? ` · ${order.table_name}` : ''}
              {order.delivery_source ? ` · ${order.delivery_source}` : ''}
            </span>
          </div>
          {(order.created_by_name || order.payments[0]?.cashier_name) && (
            <div className="flex justify-between gap-2">
              <span>Thu ngân:</span>
              <span>{order.payments[0]?.cashier_name ?? order.created_by_name}</span>
            </div>
          )}
          {order.customer_name && (
            <div className="flex justify-between gap-2">
              <span>Khách hàng:</span>
              <span className="text-right font-semibold">
                {order.customer_name}
                {order.customer_tier
                  ? ` (${CUSTOMER_TIER_META[order.customer_tier]?.label ?? order.customer_tier})`
                  : ''}
              </span>
            </div>
          )}
        </div>

        {/* Items */}
        <div className="my-2 border-y border-dashed border-black/40 py-2">
          <div className="mb-1 flex justify-between font-bold">
            <span>Món (SL x Giá)</span>
            <span>T.Tiền</span>
          </div>
          <div className="space-y-1.5">
            {order.items.map((item) => (
              <div key={item.id}>
                <div className="flex justify-between gap-2 leading-snug">
                  <span className="font-semibold">
                    {item.product_name_snapshot}
                    {item.variant_name_snapshot ? ` (${item.variant_name_snapshot})` : ''}
                  </span>
                  <span className="shrink-0 tabular-nums">{formatVnd(item.line_total)}</span>
                </div>
                {item.modifiers.length > 0 && (
                  <p className="pl-2 text-[0.9em] text-black/75">
                    + {item.modifiers.map((m) => m.option_name_snapshot).join(', ')}
                  </p>
                )}
                {item.notes && (
                  <p className="pl-2 text-[0.9em] italic text-black/75">Ghi chú: {item.notes}</p>
                )}
                <p className="pl-2 text-[0.9em] tabular-nums text-black/70">
                  {item.quantity} x {formatVnd(item.unit_price)}
                </p>
              </div>
            ))}
          </div>
        </div>

        {/* Totals */}
        <div className="space-y-0.5 tabular-nums">
          <div className="flex justify-between">
            <span>Tạm tính:</span>
            <span>{formatVnd(order.subtotal)}</span>
          </div>
          {order.discount_amount > 0 && (
            <div className="flex justify-between">
              <span>
                Giảm giá
                {order.discount_type === 'percent' ? ` (${order.discount_value}%)` : ''}:
              </span>
              <span>-{formatVnd(order.discount_amount)}</span>
            </div>
          )}
          {order.promotion_discount_amount > 0 && (
            <div className="flex justify-between">
              <span>
                KM ({order.promotion_code_snapshot ?? order.promotion_name ?? 'Khuyến mãi'}):
              </span>
              <span>-{formatVnd(order.promotion_discount_amount)}</span>
            </div>
          )}
          {order.points_discount_amount > 0 && (
            <div className="flex justify-between">
              <span>Đổi {order.points_redeemed} điểm:</span>
              <span>-{formatVnd(order.points_discount_amount)}</span>
            </div>
          )}
          {order.vat_amount > 0 && (
            <div className="flex justify-between">
              <span>VAT ({order.vat_percent}%):</span>
              <span>{formatVnd(order.vat_amount)}</span>
            </div>
          )}
          <div className="mt-1 flex justify-between border-t border-dashed border-black/40 pt-1 text-[1.15em] font-bold">
            <span>TỔNG CỘNG:</span>
            <span>{formatVnd(order.total_amount)}</span>
          </div>
          {order.points_earned > 0 && (
            <div className="flex justify-between pt-0.5 text-[0.92em] font-semibold">
              <span>Điểm tích lũy hóa đơn:</span>
              <span>+{order.points_earned} điểm</span>
            </div>
          )}
        </div>

        {/* Payments */}
        {order.payments.length > 0 && (
          <div className="mt-2 space-y-0.5 border-t border-dashed border-black/40 pt-2 tabular-nums">
            {order.payments.map((p) => (
              <div key={p.id}>
                <div className="flex justify-between font-semibold">
                  <span>{PAYMENT_METHOD_META[p.method]?.label ?? p.method}:</span>
                  <span>{formatVnd(p.amount)}</span>
                </div>
                {p.method === 'cash' && p.cash_received !== null && (
                  <>
                    <div className="flex justify-between pl-2 text-[0.92em]">
                      <span>Khách đưa:</span>
                      <span>{formatVnd(p.cash_received)}</span>
                    </div>
                    <div className="flex justify-between pl-2 text-[0.92em] font-bold">
                      <span>Tiền thối lại:</span>
                      <span>{formatVnd(p.change_given ?? 0)}</span>
                    </div>
                  </>
                )}
              </div>
            ))}
          </div>
        )}

        {/* VietQR */}
        {qrUrl && !qrFailed && (
          <div className="mt-3 flex flex-col items-center border-t border-dashed border-black/40 pt-2 text-center">
            <p className="mb-1 text-[0.92em] font-bold">Quét mã VietQR để chuyển khoản</p>
            <img
              src={qrUrl}
              alt={`VietQR ${order.invoice_number}`}
              onError={() => setQrFailed(true)}
              className={width === '80mm' ? 'h-36 w-36 object-contain' : 'h-28 w-28 object-contain'}
            />
            <p className="mt-1 text-[0.88em]">
              ND: <strong>{order.invoice_number}</strong> · {formatVnd(qrAmount)}
            </p>
          </div>
        )}

        {/* Refund / Cancel Note */}
        {order.cancelled_reason && (
          <div className="mt-2 border-t border-dashed border-black/40 pt-1.5 text-[0.92em]">
            <p className="font-bold">Lý do: {order.cancelled_reason}</p>
          </div>
        )}

        {/* Footer */}
        {store.receipt_footer && (
          <p className="mt-3 border-t border-dashed border-black/40 pt-2 text-center text-[0.92em] leading-snug">
            {store.receipt_footer}
          </p>
        )}
      </div>
    </div>
  );
}
