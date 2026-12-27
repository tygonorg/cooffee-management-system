import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import {
  AlertTriangle,
  Ban,
  CheckCheck,
  CheckCircle2,
  ChefHat,
  Clock,
  Coffee,
  Loader2,
  RefreshCw,
  Search,
  Volume2,
  VolumeX,
  Wifi,
  WifiOff,
  X,
} from 'lucide-react';
import { api } from '../api/client';
import { useAuth } from '../contexts/AuthContext';
import { useRealtimeEvents } from '../hooks/useRealtimeEvents';
import type { KdsOrderCard, KitchenStatus, ProductStatus } from '../types';
import {
  CHANNEL_META,
  KITCHEN_STATUS_META,
  formatElapsedClock,
  formatTimeVN,
} from '../utils/format';

function playNewOrderBeep() {
  try {
    const AudioCtx =
      window.AudioContext ||
      (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext;
    if (!AudioCtx) return;
    const ctx = new AudioCtx();
    const now = ctx.currentTime;

    [880, 1174.66].forEach((freq, idx) => {
      const osc = ctx.createOscillator();
      const gain = ctx.createGain();
      osc.type = 'sine';
      osc.frequency.setValueAtTime(freq, now + idx * 0.14);
      gain.gain.setValueAtTime(0.001, now + idx * 0.14);
      gain.gain.exponentialRampToValueAtTime(0.18, now + idx * 0.14 + 0.02);
      gain.gain.exponentialRampToValueAtTime(0.001, now + idx * 0.14 + 0.18);
      osc.connect(gain);
      gain.connect(ctx.destination);
      osc.start(now + idx * 0.14);
      osc.stop(now + idx * 0.14 + 0.2);
    });

    window.setTimeout(() => {
      void ctx.close().catch(() => {});
    }, 600);
  } catch {
    // Ignore audio context blocks prior to user gesture.
  }
}

export function KdsPage() {
  const { user } = useAuth();
  const queryClient = useQueryClient();

  const [tab, setTab] = useState<'active' | 'completed'>('active');
  const [soundEnabled, setSoundEnabled] = useState(true);
  const [drawerOpen, setDrawerOpen] = useState(false);
  const [drawerSearch, setDrawerSearch] = useState('');
  const [toast, setToast] = useState<{ kind: 'info' | 'error'; text: string } | null>(null);
  const [nowMs, setNowMs] = useState(() => Date.now());
  const soundEnabledRef = useRef(soundEnabled);

  useEffect(() => {
    soundEnabledRef.current = soundEnabled;
  }, [soundEnabled]);

  useEffect(() => {
    const timer = window.setInterval(() => setNowMs(Date.now()), 1000);
    return () => window.clearInterval(timer);
  }, []);

  const canPrepare = user ? ['admin', 'manager', 'barista'].includes(user.role) : false;

  const handleRealtimeEvent = useCallback(
    (eventName: string) => {
      if (
        eventName === 'order.created' ||
        eventName === 'order.items_updated' ||
        eventName === 'order.paid' ||
        eventName === 'order.cancelled' ||
        eventName === 'order.refunded' ||
        eventName === 'kds.item_status_changed' ||
        eventName === 'kds.order_status_changed'
      ) {
        void queryClient.invalidateQueries({ queryKey: ['kds-queue'] });
        if (eventName === 'order.created' && soundEnabledRef.current) {
          playNewOrderBeep();
          setToast({ kind: 'info', text: 'Có đơn mới gửi xuống quầy pha chế!' });
        }
      }
      if (eventName === 'product.status_changed') {
        void queryClient.invalidateQueries({ queryKey: ['kds-products'] });
        void queryClient.invalidateQueries({ queryKey: ['pos-menu'] });
      }
    },
    [queryClient],
  );

  const sseState = useRealtimeEvents(handleRealtimeEvent, Boolean(user));

  const { data: queue = [], isLoading, refetch, isFetching } = useQuery({
    queryKey: ['kds-queue', tab],
    queryFn: () => api.getKdsQueue(tab),
    // Fallback polling when SSE isn't healthy, gentle sync otherwise.
    refetchInterval: sseState === 'connected' ? 30_000 : 10_000,
  });

  const { data: products = [], isLoading: productsLoading } = useQuery({
    queryKey: ['kds-products'],
    queryFn: () => api.listProducts(),
    enabled: drawerOpen,
  });

  const itemStatusMutation = useMutation({
    mutationFn: ({ itemId, status }: { itemId: string; status: KitchenStatus }) =>
      api.updateKdsItemStatus(itemId, status),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: ['kds-queue'] });
    },
    onError: (err) => {
      setToast({
        kind: 'error',
        text: err instanceof Error ? err.message : 'Không thể cập nhật trạng thái món.',
      });
    },
  });

  const orderStatusMutation = useMutation({
    mutationFn: ({ orderId, status }: { orderId: string; status: KitchenStatus }) =>
      api.updateKdsOrderStatus(orderId, status),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: ['kds-queue'] });
    },
    onError: (err) => {
      setToast({
        kind: 'error',
        text: err instanceof Error ? err.message : 'Không thể cập nhật trạng thái đơn.',
      });
    },
  });

  const toggleProductStatusMutation = useMutation({
    mutationFn: ({ id, status }: { id: string; status: ProductStatus }) =>
      api.updateProductStatus(id, status),
    onSuccess: (updated) => {
      void queryClient.invalidateQueries({ queryKey: ['kds-products'] });
      void queryClient.invalidateQueries({ queryKey: ['pos-menu'] });
      setToast({
        kind: 'info',
        text: `Đã chuyển "${updated.name}" sang ${updated.status === 'out_of_stock' ? 'TẠM HẾT' : 'ĐANG BÁN'}.`,
      });
    },
    onError: (err) => {
      setToast({
        kind: 'error',
        text: err instanceof Error ? err.message : 'Không thể đổi trạng thái món.',
      });
    },
  });

  useEffect(() => {
    if (!toast) return;
    const t = window.setTimeout(() => setToast(null), 4000);
    return () => window.clearTimeout(t);
  }, [toast]);

  const filteredProducts = useMemo(() => {
    const needle = drawerSearch.trim().toLowerCase();
    return products
      .filter((p) => p.status !== 'inactive')
      .filter((p) => {
        if (!needle) return true;
        return (
          p.name.toLowerCase().includes(needle) ||
          p.sku.toLowerCase().includes(needle) ||
          p.category_name.toLowerCase().includes(needle)
        );
      });
  }, [products, drawerSearch]);

  const outOfStockCount = useMemo(
    () => products.filter((p) => p.status === 'out_of_stock').length,
    [products],
  );

  const getUrgencyStyle = (elapsedSec: number) => {
    if (elapsedSec > 600) {
      return {
        border: 'border-rose-400 ring-2 ring-rose-100',
        header: 'bg-rose-600 text-white',
        badge: 'bg-white/20 text-white animate-pulse',
        label: 'Quá hạn (>10p)',
      };
    }
    if (elapsedSec >= 300) {
      return {
        border: 'border-amber-400 ring-2 ring-amber-100',
        header: 'bg-amber-500 text-white',
        badge: 'bg-white/20 text-white',
        label: 'Sắp trễ (5–10p)',
      };
    }
    return {
      border: 'border-emerald-300',
      header: 'bg-emerald-700 text-white',
      badge: 'bg-white/20 text-white',
      label: 'Đúng giờ',
    };
  };

  const renderOrderFooterActions = (card: KdsOrderCard) => {
    const hasPending = card.items.some((i) => i.kitchen_status === 'pending');
    const hasUnready = card.items.some(
      (i) => i.kitchen_status === 'pending' || i.kitchen_status === 'preparing',
    );
    const allReadyOrServed = card.items.every(
      (i) => i.kitchen_status === 'ready' || i.kitchen_status === 'served',
    );
    const hasUnserved = card.items.some((i) => i.kitchen_status !== 'served');

    return (
      <div className="flex flex-wrap gap-2 border-t border-cream-200 bg-cream-50/70 p-3">
        {canPrepare && hasPending && (
          <button
            type="button"
            disabled={orderStatusMutation.isPending}
            onClick={() =>
              orderStatusMutation.mutate({ orderId: card.id, status: 'preparing' })
            }
            className="flex-1 rounded-xl bg-sky-600 px-3 py-2.5 text-xs font-bold text-white transition hover:bg-sky-700 disabled:opacity-50"
          >
            Bắt đầu pha tất cả
          </button>
        )}
        {canPrepare && hasUnready && (
          <button
            type="button"
            disabled={orderStatusMutation.isPending}
            onClick={() => orderStatusMutation.mutate({ orderId: card.id, status: 'ready' })}
            className="flex-1 rounded-xl bg-emerald-600 px-3 py-2.5 text-xs font-bold text-white transition hover:bg-emerald-700 disabled:opacity-50"
          >
            Sẵn sàng tất cả
          </button>
        )}
        {hasUnserved && (canPrepare || allReadyOrServed) && (
          <button
            type="button"
            disabled={orderStatusMutation.isPending}
            onClick={() => orderStatusMutation.mutate({ orderId: card.id, status: 'served' })}
            className="inline-flex flex-1 items-center justify-center gap-1.5 rounded-xl bg-espresso-900 px-3 py-2.5 text-xs font-bold text-cream-50 transition hover:bg-espresso-800 disabled:opacity-50"
          >
            <CheckCheck className="h-4 w-4" />
            Giao tất cả
          </button>
        )}
        {tab === 'completed' && canPrepare && (
          <button
            type="button"
            disabled={orderStatusMutation.isPending}
            onClick={() => orderStatusMutation.mutate({ orderId: card.id, status: 'preparing' })}
            className="flex-1 rounded-xl border border-cream-300 bg-white px-3 py-2 text-xs font-bold text-espresso-700 hover:bg-cream-100"
          >
            Đưa lại đang pha
          </button>
        )}
      </div>
    );
  };

  return (
    <div className="space-y-4">
      {/* Top Toolbar */}
      <div className="flex flex-wrap items-center justify-between gap-3 rounded-2xl border border-cream-200 bg-white p-4 shadow-xs">
        <div className="flex flex-wrap items-center gap-2">
          <div className="inline-flex rounded-xl bg-cream-100 p-1">
            <button
              type="button"
              onClick={() => setTab('active')}
              className={`inline-flex items-center gap-1.5 rounded-lg px-4 py-2 text-xs font-bold transition ${
                tab === 'active'
                  ? 'bg-espresso-900 text-cream-50 shadow-xs'
                  : 'text-espresso-700 hover:bg-white'
              }`}
            >
              <ChefHat className="h-4 w-4" />
              Đang chờ pha {tab === 'active' ? `(${queue.length})` : ''}
            </button>
            <button
              type="button"
              onClick={() => setTab('completed')}
              className={`inline-flex items-center gap-1.5 rounded-lg px-4 py-2 text-xs font-bold transition ${
                tab === 'completed'
                  ? 'bg-espresso-900 text-cream-50 shadow-xs'
                  : 'text-espresso-700 hover:bg-white'
              }`}
            >
              <CheckCircle2 className="h-4 w-4" />
              Đã giao hôm nay
            </button>
          </div>

          <span
            className={`inline-flex items-center gap-1.5 rounded-full px-3 py-1.5 text-xs font-semibold ring-1 ${
              sseState === 'connected'
                ? 'bg-emerald-50 text-emerald-700 ring-emerald-200'
                : 'bg-amber-50 text-amber-800 ring-amber-200'
            }`}
          >
            {sseState === 'connected' ? (
              <Wifi className="h-3.5 w-3.5" />
            ) : (
              <WifiOff className="h-3.5 w-3.5" />
            )}
            {sseState === 'connected'
              ? 'Trực tiếp (SSE)'
              : sseState === 'connecting'
                ? 'Đang kết nối SSE…'
                : 'Đang kết nối lại (Polling)…'}
          </span>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <button
            type="button"
            onClick={() => {
              const next = !soundEnabled;
              setSoundEnabled(next);
              if (next) playNewOrderBeep();
            }}
            className={`inline-flex items-center gap-1.5 rounded-xl border px-3 py-2 text-xs font-bold transition ${
              soundEnabled
                ? 'border-roast-300 bg-roast-50 text-roast-800 hover:bg-roast-100'
                : 'border-cream-200 bg-cream-50 text-espresso-500 hover:bg-cream-100'
            }`}
          >
            {soundEnabled ? <Volume2 className="h-4 w-4" /> : <VolumeX className="h-4 w-4" />}
            {soundEnabled ? 'Chuông: BẬT' : 'Chuông: TẮT'}
          </button>

          <button
            type="button"
            onClick={() => void refetch()}
            className="inline-flex items-center gap-1.5 rounded-xl border border-cream-200 bg-white px-3 py-2 text-xs font-bold text-espresso-700 hover:bg-cream-100"
          >
            <RefreshCw className={`h-4 w-4 ${isFetching ? 'animate-spin' : ''}`} />
            Làm mới
          </button>

          {canPrepare && (
            <button
              type="button"
              onClick={() => setDrawerOpen(true)}
              className="inline-flex items-center gap-1.5 rounded-xl bg-rose-600 px-3.5 py-2 text-xs font-bold text-white shadow-xs transition hover:bg-rose-700"
            >
              <Ban className="h-4 w-4" />
              Báo hết món (86)
              {outOfStockCount > 0 ? ` (${outOfStockCount})` : ''}
            </button>
          )}
        </div>
      </div>

      {/* Legend */}
      <div className="flex flex-wrap items-center gap-4 px-1 text-xs font-medium text-espresso-600">
        <span className="inline-flex items-center gap-1.5">
          <span className="h-2.5 w-2.5 rounded-full bg-emerald-600" />
          &lt; 5 phút (Bình thường)
        </span>
        <span className="inline-flex items-center gap-1.5">
          <span className="h-2.5 w-2.5 rounded-full bg-amber-500" />
          5–10 phút (Ưu tiên)
        </span>
        <span className="inline-flex items-center gap-1.5">
          <span className="h-2.5 w-2.5 rounded-full bg-rose-600" />
          &gt; 10 phút (Cảnh báo trễ)
        </span>
        {!canPrepare && (
          <span className="ml-auto rounded-lg bg-sky-50 px-2.5 py-1 text-[11px] font-semibold text-sky-800 ring-1 ring-sky-200">
            Vai trò Thu ngân: Chỉ đánh dấu Đã giao cho món Sẵn sàng
          </span>
        )}
      </div>

      {toast && (
        <div
          className={`flex items-center justify-between gap-3 rounded-2xl px-4 py-3 text-sm font-semibold ${
            toast.kind === 'error'
              ? 'border border-rose-200 bg-rose-50 text-rose-800'
              : 'border border-emerald-200 bg-emerald-50 text-emerald-800'
          }`}
        >
          <span>{toast.text}</span>
          <button type="button" onClick={() => setToast(null)}>
            <X className="h-4 w-4" />
          </button>
        </div>
      )}

      {/* Queue Grid */}
      {isLoading ? (
        <div className="flex items-center justify-center rounded-3xl border border-cream-200 bg-white py-24 text-sm text-espresso-500">
          <Loader2 className="mr-2 h-5 w-5 animate-spin text-roast-600" />
          Đang tải hàng đợi quầy pha chế…
        </div>
      ) : queue.length === 0 ? (
        <div className="flex flex-col items-center justify-center rounded-3xl border border-dashed border-cream-300 bg-white py-20 text-center">
          <ChefHat className="mb-3 h-12 w-12 text-espresso-300" />
          <p className="text-base font-bold text-espresso-800">
            {tab === 'active'
              ? 'Quầy pha chế đang trống — chưa có đơn chờ!'
              : 'Chưa có đơn hoàn tất hôm nay.'}
          </p>
          <p className="mt-1 text-xs text-espresso-500">
            Đơn hàng mới từ POS sẽ tự động xuất hiện tức thì kèm chuông báo.
          </p>
        </div>
      ) : (
        <div className="grid grid-cols-1 gap-4 md:grid-cols-2 xl:grid-cols-3 2xl:grid-cols-4">
          {queue.map((card) => {
            const elapsedSec = Math.max(
              card.elapsed_seconds,
              Math.floor((nowMs - new Date(card.created_at).getTime()) / 1000),
            );
            const urgency =
              tab === 'active'
                ? getUrgencyStyle(elapsedSec)
                : {
                    border: 'border-cream-200',
                    header: 'bg-slate-700 text-white',
                    badge: 'bg-white/20 text-white',
                    label: 'Hoàn tất',
                  };

            return (
              <div
                key={card.id}
                className={`flex flex-col overflow-hidden rounded-3xl border bg-white shadow-sm ${urgency.border}`}
              >
                {/* Card Header */}
                <div className={`px-4 py-3 ${urgency.header}`}>
                  <div className="flex items-start justify-between gap-2">
                    <div>
                      <p className="text-base font-extrabold tracking-tight tabular-nums">
                        {card.invoice_number}
                      </p>
                      <p className="mt-0.5 text-xs font-semibold opacity-95">
                        {CHANNEL_META[card.channel]?.label ?? card.channel}
                        {card.table_name ? ` · ${card.table_name}` : ''}
                        {card.delivery_source ? ` · ${card.delivery_source}` : ''}
                      </p>
                    </div>
                    <span
                      className={`inline-flex items-center gap-1 rounded-xl px-2.5 py-1 text-sm font-extrabold tabular-nums ${urgency.badge}`}
                    >
                      <Clock className="h-3.5 w-3.5" />
                      {formatElapsedClock(elapsedSec)}
                    </span>
                  </div>
                  <div className="mt-1.5 flex items-center justify-between text-[11px] opacity-90">
                    <span>Gửi lúc {formatTimeVN(card.created_at)}</span>
                    <span className="rounded-md bg-black/20 px-2 py-0.5 font-semibold">
                      {card.status === 'paid' ? 'Đã thanh toán' : 'Đang mở tại bàn'}
                    </span>
                  </div>
                </div>

                {/* Order Note */}
                {card.notes && (
                  <div className="flex items-start gap-2 border-b border-amber-200 bg-amber-50 px-4 py-2 text-xs font-semibold text-amber-900">
                    <AlertTriangle className="mt-0.5 h-3.5 w-3.5 shrink-0" />
                    <span>{card.notes}</span>
                  </div>
                )}

                {/* Items */}
                <div className="flex-1 divide-y divide-cream-100 p-3">
                  {card.items.map((item) => {
                    const meta = KITCHEN_STATUS_META[item.kitchen_status] ?? KITCHEN_STATUS_META.pending;
                    return (
                      <div key={item.id} className="py-2.5 first:pt-0 last:pb-0">
                        <div className="flex items-start justify-between gap-2">
                          <div className="flex items-start gap-2.5">
                            <span className="flex h-8 w-8 shrink-0 items-center justify-center rounded-xl bg-espresso-900 text-sm font-extrabold text-cream-50 tabular-nums">
                              {item.quantity}x
                            </span>
                            <div className="min-w-0">
                              <p
                                className={`text-sm font-bold leading-snug ${
                                  item.kitchen_status === 'served'
                                    ? 'text-espresso-400 line-through'
                                    : 'text-espresso-950'
                                }`}
                              >
                                {item.product_name_snapshot}
                                {item.variant_name_snapshot
                                  ? ` (${item.variant_name_snapshot})`
                                  : ''}
                              </p>
                              {item.modifiers.length > 0 && (
                                <p className="mt-0.5 text-xs font-medium text-espresso-600">
                                  + {item.modifiers.map((m) => m.option_name_snapshot).join(', ')}
                                </p>
                              )}
                              {item.notes && (
                                <p className="mt-0.5 rounded-md bg-roast-50 px-2 py-0.5 text-xs font-semibold text-roast-800">
                                  Ghi chú: {item.notes}
                                </p>
                              )}
                            </div>
                          </div>
                          <span
                            className={`shrink-0 rounded-full px-2 py-0.5 text-[10px] font-bold ${meta.badgeClass}`}
                          >
                            {meta.label}
                          </span>
                        </div>

                        {/* Item action buttons */}
                        <div className="mt-2 flex flex-wrap gap-1.5 pl-10">
                          {canPrepare && item.kitchen_status === 'pending' && (
                            <button
                              type="button"
                              disabled={itemStatusMutation.isPending}
                              onClick={() =>
                                itemStatusMutation.mutate({ itemId: item.id, status: 'preparing' })
                              }
                              className="rounded-lg bg-sky-600 px-3 py-1.5 text-xs font-bold text-white hover:bg-sky-700 disabled:opacity-50"
                            >
                              Bắt đầu pha
                            </button>
                          )}
                          {canPrepare &&
                            (item.kitchen_status === 'pending' ||
                              item.kitchen_status === 'preparing') && (
                              <button
                                type="button"
                                disabled={itemStatusMutation.isPending}
                                onClick={() =>
                                  itemStatusMutation.mutate({ itemId: item.id, status: 'ready' })
                                }
                                className="rounded-lg bg-emerald-600 px-3 py-1.5 text-xs font-bold text-white hover:bg-emerald-700 disabled:opacity-50"
                              >
                                Sẵn sàng
                              </button>
                            )}
                          {item.kitchen_status === 'ready' && (
                            <button
                              type="button"
                              disabled={itemStatusMutation.isPending}
                              onClick={() =>
                                itemStatusMutation.mutate({ itemId: item.id, status: 'served' })
                              }
                              className="rounded-lg bg-espresso-900 px-3 py-1.5 text-xs font-bold text-cream-50 hover:bg-espresso-800 disabled:opacity-50"
                            >
                              Đã giao khách
                            </button>
                          )}
                          {canPrepare && item.kitchen_status === 'preparing' && (
                            <button
                              type="button"
                              disabled={itemStatusMutation.isPending}
                              onClick={() =>
                                itemStatusMutation.mutate({ itemId: item.id, status: 'pending' })
                              }
                              className="rounded-lg border border-cream-300 bg-white px-2.5 py-1.5 text-[11px] font-semibold text-espresso-600 hover:bg-cream-100"
                            >
                              Hoàn lại chờ
                            </button>
                          )}
                        </div>
                      </div>
                    );
                  })}
                </div>

                {/* Card Footer */}
                {renderOrderFooterActions(card)}
              </div>
            );
          })}
        </div>
      )}

      {/* 86 Item Slide-over Drawer */}
      {drawerOpen && (
        <div className="fixed inset-0 z-50 flex justify-end bg-black/50 backdrop-blur-xs">
          <div className="flex h-full w-full max-w-md flex-col bg-white shadow-2xl">
            <div className="flex items-center justify-between border-b border-cream-200 bg-espresso-900 px-5 py-4 text-cream-50">
              <div className="flex items-center gap-2.5">
                <Ban className="h-5 w-5 text-rose-400" />
                <div>
                  <p className="text-sm font-bold">Báo hết món nhanh (86 Item)</p>
                  <p className="text-[11px] text-espresso-300">
                    Đồng bộ tức thì sang màn hình POS qua SSE
                  </p>
                </div>
              </div>
              <button
                type="button"
                onClick={() => setDrawerOpen(false)}
                className="rounded-lg p-1.5 hover:bg-espresso-800"
              >
                <X className="h-5 w-5" />
              </button>
            </div>

            <div className="border-b border-cream-200 p-4">
              <div className="relative">
                <Search className="pointer-events-none absolute top-1/2 left-3 h-4 w-4 -translate-y-1/2 text-espresso-400" />
                <input
                  type="text"
                  value={drawerSearch}
                  onChange={(e) => setDrawerSearch(e.target.value)}
                  placeholder="Tìm món cần báo tạm hết…"
                  className="w-full rounded-xl border border-cream-300 bg-cream-50 py-2.5 pr-4 pl-9 text-sm outline-none focus:border-roast-500 focus:bg-white"
                />
              </div>
            </div>

            <div className="flex-1 space-y-2 overflow-y-auto p-4">
              {productsLoading ? (
                <div className="flex justify-center py-12">
                  <Loader2 className="h-6 w-6 animate-spin text-roast-600" />
                </div>
              ) : filteredProducts.length === 0 ? (
                <p className="py-12 text-center text-sm text-espresso-400">
                  Không tìm thấy món phù hợp.
                </p>
              ) : (
                filteredProducts.map((p) => {
                  const isOut = p.status === 'out_of_stock';
                  return (
                    <div
                      key={p.id}
                      className={`flex items-center justify-between gap-3 rounded-2xl border p-3 ${
                        isOut
                          ? 'border-amber-300 bg-amber-50/70'
                          : 'border-cream-200 bg-white'
                      }`}
                    >
                      <div className="flex min-w-0 items-center gap-3">
                        <div
                          className={`flex h-9 w-9 shrink-0 items-center justify-center rounded-xl ${
                            isOut
                              ? 'bg-amber-200 text-amber-900'
                              : 'bg-cream-100 text-espresso-700'
                          }`}
                        >
                          <Coffee className="h-4 w-4" />
                        </div>
                        <div className="min-w-0">
                          <p className="truncate text-sm font-bold text-espresso-950">{p.name}</p>
                          <p className="truncate text-[11px] text-espresso-500">
                            {p.sku} · {p.category_name}
                          </p>
                        </div>
                      </div>
                      <button
                        type="button"
                        disabled={toggleProductStatusMutation.isPending}
                        onClick={() =>
                          toggleProductStatusMutation.mutate({
                            id: p.id,
                            status: isOut ? 'available' : 'out_of_stock',
                          })
                        }
                        className={`shrink-0 rounded-xl px-3 py-2 text-xs font-bold transition ${
                          isOut
                            ? 'bg-emerald-600 text-white hover:bg-emerald-700'
                            : 'bg-rose-600 text-white hover:bg-rose-700'
                        }`}
                      >
                        {isOut ? 'Mở bán lại' : 'Báo tạm hết'}
                      </button>
                    </div>
                  );
                })
              )}
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
