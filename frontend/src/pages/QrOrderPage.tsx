import { useEffect, useMemo, useState } from 'react';
import { useParams, useSearchParams } from 'react-router-dom';
import { useMutation, useQuery } from '@tanstack/react-query';
import {
  AlertCircle,
  CheckCircle2,
  Clock,
  Coffee,
  Loader2,
  MapPin,
  Minus,
  Phone,
  Plus,
  Search,
  ShoppingBag,
  Trash2,
  X,
  XCircle,
} from 'lucide-react';
import { api } from '../api/client';
import type {
  PublicModifierGroupInfo,
  PublicProductInfo,
  PublicQrOrderStatusResponse,
} from '../types';
import { formatDateTimeVN, formatVnd } from '../utils/format';

interface GuestCartLine {
  key: string;
  productId: string;
  productName: string;
  variantId: string | null;
  variantName: string;
  modifierOptionIds: string[];
  modifierNames: string[];
  unitPrice: number;
  quantity: number;
  notes: string;
}

const storageKey = (token: string) => `cafe_qr_last_req_${token}`;

export function QrOrderPage() {
  const { qrToken = '' } = useParams<{ qrToken: string }>();
  const [searchParams, setSearchParams] = useSearchParams();

  const [categoryFilter, setCategoryFilter] = useState<string>('all');
  const [searchTerm, setSearchTerm] = useState('');

  // Item configuration modal
  const [configProduct, setConfigProduct] = useState<PublicProductInfo | null>(null);
  const [selectedVariantId, setSelectedVariantId] = useState<string | null>(null);
  const [selectedMods, setSelectedMods] = useState<string[]>([]);
  const [itemQty, setItemQty] = useState(1);
  const [itemNotes, setItemNotes] = useState('');
  const [modalError, setModalError] = useState<string | null>(null);

  // Guest cart & submit drawer
  const [cart, setCart] = useState<GuestCartLine[]>([]);
  const [cartOpen, setCartOpen] = useState(false);
  const [customerName, setCustomerName] = useState('');
  const [customerPhone, setCustomerPhone] = useState('');
  const [orderNotes, setOrderNotes] = useState('');
  const [submitError, setSubmitError] = useState<string | null>(null);

  // Request tracking
  const initialReqId =
    searchParams.get('req') ||
    (() => {
      try {
        return qrToken ? localStorage.getItem(storageKey(qrToken)) : null;
      } catch {
        return null;
      }
    })();
  const [trackingRequestId, setTrackingRequestId] = useState<string | null>(initialReqId);

  const {
    data: menu,
    isLoading,
    isError,
    error,
  } = useQuery({
    queryKey: ['public-qr-menu', qrToken],
    queryFn: () => api.getPublicQrMenu(qrToken),
    enabled: Boolean(qrToken),
    retry: false,
    staleTime: 30_000,
  });

  const { data: trackedStatus } = useQuery<PublicQrOrderStatusResponse>({
    queryKey: ['public-qr-request', qrToken, trackingRequestId],
    queryFn: () => api.getPublicQrRequestStatus(qrToken, trackingRequestId!),
    enabled: Boolean(qrToken && trackingRequestId),
    refetchInterval: (query) => {
      const st = query.state.data?.status;
      return st === 'approved' || st === 'rejected' ? false : 4000;
    },
    retry: false,
  });

  useEffect(() => {
    if (menu?.store.store_name) {
      document.title = `${menu.table.name} · ${menu.store.store_name}`;
    }
  }, [menu]);

  const modifierGroupMap = useMemo(() => {
    const map = new Map<string, PublicModifierGroupInfo>();
    menu?.modifier_groups.forEach((g) => map.set(g.id, g));
    return map;
  }, [menu]);

  const filteredProducts = useMemo(() => {
    if (!menu) return [];
    const needle = searchTerm.trim().toLowerCase();
    return menu.products.filter((p) => {
      if (categoryFilter !== 'all' && p.category_id !== categoryFilter) return false;
      if (!needle) return true;
      return (
        p.name.toLowerCase().includes(needle) ||
        p.description.toLowerCase().includes(needle) ||
        p.category_name.toLowerCase().includes(needle)
      );
    });
  }, [menu, categoryFilter, searchTerm]);

  const cartCount = cart.reduce((s, l) => s + l.quantity, 0);
  const cartTotal = cart.reduce((s, l) => s + l.unitPrice * l.quantity, 0);

  const openConfig = (p: PublicProductInfo) => {
    const defaultVar = p.variants.find((v) => v.is_default) ?? p.variants[0] ?? null;
    setConfigProduct(p);
    setSelectedVariantId(defaultVar?.id ?? null);
    setSelectedMods([]);
    setItemQty(1);
    setItemNotes('');
    setModalError(null);
  };

  const toggleModifier = (group: PublicModifierGroupInfo, optId: string) => {
    setModalError(null);
    setSelectedMods((prev) => {
      if (group.selection_type === 'single') {
        const groupOptIds = new Set(group.options.map((o) => o.id));
        const withoutGroup = prev.filter((id) => !groupOptIds.has(id));
        if (prev.includes(optId) && !group.is_required) {
          return withoutGroup;
        }
        return [...withoutGroup, optId];
      }
      return prev.includes(optId) ? prev.filter((id) => id !== optId) : [...prev, optId];
    });
  };

  const computedConfigUnitPrice = useMemo(() => {
    if (!configProduct) return 0;
    const varAdj =
      configProduct.variants.find((v) => v.id === selectedVariantId)?.price_adjustment ?? 0;
    let modAdj = 0;
    for (const id of selectedMods) {
      for (const gid of configProduct.modifier_group_ids) {
        const opt = modifierGroupMap.get(gid)?.options.find((o) => o.id === id);
        if (opt) modAdj += opt.price_adjustment;
      }
    }
    return Math.max(0, configProduct.base_price + varAdj + modAdj);
  }, [configProduct, selectedVariantId, selectedMods, modifierGroupMap]);

  const confirmAddToCart = () => {
    if (!configProduct) return;
    for (const gid of configProduct.modifier_group_ids) {
      const group = modifierGroupMap.get(gid);
      if (group?.is_required) {
        const picked = group.options.some((o) => selectedMods.includes(o.id));
        if (!picked) {
          setModalError(`Vui lòng chọn "${group.name}".`);
          return;
        }
      }
    }

    const variant = configProduct.variants.find((v) => v.id === selectedVariantId) ?? null;
    const modNames: string[] = [];
    for (const gid of configProduct.modifier_group_ids) {
      const group = modifierGroupMap.get(gid);
      if (!group) continue;
      for (const opt of group.options) {
        if (selectedMods.includes(opt.id)) {
          modNames.push(opt.name);
        }
      }
    }
    const cleanNotes = itemNotes.trim();
    const sortedMods = [...selectedMods].sort();
    const key = [configProduct.id, variant?.id ?? '', sortedMods.join(','), cleanNotes].join('|');

    setCart((prev) => {
      const idx = prev.findIndex((l) => l.key === key);
      if (idx >= 0) {
        const next = [...prev];
        next[idx] = { ...next[idx], quantity: Math.min(99, next[idx].quantity + itemQty) };
        return next;
      }
      return [
        ...prev,
        {
          key,
          productId: configProduct.id,
          productName: configProduct.name,
          variantId: variant?.id ?? null,
          variantName: variant?.name ?? '',
          modifierOptionIds: sortedMods,
          modifierNames: modNames,
          unitPrice: computedConfigUnitPrice,
          quantity: itemQty,
          notes: cleanNotes,
        },
      ];
    });
    setConfigProduct(null);
  };

  const submitMutation = useMutation({
    mutationFn: () =>
      api.submitPublicQrOrder(qrToken, {
        customer_name: customerName.trim(),
        customer_phone: customerPhone.trim(),
        notes: orderNotes.trim(),
        items: cart.map((l) => ({
          product_id: l.productId,
          variant_id: l.variantId,
          modifier_option_ids: l.modifierOptionIds,
          quantity: l.quantity,
          notes: l.notes,
        })),
      }),
    onSuccess: (created) => {
      setCart([]);
      setCartOpen(false);
      setOrderNotes('');
      setSubmitError(null);
      setTrackingRequestId(created.id);
      setSearchParams({ req: created.id });
      try {
        localStorage.setItem(storageKey(qrToken), created.id);
      } catch {
        // ignore storage errors
      }
    },
    onError: (err) => {
      setSubmitError(err instanceof Error ? err.message : 'Gửi yêu cầu gọi món thất bại.');
    },
  });

  const clearTracking = () => {
    setTrackingRequestId(null);
    setSearchParams({});
    try {
      localStorage.removeItem(storageKey(qrToken));
    } catch {
      // ignore storage errors
    }
  };

  if (isLoading) {
    return (
      <div className="flex min-h-screen flex-col items-center justify-center bg-cream-50 p-6 text-center">
        <Loader2 className="h-8 w-8 animate-spin text-roast-600" />
        <p className="mt-3 text-sm font-medium text-espresso-700">Đang tải thực đơn quán…</p>
      </div>
    );
  }

  if (isError || !menu) {
    return (
      <div className="flex min-h-screen items-center justify-center bg-cream-50 p-5">
        <div className="w-full max-w-sm rounded-3xl border border-rose-200 bg-white p-7 text-center shadow-lg">
          <div className="mx-auto flex h-14 w-14 items-center justify-center rounded-2xl bg-rose-50 text-rose-600">
            <AlertCircle className="h-7 w-7" />
          </div>
          <h1 className="mt-4 text-lg font-extrabold text-espresso-950">
            Mã QR không hợp lệ hoặc đã hết hạn
          </h1>
          <p className="mt-2 text-xs leading-relaxed text-espresso-600">
            {error instanceof Error
              ? error.message
              : 'Mã bàn này có thể đã được đổi mới hoặc tạm ngưng phục vụ. Vui lòng quét lại mã QR mới trên bàn hoặc nhờ nhân viên hỗ trợ.'}
          </p>
        </div>
      </div>
    );
  }

  return (
    <div className="min-h-screen bg-cream-50 pb-28">
      {/* Header */}
      <header className="sticky top-0 z-20 border-b border-cream-200 bg-espresso-900 text-cream-50 shadow-md">
        <div className="mx-auto max-w-2xl px-4 py-3.5">
          <div className="flex items-start justify-between gap-3">
            <div className="min-w-0">
              <div className="flex items-center gap-2">
                <Coffee className="h-5 w-5 shrink-0 text-roast-400" />
                <h1 className="truncate text-base font-extrabold">{menu.store.store_name}</h1>
              </div>
              <div className="mt-1 flex flex-wrap items-center gap-x-3 gap-y-0.5 text-[11px] text-espresso-300">
                {menu.store.address && (
                  <span className="inline-flex items-center gap-1 truncate">
                    <MapPin className="h-3 w-3 shrink-0" />
                    {menu.store.address}
                  </span>
                )}
                {menu.store.phone && (
                  <span className="inline-flex items-center gap-1">
                    <Phone className="h-3 w-3 shrink-0" />
                    {menu.store.phone}
                  </span>
                )}
              </div>
            </div>
            <div className="shrink-0 rounded-2xl bg-roast-500/20 px-3 py-1.5 text-right ring-1 ring-roast-400/40">
              <p className="text-[10px] font-semibold uppercase tracking-wide text-roast-200">
                {menu.table.zone_name}
              </p>
              <p className="text-sm font-extrabold text-white">{menu.table.name}</p>
            </div>
          </div>
        </div>
      </header>

      <main className="mx-auto max-w-2xl space-y-4 px-4 pt-4">
        {/* Live Order Status Tracker */}
        {trackedStatus && (
          <section
            className={`rounded-3xl border p-4 shadow-sm ${
              trackedStatus.status === 'approved'
                ? 'border-emerald-200 bg-emerald-50/90'
                : trackedStatus.status === 'rejected'
                  ? 'border-rose-200 bg-rose-50/90'
                  : 'border-amber-200 bg-amber-50/90'
            }`}
          >
            <div className="flex items-start justify-between gap-2">
              <div className="flex items-start gap-2.5">
                {trackedStatus.status === 'approved' ? (
                  <CheckCircle2 className="mt-0.5 h-5 w-5 shrink-0 text-emerald-600" />
                ) : trackedStatus.status === 'rejected' ? (
                  <XCircle className="mt-0.5 h-5 w-5 shrink-0 text-rose-600" />
                ) : (
                  <Clock className="mt-0.5 h-5 w-5 shrink-0 animate-pulse text-amber-600" />
                )}
                <div>
                  <p className="text-sm font-extrabold text-espresso-950">
                    {trackedStatus.status === 'approved'
                      ? 'Đơn đã được quán xác nhận!'
                      : trackedStatus.status === 'rejected'
                        ? 'Yêu cầu gọi món bị từ chối'
                        : 'Đang chờ nhân viên xác nhận…'}
                  </p>
                  <p className="text-[11px] font-medium text-espresso-600">
                    Mã yêu cầu: <span className="font-mono font-bold">{trackedStatus.request_code}</span>
                    {trackedStatus.invoice_number ? (
                      <>
                        {' · '}Hóa đơn:{' '}
                        <span className="font-mono font-bold text-emerald-800">
                          {trackedStatus.invoice_number}
                        </span>
                      </>
                    ) : null}
                  </p>
                  <p className="mt-0.5 text-[10px] text-espresso-500">
                    Gửi lúc {formatDateTimeVN(trackedStatus.created_at)}
                    {trackedStatus.status === 'pending' && ' · Tự động cập nhật mỗi 4 giây'}
                  </p>
                </div>
              </div>
              <button
                type="button"
                onClick={clearTracking}
                className="rounded-xl p-1 text-espresso-500 hover:bg-black/5"
                title="Ẩn trạng thái & gọi thêm"
              >
                <X className="h-4 w-4" />
              </button>
            </div>

            {trackedStatus.status === 'rejected' && trackedStatus.reject_reason && (
              <div className="mt-2.5 rounded-xl bg-white/80 px-3 py-2 text-xs font-semibold text-rose-800">
                Lý do: {trackedStatus.reject_reason}
              </div>
            )}

            <div className="mt-3 space-y-1 border-t border-black/10 pt-2.5 text-xs">
              {trackedStatus.items.map((it, idx) => (
                <div key={idx} className="flex justify-between gap-2 text-espresso-800">
                  <span>
                    <strong>{it.quantity}×</strong> {it.product_name}
                    {it.variant_name ? ` (${it.variant_name})` : ''}
                    {it.modifiers.length > 0
                      ? ` · ${it.modifiers.map((m) => m.option_name).join(', ')}`
                      : ''}
                  </span>
                  <span className="shrink-0 font-semibold tabular-nums">
                    {formatVnd(it.line_total)}
                  </span>
                </div>
              ))}
              <div className="flex justify-between border-t border-dashed border-black/15 pt-1.5 font-extrabold text-espresso-950">
                <span>Tạm tính dự kiến</span>
                <span className="tabular-nums">{formatVnd(trackedStatus.estimated_total)}</span>
              </div>
            </div>
          </section>
        )}

        {/* Search & Categories */}
        <div className="space-y-2.5 rounded-3xl border border-cream-200 bg-white p-3.5 shadow-xs">
          <div className="relative">
            <Search className="pointer-events-none absolute top-1/2 left-3.5 h-4 w-4 -translate-y-1/2 text-espresso-400" />
            <input
              type="text"
              value={searchTerm}
              onChange={(e) => setSearchTerm(e.target.value)}
              placeholder="Tìm món uống, bánh ngọt…"
              className="w-full rounded-2xl border border-cream-200 bg-cream-50/80 py-2.5 pr-9 pl-10 text-sm outline-none focus:border-roast-500 focus:bg-white"
            />
            {searchTerm && (
              <button
                type="button"
                onClick={() => setSearchTerm('')}
                className="absolute top-1/2 right-3 -translate-y-1/2 text-espresso-400"
              >
                <X className="h-4 w-4" />
              </button>
            )}
          </div>
          <div className="flex gap-2 overflow-x-auto pb-1">
            <button
              type="button"
              onClick={() => setCategoryFilter('all')}
              className={`shrink-0 rounded-xl px-3.5 py-1.5 text-xs font-bold transition ${
                categoryFilter === 'all'
                  ? 'bg-espresso-900 text-cream-50'
                  : 'bg-cream-100 text-espresso-700'
              }`}
            >
              Tất cả ({menu.products.length})
            </button>
            {menu.categories.map((cat) => (
              <button
                key={cat.id}
                type="button"
                onClick={() => setCategoryFilter(cat.id)}
                className={`shrink-0 rounded-xl px-3.5 py-1.5 text-xs font-bold transition ${
                  categoryFilter === cat.id
                    ? 'bg-roast-600 text-white'
                    : 'bg-cream-100 text-espresso-700'
                }`}
              >
                {cat.name}
              </button>
            ))}
          </div>
        </div>

        {/* Product List */}
        {filteredProducts.length === 0 ? (
          <div className="rounded-3xl border border-dashed border-cream-300 bg-white py-14 text-center text-sm text-espresso-500">
            Không tìm thấy món phù hợp.
          </div>
        ) : (
          <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
            {filteredProducts.map((p) => (
              <button
                key={p.id}
                type="button"
                onClick={() => openConfig(p)}
                className="flex items-center justify-between gap-3 rounded-2xl border border-cream-200 bg-white p-3.5 text-left shadow-xs transition active:scale-[0.98] hover:border-roast-400"
              >
                <div className="flex min-w-0 items-center gap-3">
                  <div className="flex h-14 w-14 shrink-0 items-center justify-center rounded-2xl bg-roast-50 text-roast-600">
                    <Coffee className="h-6 w-6" />
                  </div>
                  <div className="min-w-0">
                    <p className="truncate text-sm font-extrabold text-espresso-950">{p.name}</p>
                    <p className="line-clamp-2 text-[11px] text-espresso-500">
                      {p.description || p.category_name}
                    </p>
                    <p className="mt-1 text-sm font-extrabold text-roast-700 tabular-nums">
                      {formatVnd(p.base_price)}
                    </p>
                  </div>
                </div>
                <span className="flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-espresso-900 text-cream-50">
                  <Plus className="h-4 w-4" />
                </span>
              </button>
            ))}
          </div>
        )}
      </main>

      {/* Floating Bottom Cart Bar */}
      {cartCount > 0 && (
        <div className="fixed inset-x-0 bottom-0 z-30 border-t border-cream-200 bg-white/95 p-3 shadow-2xl backdrop-blur">
          <div className="mx-auto max-w-2xl">
            <button
              type="button"
              onClick={() => {
                setSubmitError(null);
                setCartOpen(true);
              }}
              className="flex w-full items-center justify-between rounded-2xl bg-espresso-900 px-5 py-3.5 text-sm font-bold text-cream-50 shadow-lg active:scale-[0.99]"
            >
              <span className="flex items-center gap-2.5">
                <span className="flex h-6 min-w-6 items-center justify-center rounded-full bg-roast-500 px-1.5 text-xs font-extrabold text-white tabular-nums">
                  {cartCount}
                </span>
                Xem giỏ hàng &amp; Gửi món
              </span>
              <span className="font-extrabold text-roast-300 tabular-nums">
                {formatVnd(cartTotal)}
              </span>
            </button>
          </div>
        </div>
      )}

      {/* Product Config Bottom Sheet / Modal */}
      {configProduct && (
        <div className="fixed inset-0 z-40 flex items-end justify-center bg-black/55 sm:items-center sm:p-4">
          <div className="flex max-h-[88vh] w-full max-w-md flex-col overflow-hidden rounded-t-3xl bg-white shadow-2xl sm:rounded-3xl">
            <div className="flex items-start justify-between border-b border-cream-200 px-5 py-4">
              <div>
                <h2 className="text-lg font-extrabold text-espresso-950">{configProduct.name}</h2>
                <p className="text-xs text-roast-700 font-bold tabular-nums">
                  Giá gốc: {formatVnd(configProduct.base_price)}
                </p>
              </div>
              <button
                type="button"
                onClick={() => setConfigProduct(null)}
                className="rounded-xl p-1.5 text-espresso-500 hover:bg-cream-100"
              >
                <X className="h-5 w-5" />
              </button>
            </div>

            <div className="flex-1 space-y-5 overflow-y-auto px-5 py-4">
              {modalError && (
                <div className="rounded-xl border border-rose-200 bg-rose-50 px-3 py-2 text-xs font-semibold text-rose-800">
                  {modalError}
                </div>
              )}

              {configProduct.variants.length > 0 && (
                <div>
                  <p className="mb-2 text-xs font-bold uppercase tracking-wide text-espresso-600">
                    Chọn size
                  </p>
                  <div className="grid grid-cols-3 gap-2">
                    {configProduct.variants.map((v) => {
                      const active = selectedVariantId === v.id;
                      return (
                        <button
                          key={v.id}
                          type="button"
                          onClick={() => setSelectedVariantId(v.id)}
                          className={`rounded-xl border px-3 py-2 text-center text-xs font-bold transition ${
                            active
                              ? 'border-roast-600 bg-roast-50 text-roast-900 ring-1 ring-roast-500'
                              : 'border-cream-300 bg-white text-espresso-700'
                          }`}
                        >
                          <p>{v.name}</p>
                          <p className="mt-0.5 text-[10px] font-semibold text-espresso-500 tabular-nums">
                            {v.price_adjustment > 0 ? `+${formatVnd(v.price_adjustment)}` : 'Mặc định'}
                          </p>
                        </button>
                      );
                    })}
                  </div>
                </div>
              )}

              {configProduct.modifier_group_ids.map((gid) => {
                const group = modifierGroupMap.get(gid);
                if (!group || group.options.length === 0) return null;
                return (
                  <div key={group.id}>
                    <div className="mb-2 flex items-center justify-between">
                      <p className="text-xs font-bold uppercase tracking-wide text-espresso-600">
                        {group.name}
                      </p>
                      <span className="rounded-full bg-cream-100 px-2 py-0.5 text-[10px] font-semibold text-espresso-600">
                        {group.is_required ? 'Bắt buộc' : group.selection_type === 'single' ? 'Chọn 1' : 'Chọn nhiều'}
                      </span>
                    </div>
                    <div className="grid grid-cols-2 gap-2">
                      {group.options.map((opt) => {
                        const checked = selectedMods.includes(opt.id);
                        return (
                          <button
                            key={opt.id}
                            type="button"
                            onClick={() => toggleModifier(group, opt.id)}
                            className={`flex items-center justify-between rounded-xl border px-3 py-2 text-xs font-semibold transition ${
                              checked
                                ? 'border-roast-600 bg-roast-50 text-roast-900 ring-1 ring-roast-500'
                                : 'border-cream-300 bg-white text-espresso-700'
                            }`}
                          >
                            <span className="truncate">{opt.name}</span>
                            {opt.price_adjustment > 0 && (
                              <span className="ml-1 shrink-0 text-[10px] font-bold text-roast-700 tabular-nums">
                                +{formatVnd(opt.price_adjustment)}
                              </span>
                            )}
                          </button>
                        );
                      })}
                    </div>
                  </div>
                );
              })}

              <div>
                <p className="mb-1.5 text-xs font-bold uppercase tracking-wide text-espresso-600">
                  Ghi chú cho món
                </p>
                <input
                  type="text"
                  maxLength={200}
                  value={itemNotes}
                  onChange={(e) => setItemNotes(e.target.value)}
                  placeholder="VD: Ít đá, để riêng sữa đặc…"
                  className="w-full rounded-xl border border-cream-300 px-3 py-2 text-xs outline-none focus:border-roast-500"
                />
              </div>

              <div className="flex items-center justify-between rounded-2xl bg-cream-50 px-4 py-2.5">
                <span className="text-xs font-bold text-espresso-700">Số lượng</span>
                <div className="flex items-center gap-3">
                  <button
                    type="button"
                    onClick={() => setItemQty((q) => Math.max(1, q - 1))}
                    className="flex h-8 w-8 items-center justify-center rounded-xl border border-cream-300 bg-white text-espresso-800"
                  >
                    <Minus className="h-4 w-4" />
                  </button>
                  <span className="w-6 text-center text-sm font-extrabold tabular-nums">
                    {itemQty}
                  </span>
                  <button
                    type="button"
                    onClick={() => setItemQty((q) => Math.min(99, q + 1))}
                    className="flex h-8 w-8 items-center justify-center rounded-xl border border-cream-300 bg-white text-espresso-800"
                  >
                    <Plus className="h-4 w-4" />
                  </button>
                </div>
              </div>
            </div>

            <div className="border-t border-cream-200 p-4">
              <button
                type="button"
                onClick={confirmAddToCart}
                className="flex w-full items-center justify-between rounded-2xl bg-roast-600 px-5 py-3.5 text-sm font-bold text-white shadow-md hover:bg-roast-700"
              >
                <span>Thêm vào giỏ</span>
                <span className="tabular-nums">{formatVnd(computedConfigUnitPrice * itemQty)}</span>
              </button>
            </div>
          </div>
        </div>
      )}

      {/* Cart Drawer */}
      {cartOpen && (
        <div className="fixed inset-0 z-50 flex items-end justify-center bg-black/55 sm:items-center sm:p-4">
          <div className="flex max-h-[90vh] w-full max-w-md flex-col overflow-hidden rounded-t-3xl bg-white shadow-2xl sm:rounded-3xl">
            <div className="flex items-center justify-between border-b border-cream-200 px-5 py-4">
              <div className="flex items-center gap-2">
                <ShoppingBag className="h-5 w-5 text-roast-600" />
                <h2 className="text-base font-extrabold text-espresso-950">
                  Giỏ gọi món · {menu.table.name}
                </h2>
              </div>
              <button
                type="button"
                onClick={() => setCartOpen(false)}
                className="rounded-xl p-1.5 text-espresso-500 hover:bg-cream-100"
              >
                <X className="h-5 w-5" />
              </button>
            </div>

            <div className="flex-1 space-y-4 overflow-y-auto px-5 py-4">
              {submitError && (
                <div className="rounded-xl border border-rose-200 bg-rose-50 px-3 py-2.5 text-xs font-semibold text-rose-800">
                  {submitError}
                </div>
              )}

              <div className="space-y-2.5">
                {cart.map((line) => (
                  <div
                    key={line.key}
                    className="flex items-start justify-between gap-2 rounded-2xl border border-cream-200 bg-cream-50/60 p-3"
                  >
                    <div className="min-w-0">
                      <p className="text-xs font-extrabold text-espresso-950">
                        {line.productName}
                        {line.variantName ? ` (${line.variantName})` : ''}
                      </p>
                      {line.modifierNames.length > 0 && (
                        <p className="text-[11px] text-espresso-500">
                          {line.modifierNames.join(', ')}
                        </p>
                      )}
                      {line.notes && (
                        <p className="text-[11px] italic text-roast-700">Ghi chú: {line.notes}</p>
                      )}
                      <p className="mt-1 text-xs font-bold text-roast-700 tabular-nums">
                        {formatVnd(line.unitPrice * line.quantity)}
                      </p>
                    </div>
                    <div className="flex shrink-0 items-center gap-1.5">
                      <button
                        type="button"
                        onClick={() =>
                          setCart((prev) =>
                            prev
                              .map((l) =>
                                l.key === line.key ? { ...l, quantity: l.quantity - 1 } : l,
                              )
                              .filter((l) => l.quantity > 0),
                          )
                        }
                        className="flex h-7 w-7 items-center justify-center rounded-lg border border-cream-300 bg-white"
                      >
                        <Minus className="h-3.5 w-3.5" />
                      </button>
                      <span className="w-5 text-center text-xs font-extrabold tabular-nums">
                        {line.quantity}
                      </span>
                      <button
                        type="button"
                        onClick={() =>
                          setCart((prev) =>
                            prev.map((l) =>
                              l.key === line.key
                                ? { ...l, quantity: Math.min(99, l.quantity + 1) }
                                : l,
                            ),
                          )
                        }
                        className="flex h-7 w-7 items-center justify-center rounded-lg border border-cream-300 bg-white"
                      >
                        <Plus className="h-3.5 w-3.5" />
                      </button>
                      <button
                        type="button"
                        onClick={() => setCart((prev) => prev.filter((l) => l.key !== line.key))}
                        className="ml-0.5 rounded-lg p-1 text-rose-500 hover:bg-rose-50"
                      >
                        <Trash2 className="h-3.5 w-3.5" />
                      </button>
                    </div>
                  </div>
                ))}
              </div>

              <div className="space-y-3 border-t border-cream-200 pt-3">
                <div className="grid grid-cols-2 gap-2.5">
                  <div>
                    <label className="mb-1 block text-[11px] font-bold text-espresso-700">
                      Tên của bạn (tùy chọn)
                    </label>
                    <input
                      type="text"
                      maxLength={100}
                      value={customerName}
                      onChange={(e) => setCustomerName(e.target.value)}
                      placeholder="VD: Anh Minh"
                      className="w-full rounded-xl border border-cream-300 px-3 py-2 text-xs outline-none focus:border-roast-500"
                    />
                  </div>
                  <div>
                    <label className="mb-1 block text-[11px] font-bold text-espresso-700">
                      SĐT tích điểm (tùy chọn)
                    </label>
                    <input
                      type="tel"
                      maxLength={30}
                      value={customerPhone}
                      onChange={(e) => setCustomerPhone(e.target.value)}
                      placeholder="090xxxxxxx"
                      className="w-full rounded-xl border border-cream-300 px-3 py-2 text-xs outline-none focus:border-roast-500"
                    />
                  </div>
                </div>
                <div>
                  <label className="mb-1 block text-[11px] font-bold text-espresso-700">
                    Ghi chú đơn hàng
                  </label>
                  <textarea
                    rows={2}
                    maxLength={500}
                    value={orderNotes}
                    onChange={(e) => setOrderNotes(e.target.value)}
                    placeholder="VD: Ra món cùng lúc, thêm ống hút giấy…"
                    className="w-full rounded-xl border border-cream-300 px-3 py-2 text-xs outline-none focus:border-roast-500"
                  />
                </div>
              </div>
            </div>

            <div className="space-y-2.5 border-t border-cream-200 bg-cream-50/70 p-4">
              <div className="flex items-center justify-between text-sm">
                <span className="font-bold text-espresso-700">Tổng dự kiến (chưa VAT)</span>
                <span className="text-base font-extrabold text-roast-700 tabular-nums">
                  {formatVnd(cartTotal)}
                </span>
              </div>
              <button
                type="button"
                disabled={cart.length === 0 || submitMutation.isPending}
                onClick={() => submitMutation.mutate()}
                className="flex w-full items-center justify-center gap-2 rounded-2xl bg-espresso-900 py-3.5 text-sm font-bold text-cream-50 shadow-md disabled:opacity-50"
              >
                {submitMutation.isPending && <Loader2 className="h-4 w-4 animate-spin" />}
                Gửi yêu cầu gọi món tới quầy
              </button>
              <p className="text-center text-[10px] text-espresso-500">
                Yêu cầu sẽ được nhân viên xác nhận trước khi chuyển quầy pha chế.
              </p>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
