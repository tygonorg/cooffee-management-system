import { useCallback, useEffect, useMemo, useState } from 'react';
import { Link, useSearchParams } from 'react-router-dom';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import {
  AlertCircle,
  AlertTriangle,
  Award,
  CheckCircle2,
  Clock,
  Coffee,
  CreditCard,
  Loader2,
  Minus,
  Plus,
  QrCode,
  RefreshCw,
  Save,
  Search,
  ShoppingBag,
  Sparkles,
  Tag,
  Trash2,
  UserCheck,
  UserPlus,
  X,
  XCircle,
} from 'lucide-react';
import { api } from '../api/client';
import { useRealtimeEvents } from '../hooks/useRealtimeEvents';
import { PosItemModal, type ConfiguredCartSelection } from '../components/PosItemModal';
import { PaymentModal } from '../components/PaymentModal';
import { ThermalReceipt } from '../components/ThermalReceipt';
import type {
  Customer,
  DiscountType,
  EvaluatedPromotion,
  OrderChannel,
  OrderDetail,
  OrderItemInput,
  PaymentInput,
  Product,
  QrOrderStatus,
} from '../types';
import {
  CHANNEL_META,
  CUSTOMER_TIER_META,
  PROMO_TYPE_META,
  formatDateTimeVN,
  formatVnd,
} from '../utils/format';

interface DraftLine {
  localId: string;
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

const DELIVERY_SOURCES = ['GrabFood', 'ShopeeFood', 'BeFood', 'Tự giao'];

function computeTotals(
  subtotal: number,
  discountType: DiscountType,
  discountValue: number,
  promoDiscountAmount: number,
  pointsDiscountAmount: number,
  vatPercent: number,
) {
  const safeVal = Math.max(0, Math.round(discountValue || 0));
  const manualDiscountAmount =
    discountType === 'percent'
      ? Math.floor((subtotal * Math.min(100, safeVal) + 50) / 100)
      : discountType === 'fixed'
        ? Math.min(subtotal, safeVal)
        : 0;
  const totalDiscount = Math.min(
    subtotal,
    manualDiscountAmount + Math.max(0, promoDiscountAmount) + Math.max(0, pointsDiscountAmount),
  );
  const taxable = Math.max(0, subtotal - totalDiscount);
  const vatAmount = Math.floor((taxable * vatPercent + 50) / 100);
  const totalAmount = taxable + vatAmount;
  return { discountAmount: manualDiscountAmount, vatAmount, totalAmount };
}

export function PosPage() {
  const queryClient = useQueryClient();
  const [searchParams, setSearchParams] = useSearchParams();
  const urlOrderId = searchParams.get('orderId');
  const urlTableId = searchParams.get('tableId');

  const [selectedCategoryId, setSelectedCategoryId] = useState<string>('all');
  const [searchTerm, setSearchTerm] = useState('');
  const [selectedProduct, setSelectedProduct] = useState<Product | null>(null);

  // Active order state (either editing an open server order or composing a new local cart)
  const [activeOrderId, setActiveOrderId] = useState<string | null>(urlOrderId);
  const [channel, setChannel] = useState<OrderChannel>(urlTableId ? 'dine_in' : 'take_away');
  const [tableId, setTableId] = useState<string>(urlTableId ?? '');
  const [deliverySource, setDeliverySource] = useState<string>('GrabFood');
  const [discountType, setDiscountType] = useState<DiscountType>('none');
  const [discountValue, setDiscountValue] = useState<number>(0);
  const [notes, setNotes] = useState<string>('');
  const [draftLines, setDraftLines] = useState<DraftLine[]>([]);

  // Phase 4: CRM, Loyalty & Promotions state
  const [phoneQuery, setPhoneQuery] = useState('');
  const [attachedCustomer, setAttachedCustomer] = useState<Customer | null>(null);
  const [lookupBusy, setLookupBusy] = useState(false);
  const [lookupMsg, setLookupMsg] = useState<string | null>(null);
  const [quickAddOpen, setQuickAddOpen] = useState(false);
  const [quickAddName, setQuickAddName] = useState('');
  const [voucherInput, setVoucherInput] = useState('');
  const [appliedVoucherCode, setAppliedVoucherCode] = useState('');
  const [selectedPromoId, setSelectedPromoId] = useState<string | null>(null);
  const [pointsToRedeem, setPointsToRedeem] = useState<number>(0);

  const [paymentModalOpen, setPaymentModalOpen] = useState(false);
  const [paymentError, setPaymentError] = useState<string | null>(null);
  const [completedOrder, setCompletedOrder] = useState<OrderDetail | null>(null);
  const [receiptWidth, setReceiptWidth] = useState<'80mm' | '58mm'>('80mm');
  const [feedback, setFeedback] = useState<{ kind: 'success' | 'error'; text: string } | null>(null);

  // Phase 6: QR Order approval queue drawer
  const [qrDrawerOpen, setQrDrawerOpen] = useState(false);
  const [qrTab, setQrTab] = useState<QrOrderStatus>('pending');
  const [rejectingId, setRejectingId] = useState<string | null>(null);
  const [rejectReason, setRejectReason] = useState('');

  const { data: menu, isLoading: menuLoading } = useQuery({
    queryKey: ['pos-menu'],
    queryFn: api.getPosMenu,
  });

  const { data: tables = [] } = useQuery({
    queryKey: ['tables'],
    queryFn: () => api.listTables({ include_inactive: false }),
  });

  const { data: store } = useQuery({
    queryKey: ['settings'],
    queryFn: api.getSettings,
  });

  const { data: currentShift } = useQuery({
    queryKey: ['current-shift'],
    queryFn: api.getCurrentShift,
  });

  const { data: pendingQrOrders = [] } = useQuery({
    queryKey: ['qr-orders', 'pending'],
    queryFn: () => api.listQrOrders('pending'),
    refetchInterval: 30_000,
  });

  const { data: tabQrOrders = [], isLoading: qrListLoading } = useQuery({
    queryKey: ['qr-orders', qrTab],
    queryFn: () => api.listQrOrders(qrTab),
    enabled: qrDrawerOpen && qrTab !== 'pending',
  });

  const displayedQrOrders = qrTab === 'pending' ? pendingQrOrders : tabQrOrders;

  const approveQrMutation = useMutation({
    mutationFn: (id: string) => api.approveQrOrder(id),
    onSuccess: (res) => {
      void queryClient.invalidateQueries({ queryKey: ['qr-orders'] });
      void queryClient.invalidateQueries({ queryKey: ['tables'] });
      void queryClient.invalidateQueries({ queryKey: ['orders'] });
      void queryClient.invalidateQueries({ queryKey: ['kds-queue'] });
      setFeedback({
        kind: 'success',
        text: res.created_new_order
          ? `Đã duyệt ${res.request.request_code} → Mở đơn mới ${res.order.invoice_number} (${res.request.table_name}).`
          : `Đã duyệt ${res.request.request_code} → Thêm món vào đơn ${res.order.invoice_number} (${res.request.table_name}).`,
      });
    },
    onError: (err) => {
      setFeedback({
        kind: 'error',
        text: err instanceof Error ? err.message : 'Duyệt yêu cầu QR thất bại.',
      });
    },
  });

  const rejectQrMutation = useMutation({
    mutationFn: ({ id, reason }: { id: string; reason: string }) => api.rejectQrOrder(id, reason),
    onSuccess: (res) => {
      setRejectingId(null);
      setRejectReason('');
      void queryClient.invalidateQueries({ queryKey: ['qr-orders'] });
      setFeedback({
        kind: 'success',
        text: `Đã từ chối yêu cầu ${res.request_code} (${res.table_name}).`,
      });
    },
    onError: (err) => {
      setFeedback({
        kind: 'error',
        text: err instanceof Error ? err.message : 'Từ chối yêu cầu QR thất bại.',
      });
    },
  });

  const handlePosRealtime = useCallback(
    (eventName: string, payload: { data: Record<string, unknown> }) => {
      if (eventName === 'product.status_changed') {
        void queryClient.invalidateQueries({ queryKey: ['pos-menu'] });
        const name = typeof payload.data.name === 'string' ? payload.data.name : 'Món uống';
        const status = payload.data.status;
        setFeedback({
          kind: status === 'out_of_stock' ? 'error' : 'success',
          text:
            status === 'out_of_stock'
              ? `Quầy pha chế vừa báo TẠM HẾT: ${name}`
              : `Quầy pha chế đã mở bán lại: ${name}`,
        });
      }
      if (
        eventName === 'shift.opened' ||
        eventName === 'shift.closed' ||
        eventName === 'shift.movement_created'
      ) {
        void queryClient.invalidateQueries({ queryKey: ['current-shift'] });
      }
      if (eventName === 'qr_order.created') {
        void queryClient.invalidateQueries({ queryKey: ['qr-orders'] });
        const tbl = typeof payload.data.table_name === 'string' ? payload.data.table_name : 'bàn';
        const code = typeof payload.data.request_code === 'string' ? payload.data.request_code : '';
        setFeedback({
          kind: 'success',
          text: `Có yêu cầu gọi món QR mới từ ${tbl}${code ? ` (${code})` : ''}!`,
        });
      }
      if (eventName === 'qr_order.reviewed') {
        void queryClient.invalidateQueries({ queryKey: ['qr-orders'] });
        void queryClient.invalidateQueries({ queryKey: ['tables'] });
      }
    },
    [queryClient],
  );

  useRealtimeEvents(handlePosRealtime, true);

  const { data: loadedOrder, refetch: refetchLoadedOrder } = useQuery({
    queryKey: ['order', activeOrderId],
    queryFn: () => api.getOrder(activeOrderId!),
    enabled: Boolean(activeOrderId),
  });

  useEffect(() => {
    if (store?.receipt_paper_width) {
      setReceiptWidth(store.receipt_paper_width);
    }
  }, [store?.receipt_paper_width]);

  // If navigated with tableId that already has an active open order, load that order automatically
  useEffect(() => {
    if (urlOrderId) {
      setActiveOrderId(urlOrderId);
      return;
    }
    if (urlTableId && tables.length > 0) {
      const target = tables.find((t) => t.id === urlTableId);
      if (target) {
        setChannel('dine_in');
        setTableId(target.id);
        if (target.active_order_id && target.active_order_id !== activeOrderId) {
          setActiveOrderId(target.active_order_id);
        }
      }
    }
  }, [urlOrderId, urlTableId, tables, activeOrderId]);

  useEffect(() => {
    if (loadedOrder && loadedOrder.status === 'open') {
      setChannel(loadedOrder.channel);
      setTableId(loadedOrder.table_id ?? '');
      setDeliverySource(loadedOrder.delivery_source ?? 'GrabFood');
      setDiscountType(loadedOrder.discount_type);
      setDiscountValue(loadedOrder.discount_value);
      setNotes(loadedOrder.notes);
      setSelectedPromoId(loadedOrder.promotion_id);
      setPointsToRedeem(loadedOrder.points_redeemed || 0);
      if (loadedOrder.customer_id) {
        api
          .getCustomer(loadedOrder.customer_id)
          .then((cd) => {
            setAttachedCustomer(cd);
            setPhoneQuery(cd.phone);
          })
          .catch(() => {
            setAttachedCustomer(null);
          });
      } else {
        setAttachedCustomer(null);
        setPhoneQuery('');
      }
    }
  }, [loadedOrder]);

  const invalidatePosQueries = () => {
    void queryClient.invalidateQueries({ queryKey: ['tables'] });
    void queryClient.invalidateQueries({ queryKey: ['orders'] });
    void queryClient.invalidateQueries({ queryKey: ['cash-ledger'] });
    void queryClient.invalidateQueries({ queryKey: ['sales-summary'] });
    void queryClient.invalidateQueries({ queryKey: ['overview'] });
    void queryClient.invalidateQueries({ queryKey: ['current-shift'] });
    void queryClient.invalidateQueries({ queryKey: ['kds-queue'] });
    void queryClient.invalidateQueries({ queryKey: ['customers'] });
    void queryClient.invalidateQueries({ queryKey: ['promotions'] });
  };

  const resetCart = () => {
    setActiveOrderId(null);
    setDraftLines([]);
    setDiscountType('none');
    setDiscountValue(0);
    setNotes('');
    setChannel('take_away');
    setTableId('');
    setPaymentError(null);
    setPhoneQuery('');
    setAttachedCustomer(null);
    setLookupMsg(null);
    setQuickAddOpen(false);
    setQuickAddName('');
    setVoucherInput('');
    setAppliedVoucherCode('');
    setSelectedPromoId(null);
    setPointsToRedeem(0);
    setSearchParams({});
  };

  const filteredProducts = useMemo(() => {
    if (!menu) return [];
    const needle = searchTerm.trim().toLowerCase();
    return menu.products.filter((p) => {
      if (selectedCategoryId !== 'all' && p.category_id !== selectedCategoryId) {
        return false;
      }
      if (!needle) return true;
      return (
        p.name.toLowerCase().includes(needle) ||
        p.sku.toLowerCase().includes(needle) ||
        p.description.toLowerCase().includes(needle)
      );
    });
  }, [menu, selectedCategoryId, searchTerm]);

  const addItemMutation = useMutation({
    mutationFn: ({ orderId, items }: { orderId: string; items: OrderItemInput[] }) =>
      api.addOrderItems(orderId, items),
    onSuccess: (updated) => {
      queryClient.setQueryData(['order', updated.id], updated);
      invalidatePosQueries();
    },
    onError: (err) => {
      setFeedback({
        kind: 'error',
        text: err instanceof Error ? err.message : 'Không thể thêm món.',
      });
    },
  });

  const updateItemMutation = useMutation({
    mutationFn: ({ orderId, itemId, quantity }: { orderId: string; itemId: string; quantity: number }) =>
      api.updateOrderItem(orderId, itemId, { quantity }),
    onSuccess: (updated) => {
      queryClient.setQueryData(['order', updated.id], updated);
      invalidatePosQueries();
    },
  });

  const deleteItemMutation = useMutation({
    mutationFn: ({ orderId, itemId }: { orderId: string; itemId: string }) =>
      api.deleteOrderItem(orderId, itemId),
    onSuccess: (updated) => {
      queryClient.setQueryData(['order', updated.id], updated);
      invalidatePosQueries();
    },
  });

  const saveDraftMutation = useMutation({
    mutationFn: async () => {
      if (activeOrderId && loadedOrder) {
        return api.updateOrder(activeOrderId, {
          channel,
          delivery_source: channel === 'delivery' ? deliverySource : null,
          table_id: channel === 'dine_in' ? tableId || null : null,
          clear_table: channel !== 'dine_in' || !tableId,
          discount_type: discountType,
          discount_value: discountValue,
          notes,
          customer_id: attachedCustomer?.id ?? null,
          clear_customer: !attachedCustomer,
          promotion_id: selectedPromoId ?? null,
          clear_promotion: !selectedPromoId,
          points_to_redeem: attachedCustomer ? pointsToRedeem : 0,
        });
      }
      return api.createOrder({
        channel,
        delivery_source: channel === 'delivery' ? deliverySource : null,
        table_id: channel === 'dine_in' ? tableId || null : null,
        discount_type: discountType,
        discount_value: discountValue,
        notes,
        items: draftLines.map((l) => ({
          product_id: l.productId,
          variant_id: l.variantId,
          quantity: l.quantity,
          modifier_option_ids: l.modifierOptionIds,
          notes: l.notes,
        })),
        payments: [],
        customer_id: attachedCustomer?.id ?? null,
        promotion_id: selectedPromoId ?? null,
        points_to_redeem: attachedCustomer ? pointsToRedeem : 0,
      });
    },
    onSuccess: (saved) => {
      setActiveOrderId(saved.id);
      setDraftLines([]);
      queryClient.setQueryData(['order', saved.id], saved);
      invalidatePosQueries();
      setFeedback({
        kind: 'success',
        text: `Đã lưu đơn ${saved.invoice_number}${saved.table_name ? ` (${saved.table_name})` : ''}.`,
      });
    },
    onError: (err) => {
      setFeedback({
        kind: 'error',
        text: err instanceof Error ? err.message : 'Lưu đơn thất bại.',
      });
    },
  });

  const payMutation = useMutation({
    mutationFn: async (payments: PaymentInput[]) => {
      if (activeOrderId && loadedOrder) {
        return api.payOrder(activeOrderId, {
          payments,
          discount_type: discountType,
          discount_value: discountValue,
          notes,
          customer_id: attachedCustomer?.id ?? null,
          clear_customer: !attachedCustomer,
          promotion_id: selectedPromoId ?? null,
          clear_promotion: !selectedPromoId,
          points_to_redeem: attachedCustomer ? pointsToRedeem : 0,
        });
      }
      return api.createOrder({
        channel,
        delivery_source: channel === 'delivery' ? deliverySource : null,
        table_id: channel === 'dine_in' ? tableId || null : null,
        discount_type: discountType,
        discount_value: discountValue,
        notes,
        items: draftLines.map((l) => ({
          product_id: l.productId,
          variant_id: l.variantId,
          quantity: l.quantity,
          modifier_option_ids: l.modifierOptionIds,
          notes: l.notes,
        })),
        payments,
        customer_id: attachedCustomer?.id ?? null,
        promotion_id: selectedPromoId ?? null,
        points_to_redeem: attachedCustomer ? pointsToRedeem : 0,
      });
    },
    onSuccess: (paid) => {
      setPaymentModalOpen(false);
      setPaymentError(null);
      setCompletedOrder(paid);
      invalidatePosQueries();
      resetCart();
    },
    onError: (err) => {
      setPaymentError(err instanceof Error ? err.message : 'Thanh toán thất bại.');
    },
  });

  const handleAddConfiguredItem = (sel: ConfiguredCartSelection) => {
    setFeedback(null);
    if (activeOrderId && loadedOrder?.status === 'open') {
      addItemMutation.mutate({
        orderId: activeOrderId,
        items: [
          {
            product_id: sel.product.id,
            variant_id: sel.variantId,
            quantity: sel.quantity,
            modifier_option_ids: sel.modifierOptionIds,
            notes: sel.notes,
          },
        ],
      });
      return;
    }

    const key = [
      sel.product.id,
      sel.variantId ?? '',
      [...sel.modifierOptionIds].sort().join(','),
      sel.notes,
    ].join('|');

    setDraftLines((prev) => {
      const idx = prev.findIndex(
        (l) =>
          [
            l.productId,
            l.variantId ?? '',
            [...l.modifierOptionIds].sort().join(','),
            l.notes,
          ].join('|') === key,
      );
      if (idx >= 0) {
        const copy = [...prev];
        copy[idx] = { ...copy[idx], quantity: copy[idx].quantity + sel.quantity };
        return copy;
      }
      return [
        ...prev,
        {
          localId: `${Date.now()}-${Math.random().toString(36).slice(2, 7)}`,
          productId: sel.product.id,
          productName: sel.product.name,
          variantId: sel.variantId,
          variantName: sel.variantName,
          modifierOptionIds: sel.modifierOptionIds,
          modifierNames: sel.modifierNames,
          unitPrice: sel.unitPrice,
          quantity: sel.quantity,
          notes: sel.notes,
        },
      ];
    });
  };

  const vatPercent = loadedOrder?.vat_percent ?? store?.vat_percent ?? 0;
  const isEditingServerOrder = Boolean(activeOrderId && loadedOrder?.status === 'open');

  const subtotal = isEditingServerOrder
    ? (loadedOrder?.subtotal ?? 0)
    : draftLines.reduce((sum, l) => sum + l.unitPrice * l.quantity, 0);

  const itemCount = isEditingServerOrder
    ? (loadedOrder?.items.reduce((s, i) => s + i.quantity, 0) ?? 0)
    : draftLines.reduce((s, l) => s + l.quantity, 0);

  const evalItems = useMemo(() => {
    if (isEditingServerOrder && loadedOrder) {
      return loadedOrder.items
        .filter((i) => i.product_id)
        .map((i) => ({ product_id: i.product_id!, quantity: i.quantity }));
    }
    return draftLines.map((l) => ({ product_id: l.productId, quantity: l.quantity }));
  }, [isEditingServerOrder, loadedOrder, draftLines]);

  const evalItemsKey = useMemo(
    () =>
      evalItems
        .map((i) => `${i.product_id}:${i.quantity}`)
        .sort()
        .join('|'),
    [evalItems],
  );

  const { data: promoEval } = useQuery({
    queryKey: ['promo-eval', subtotal, evalItemsKey, appliedVoucherCode],
    queryFn: () =>
      api.evaluatePromotions({
        items: evalItems,
        subtotal,
        code: appliedVoucherCode || undefined,
      }),
    enabled: subtotal > 0,
    staleTime: 10_000,
  });

  const eligiblePromos: EvaluatedPromotion[] = subtotal > 0 ? (promoEval?.eligible ?? []) : [];
  const selectedEvalPromo = eligiblePromos.find((ep) => ep.promotion.id === selectedPromoId) ?? null;
  const promoDiscountAmount = selectedEvalPromo
    ? selectedEvalPromo.discount_amount
    : isEditingServerOrder && loadedOrder?.promotion_id === selectedPromoId && selectedPromoId
      ? loadedOrder.promotion_discount_amount
      : 0;

  const redeemRate = store?.loyalty_redeem_vnd_per_point ?? 1000;
  const earnRate = store?.loyalty_earn_vnd_per_point ?? 10000;
  const effectivePoints = attachedCustomer
    ? Math.max(0, Math.min(attachedCustomer.points_balance, Math.floor(pointsToRedeem || 0)))
    : 0;
  const pointsDiscountAmount = effectivePoints * redeemRate;

  const { discountAmount, vatAmount, totalAmount } = computeTotals(
    subtotal,
    discountType,
    discountValue,
    promoDiscountAmount,
    pointsDiscountAmount,
    vatPercent,
  );
  const expectedEarnPoints =
    attachedCustomer && earnRate > 0 && totalAmount > 0 ? Math.floor(totalAmount / earnRate) : 0;

  const handleLookupCustomer = async () => {
    const trimmed = phoneQuery.trim();
    if (!trimmed) return;
    setLookupBusy(true);
    setLookupMsg(null);
    setQuickAddOpen(false);
    try {
      const res = await api.lookupCustomer(trimmed);
      if (res.customer) {
        if (!res.customer.is_active) {
          setLookupMsg('Tài khoản khách hàng này đang bị tạm khóa.');
          setAttachedCustomer(null);
        } else {
          setAttachedCustomer(res.customer);
          setPointsToRedeem(0);
          setLookupMsg(null);
        }
      } else {
        setAttachedCustomer(null);
        setLookupMsg('Chưa tìm thấy SĐT này — bạn có thể thêm nhanh bên dưới.');
        setQuickAddOpen(true);
      }
    } catch (err) {
      setLookupMsg(err instanceof Error ? err.message : 'Lỗi tìm khách hàng.');
    } finally {
      setLookupBusy(false);
    }
  };

  const quickCreateCustomerMut = useMutation({
    mutationFn: () =>
      api.createCustomer({ phone: phoneQuery.trim(), full_name: quickAddName.trim() }),
    onSuccess: (created) => {
      setAttachedCustomer(created);
      setPhoneQuery(created.phone);
      setQuickAddOpen(false);
      setQuickAddName('');
      setLookupMsg(null);
      setPointsToRedeem(0);
      void queryClient.invalidateQueries({ queryKey: ['customers'] });
    },
    onError: (err) => {
      setLookupMsg(err instanceof Error ? err.message : 'Không thể tạo khách hàng.');
    },
  });

  const handleApplyVoucher = () => {
    const cleaned = voucherInput.trim().toUpperCase().replace(/\s+/g, '');
    setAppliedVoucherCode(cleaned);
    if (!cleaned && selectedEvalPromo?.promotion.promo_type === 'voucher') {
      setSelectedPromoId(null);
    }
  };

  useEffect(() => {
    if (appliedVoucherCode && promoEval?.eligible) {
      const match = promoEval.eligible.find(
        (ep) => ep.promotion.promo_type === 'voucher' && ep.promotion.code === appliedVoucherCode,
      );
      if (match) {
        setSelectedPromoId(match.promotion.id);
      }
    }
  }, [appliedVoucherCode, promoEval]);

  const maxUsefulPoints = useMemo(() => {
    if (!attachedCustomer || redeemRate <= 0) return 0;
    const afterManualAndPromo = Math.max(0, subtotal - discountAmount - promoDiscountAmount);
    return Math.min(attachedCustomer.points_balance, Math.floor(afterManualAndPromo / redeemRate));
  }, [attachedCustomer, redeemRate, subtotal, discountAmount, promoDiscountAmount]);

  const canCheckout = itemCount > 0;
  const invoiceLabel = loadedOrder?.invoice_number ?? 'HD-MOI';

  const handleOpenPayment = () => {
    setPaymentError(null);
    setFeedback(null);
    if (!canCheckout) return;
    setPaymentModalOpen(true);
  };

  return (
    <div className="space-y-4">
      {/* Shift Status Banner + QR Order Queue Trigger */}
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="min-w-0 flex-1">
          {currentShift && !currentShift.active_shift ? (
            <div className="flex flex-wrap items-center justify-between gap-3 rounded-2xl border border-amber-300 bg-amber-50 px-4 py-3 text-xs text-amber-900 shadow-xs">
              <span className="flex items-center gap-2 font-semibold">
                <AlertTriangle className="h-4 w-4 shrink-0 text-amber-600" />
                Chưa mở ca làm việc! Giao dịch thu/hoàn tiền vẫn hoạt động nhưng chưa gắn vào két ca để đối soát Z-Report.
              </span>
              <Link
                to="/shifts"
                className="inline-flex shrink-0 items-center gap-1.5 rounded-xl bg-amber-600 px-3.5 py-1.5 text-xs font-bold text-white transition hover:bg-amber-700"
              >
                <Clock className="h-3.5 w-3.5" />
                Mở ca ngay
              </Link>
            </div>
          ) : currentShift?.active_shift ? (
            <div className="flex flex-wrap items-center justify-between gap-3 rounded-2xl border border-emerald-200 bg-emerald-50/70 px-4 py-2.5 text-xs text-emerald-900">
              <span className="flex flex-wrap items-center gap-2 font-medium tabular-nums">
                <Clock className="h-3.5 w-3.5 text-emerald-600" />
                <span>
                  Ca đang mở: <strong>{currentShift.active_shift.shift_code}</strong>
                </span>
                <span className="text-emerald-400">•</span>
                <span>
                  Tiền mặt lý thuyết: <strong>{formatVnd(currentShift.active_shift.expected_cash)}</strong>
                </span>
              </span>
              <Link
                to="/shifts"
                className="font-bold text-emerald-800 hover:underline"
              >
                Quản lý ca &amp; Đóng ca →
              </Link>
            </div>
          ) : null}
        </div>

        <button
          type="button"
          onClick={() => {
            setQrTab('pending');
            setQrDrawerOpen(true);
            void queryClient.invalidateQueries({ queryKey: ['qr-orders'] });
          }}
          className={`inline-flex shrink-0 items-center gap-2 rounded-2xl px-4 py-2.5 text-xs font-extrabold shadow-xs transition ${
            pendingQrOrders.length > 0
              ? 'bg-roast-600 text-white ring-2 ring-roast-300 hover:bg-roast-700'
              : 'border border-cream-300 bg-white text-espresso-800 hover:bg-cream-50'
          }`}
        >
          <QrCode className="h-4 w-4" />
          Yêu cầu QR
          {pendingQrOrders.length > 0 && (
            <span className="flex h-5 min-w-5 animate-pulse items-center justify-center rounded-full bg-white px-1.5 text-[11px] font-extrabold text-roast-700 tabular-nums">
              {pendingQrOrders.length}
            </span>
          )}
        </button>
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

      <div className="grid grid-cols-1 gap-5 xl:grid-cols-12">
        {/* LEFT: Menu Catalog */}
        <div className="space-y-4 xl:col-span-7 2xl:col-span-8">
          {/* Search + Categories */}
          <div className="rounded-2xl border border-cream-200 bg-white p-4 shadow-xs">
            <div className="relative">
              <Search className="pointer-events-none absolute top-1/2 left-3.5 h-4 w-4 -translate-y-1/2 text-espresso-400" />
              <input
                type="text"
                value={searchTerm}
                onChange={(e) => setSearchTerm(e.target.value)}
                placeholder="Tìm nhanh món uống, mã SKU (VD: Cà phê sữa, CF02, Trà đào)…"
                className="w-full rounded-xl border border-cream-200 bg-cream-50/70 py-2.5 pr-9 pl-10 text-sm text-espresso-900 outline-none transition focus:border-roast-500 focus:bg-white"
              />
              {searchTerm && (
                <button
                  type="button"
                  onClick={() => setSearchTerm('')}
                  className="absolute top-1/2 right-3 -translate-y-1/2 text-espresso-400 hover:text-espresso-700"
                >
                  <X className="h-4 w-4" />
                </button>
              )}
            </div>

            <div className="mt-3 flex gap-2 overflow-x-auto pb-1">
              <button
                type="button"
                onClick={() => setSelectedCategoryId('all')}
                className={`shrink-0 rounded-xl px-4 py-2 text-xs font-bold transition ${
                  selectedCategoryId === 'all'
                    ? 'bg-espresso-900 text-cream-50 shadow-xs'
                    : 'bg-cream-100 text-espresso-700 hover:bg-cream-200'
                }`}
              >
                Tất cả ({menu?.products.length ?? 0})
              </button>
              {menu?.categories.map((cat) => {
                const count = menu.products.filter((p) => p.category_id === cat.id).length;
                return (
                  <button
                    key={cat.id}
                    type="button"
                    onClick={() => setSelectedCategoryId(cat.id)}
                    className={`shrink-0 rounded-xl px-4 py-2 text-xs font-bold transition ${
                      selectedCategoryId === cat.id
                        ? 'bg-roast-600 text-white shadow-xs'
                        : 'bg-cream-100 text-espresso-700 hover:bg-cream-200'
                    }`}
                  >
                    {cat.name} ({count})
                  </button>
                );
              })}
            </div>
          </div>

          {/* Product Grid */}
          {menuLoading ? (
            <div className="flex items-center justify-center rounded-2xl border border-cream-200 bg-white py-20 text-sm text-espresso-500">
              <Loader2 className="mr-2 h-5 w-5 animate-spin text-roast-600" />
              Đang tải thực đơn…
            </div>
          ) : filteredProducts.length === 0 ? (
            <div className="rounded-2xl border border-dashed border-cream-300 bg-white py-16 text-center text-sm text-espresso-500">
              Không tìm thấy món phù hợp.
            </div>
          ) : (
            <div className="grid grid-cols-2 gap-3 sm:grid-cols-3 md:grid-cols-4">
              {filteredProducts.map((p) => {
                const isOut = p.status === 'out_of_stock';
                return (
                  <button
                    key={p.id}
                    type="button"
                    disabled={isOut}
                    onClick={() => setSelectedProduct(p)}
                    className={`group flex flex-col justify-between rounded-2xl border p-3.5 text-left transition active:scale-[0.98] ${
                      isOut
                        ? 'border-cream-200 bg-cream-100/70 opacity-65'
                        : 'border-cream-200 bg-white shadow-xs hover:border-roast-400 hover:shadow-md'
                    }`}
                  >
                    <div>
                      <div className="mb-2.5 flex items-center justify-between gap-2">
                        <div
                          className={`flex h-10 w-10 items-center justify-center rounded-xl ${
                            isOut
                              ? 'bg-cream-200 text-espresso-400'
                              : 'bg-roast-50 text-roast-600 group-hover:bg-roast-600 group-hover:text-white'
                          } transition`}
                        >
                          <Coffee className="h-5 w-5" />
                        </div>
                        {isOut ? (
                          <span className="rounded-full bg-amber-100 px-2 py-0.5 text-[10px] font-bold text-amber-800">
                            Tạm hết
                          </span>
                        ) : (
                          <span className="text-[10px] font-semibold text-espresso-400">
                            {p.sku}
                          </span>
                        )}
                      </div>
                      <p className="line-clamp-2 text-sm font-bold leading-snug text-espresso-950">
                        {p.name}
                      </p>
                      <p className="mt-0.5 truncate text-[11px] text-espresso-500">
                        {p.category_name}
                        {p.variants.length > 0 ? ` · ${p.variants.length} size` : ''}
                      </p>
                    </div>

                    <div className="mt-3 flex items-center justify-between border-t border-cream-100 pt-2">
                      <span className="text-sm font-extrabold text-roast-700 tabular-nums">
                        {formatVnd(p.base_price)}
                      </span>
                      {!isOut && (
                        <span className="flex h-6 w-6 items-center justify-center rounded-lg bg-cream-100 text-espresso-700 group-hover:bg-espresso-900 group-hover:text-cream-50">
                          <Plus className="h-3.5 w-3.5" />
                        </span>
                      )}
                    </div>
                  </button>
                );
              })}
            </div>
          )}
        </div>

        {/* RIGHT: Cart Panel */}
        <div className="xl:col-span-5 2xl:col-span-4">
          <div className="sticky top-20 flex flex-col overflow-hidden rounded-3xl border border-cream-200 bg-white shadow-sm">
            {/* Cart Header */}
            <div className="flex items-center justify-between border-b border-cream-200 bg-espresso-900 px-5 py-3.5 text-cream-50">
              <div className="flex items-center gap-2.5">
                <ShoppingBag className="h-5 w-5 text-roast-400" />
                <div>
                  <p className="text-sm font-bold">
                    {isEditingServerOrder
                      ? loadedOrder?.invoice_number
                      : 'Đơn hàng mới'}
                  </p>
                  <p className="text-[11px] text-espresso-300">
                    {itemCount} món · {CHANNEL_META[channel].label}
                    {loadedOrder?.table_name ? ` · ${loadedOrder.table_name}` : ''}
                  </p>
                </div>
              </div>
              <div className="flex items-center gap-1.5">
                {isEditingServerOrder && (
                  <button
                    type="button"
                    onClick={() => void refetchLoadedOrder()}
                    className="rounded-lg bg-espresso-800 p-1.5 text-espresso-200 hover:bg-espresso-700"
                    title="Tải lại đơn"
                  >
                    <RefreshCw className="h-3.5 w-3.5" />
                  </button>
                )}
                {(activeOrderId || draftLines.length > 0) && (
                  <button
                    type="button"
                    onClick={resetCart}
                    className="rounded-lg bg-espresso-800 px-2.5 py-1.5 text-[11px] font-semibold text-cream-100 hover:bg-espresso-700"
                  >
                    Đơn mới
                  </button>
                )}
              </div>
            </div>

            {/* Channel & Table Selector */}
            <div className="space-y-3 border-b border-cream-200 bg-cream-50/70 p-4">
              <div className="grid grid-cols-3 gap-1.5 rounded-xl bg-cream-200/70 p-1">
                {(['dine_in', 'take_away', 'delivery'] as OrderChannel[]).map((ch) => (
                  <button
                    key={ch}
                    type="button"
                    onClick={() => {
                      setChannel(ch);
                      if (ch !== 'dine_in') setTableId('');
                    }}
                    className={`rounded-lg py-2 text-xs font-bold transition ${
                      channel === ch
                        ? 'bg-white text-espresso-950 shadow-xs'
                        : 'text-espresso-600 hover:text-espresso-900'
                    }`}
                  >
                    {CHANNEL_META[ch].label}
                  </button>
                ))}
              </div>

              {channel === 'dine_in' && (
                <select
                  value={tableId}
                  onChange={(e) => {
                    const nextTid = e.target.value;
                    setTableId(nextTid);
                    if (!activeOrderId) {
                      const found = tables.find((t) => t.id === nextTid);
                      if (found?.active_order_id) {
                        setActiveOrderId(found.active_order_id);
                      }
                    }
                  }}
                  className="w-full rounded-xl border border-cream-300 bg-white px-3 py-2 text-xs font-semibold text-espresso-900 outline-none focus:border-roast-500"
                >
                  <option value="">-- Chọn bàn phục vụ --</option>
                  {tables.map((t) => (
                    <option key={t.id} value={t.id}>
                      {t.zone_name} · {t.name} ({t.capacity} ghế)
                      {t.status === 'occupied' ? ' — Đang phục vụ' : ''}
                    </option>
                  ))}
                </select>
              )}

              {channel === 'delivery' && (
                <select
                  value={deliverySource}
                  onChange={(e) => setDeliverySource(e.target.value)}
                  className="w-full rounded-xl border border-cream-300 bg-white px-3 py-2 text-xs font-semibold text-espresso-900 outline-none focus:border-roast-500"
                >
                  {DELIVERY_SOURCES.map((src) => (
                    <option key={src} value={src}>
                      Nguồn giao: {src}
                    </option>
                  ))}
                </select>
              )}
            </div>

            {/* Items List */}
            <div className="max-h-[340px] min-h-[160px] flex-1 space-y-2 overflow-y-auto p-4">
              {isEditingServerOrder ? (
                loadedOrder!.items.length === 0 ? (
                  <p className="py-10 text-center text-xs text-espresso-400">
                    Đơn chưa có món. Chạm vào món bên trái để thêm.
                  </p>
                ) : (
                  loadedOrder!.items.map((item) => (
                    <div
                      key={item.id}
                      className="rounded-2xl border border-cream-200 bg-cream-50/40 p-3"
                    >
                      <div className="flex items-start justify-between gap-2">
                        <div className="min-w-0">
                          <p className="text-xs font-bold text-espresso-950">
                            {item.product_name_snapshot}
                            {item.variant_name_snapshot
                              ? ` (${item.variant_name_snapshot})`
                              : ''}
                          </p>
                          {item.modifiers.length > 0 && (
                            <p className="mt-0.5 text-[11px] text-espresso-500">
                              + {item.modifiers.map((m) => m.option_name_snapshot).join(', ')}
                            </p>
                          )}
                          {item.notes && (
                            <p className="mt-0.5 text-[11px] italic text-roast-700">
                              {item.notes}
                            </p>
                          )}
                        </div>
                        <span className="shrink-0 text-xs font-bold text-espresso-900 tabular-nums">
                          {formatVnd(item.line_total)}
                        </span>
                      </div>

                      <div className="mt-2 flex items-center justify-between">
                        <span className="text-[11px] text-espresso-500 tabular-nums">
                          {formatVnd(item.unit_price)} / món
                        </span>
                        <div className="flex items-center gap-1.5">
                          <button
                            type="button"
                            onClick={() => {
                              if (item.quantity <= 1) {
                                deleteItemMutation.mutate({
                                  orderId: loadedOrder!.id,
                                  itemId: item.id,
                                });
                              } else {
                                updateItemMutation.mutate({
                                  orderId: loadedOrder!.id,
                                  itemId: item.id,
                                  quantity: item.quantity - 1,
                                });
                              }
                            }}
                            className="flex h-7 w-7 items-center justify-center rounded-lg border border-cream-300 bg-white text-espresso-800 hover:bg-cream-100"
                          >
                            <Minus className="h-3 w-3" />
                          </button>
                          <span className="w-6 text-center text-xs font-bold tabular-nums">
                            {item.quantity}
                          </span>
                          <button
                            type="button"
                            onClick={() =>
                              updateItemMutation.mutate({
                                orderId: loadedOrder!.id,
                                itemId: item.id,
                                quantity: item.quantity + 1,
                              })
                            }
                            className="flex h-7 w-7 items-center justify-center rounded-lg border border-cream-300 bg-white text-espresso-800 hover:bg-cream-100"
                          >
                            <Plus className="h-3 w-3" />
                          </button>
                          <button
                            type="button"
                            onClick={() =>
                              deleteItemMutation.mutate({
                                orderId: loadedOrder!.id,
                                itemId: item.id,
                              })
                            }
                            className="ml-1 flex h-7 w-7 items-center justify-center rounded-lg text-rose-500 hover:bg-rose-50"
                          >
                            <Trash2 className="h-3.5 w-3.5" />
                          </button>
                        </div>
                      </div>
                    </div>
                  ))
                )
              ) : draftLines.length === 0 ? (
                <div className="flex flex-col items-center justify-center py-10 text-center text-xs text-espresso-400">
                  <ShoppingBag className="mb-2 h-8 w-8 opacity-40" />
                  Chạm vào món bên trái để thêm vào giỏ hàng
                </div>
              ) : (
                draftLines.map((line) => (
                  <div
                    key={line.localId}
                    className="rounded-2xl border border-cream-200 bg-cream-50/40 p-3"
                  >
                    <div className="flex items-start justify-between gap-2">
                      <div className="min-w-0">
                        <p className="text-xs font-bold text-espresso-950">
                          {line.productName}
                          {line.variantName ? ` (${line.variantName})` : ''}
                        </p>
                        {line.modifierNames.length > 0 && (
                          <p className="mt-0.5 text-[11px] text-espresso-500">
                            + {line.modifierNames.join(', ')}
                          </p>
                        )}
                        {line.notes && (
                          <p className="mt-0.5 text-[11px] italic text-roast-700">
                            {line.notes}
                          </p>
                        )}
                      </div>
                      <span className="shrink-0 text-xs font-bold text-espresso-900 tabular-nums">
                        {formatVnd(line.unitPrice * line.quantity)}
                      </span>
                    </div>

                    <div className="mt-2 flex items-center justify-between">
                      <span className="text-[11px] text-espresso-500 tabular-nums">
                        {formatVnd(line.unitPrice)} / món
                      </span>
                      <div className="flex items-center gap-1.5">
                        <button
                          type="button"
                          onClick={() =>
                            setDraftLines((prev) =>
                              prev
                                .map((l) =>
                                  l.localId === line.localId
                                    ? { ...l, quantity: l.quantity - 1 }
                                    : l,
                                )
                                .filter((l) => l.quantity > 0),
                            )
                          }
                          className="flex h-7 w-7 items-center justify-center rounded-lg border border-cream-300 bg-white text-espresso-800 hover:bg-cream-100"
                        >
                          <Minus className="h-3 w-3" />
                        </button>
                        <span className="w-6 text-center text-xs font-bold tabular-nums">
                          {line.quantity}
                        </span>
                        <button
                          type="button"
                          onClick={() =>
                            setDraftLines((prev) =>
                              prev.map((l) =>
                                l.localId === line.localId
                                  ? { ...l, quantity: l.quantity + 1 }
                                  : l,
                              ),
                            )
                          }
                          className="flex h-7 w-7 items-center justify-center rounded-lg border border-cream-300 bg-white text-espresso-800 hover:bg-cream-100"
                        >
                          <Plus className="h-3 w-3" />
                        </button>
                        <button
                          type="button"
                          onClick={() =>
                            setDraftLines((prev) =>
                              prev.filter((l) => l.localId !== line.localId),
                            )
                          }
                          className="ml-1 flex h-7 w-7 items-center justify-center rounded-lg text-rose-500 hover:bg-rose-50"
                        >
                          <Trash2 className="h-3.5 w-3.5" />
                        </button>
                      </div>
                    </div>
                  </div>
                ))
              )}
            </div>

            {/* Customer (CRM) + Promotions + Loyalty + Discount + Notes + Totals */}
            <div className="space-y-3 border-t border-cream-200 bg-cream-50/50 p-4">
              {/* Customer Lookup */}
              <div className="rounded-xl border border-cream-200 bg-white p-2.5">
                {attachedCustomer ? (
                  <div className="space-y-2">
                    <div className="flex items-start justify-between gap-2">
                      <div className="min-w-0">
                        <p className="flex items-center gap-1.5 text-xs font-bold text-espresso-950">
                          <UserCheck className="h-3.5 w-3.5 shrink-0 text-emerald-600" />
                          <span className="truncate">{attachedCustomer.full_name}</span>
                        </p>
                        <p className="mt-0.5 flex flex-wrap items-center gap-1.5 text-[11px] text-espresso-600 tabular-nums">
                          <span>{attachedCustomer.phone}</span>
                          <span
                            className={`inline-flex items-center gap-0.5 rounded-full px-1.5 py-0.5 text-[10px] font-bold ${CUSTOMER_TIER_META[attachedCustomer.tier].chipClass}`}
                          >
                            <Award className="h-2.5 w-2.5" />
                            {CUSTOMER_TIER_META[attachedCustomer.tier].label}
                          </span>
                          <span className="font-bold text-roast-700">
                            {attachedCustomer.points_balance} điểm
                          </span>
                        </p>
                      </div>
                      <button
                        type="button"
                        onClick={() => {
                          setAttachedCustomer(null);
                          setPointsToRedeem(0);
                          setPhoneQuery('');
                        }}
                        className="rounded-lg px-2 py-1 text-[10px] font-bold text-rose-600 hover:bg-rose-50"
                      >
                        Bỏ
                      </button>
                    </div>

                    {attachedCustomer.points_balance > 0 && redeemRate > 0 && (
                      <div className="flex items-center gap-2 border-t border-cream-100 pt-2 text-[11px]">
                        <Sparkles className="h-3.5 w-3.5 shrink-0 text-amber-600" />
                        <span className="text-espresso-700">Đổi điểm:</span>
                        <input
                          type="number"
                          min={0}
                          max={attachedCustomer.points_balance}
                          value={pointsToRedeem || ''}
                          onChange={(e) =>
                            setPointsToRedeem(
                              Math.max(
                                0,
                                Math.min(
                                  attachedCustomer.points_balance,
                                  Number.parseInt(e.target.value || '0', 10),
                                ),
                              ),
                            )
                          }
                          placeholder="0"
                          className="w-16 rounded-lg border border-cream-300 px-2 py-1 text-xs font-bold tabular-nums outline-none"
                        />
                        <button
                          type="button"
                          onClick={() => setPointsToRedeem(maxUsefulPoints)}
                          className="rounded-lg bg-amber-100 px-2 py-1 text-[10px] font-bold text-amber-900 hover:bg-amber-200"
                        >
                          Tối đa ({maxUsefulPoints})
                        </button>
                        {pointsDiscountAmount > 0 && (
                          <span className="ml-auto font-bold text-emerald-700 tabular-nums">
                            -{formatVnd(pointsDiscountAmount)}
                          </span>
                        )}
                      </div>
                    )}
                  </div>
                ) : (
                  <div className="space-y-2">
                    <div className="flex gap-1.5">
                      <input
                        type="text"
                        value={phoneQuery}
                        onChange={(e) => {
                          setPhoneQuery(e.target.value);
                          setLookupMsg(null);
                        }}
                        onKeyDown={(e) => {
                          if (e.key === 'Enter') {
                            e.preventDefault();
                            void handleLookupCustomer();
                          }
                        }}
                        placeholder="SĐT khách hàng (tích/đổi điểm)…"
                        className="flex-1 rounded-lg border border-cream-300 px-2.5 py-1.5 text-xs outline-none focus:border-roast-500"
                      />
                      <button
                        type="button"
                        disabled={lookupBusy || !phoneQuery.trim()}
                        onClick={() => void handleLookupCustomer()}
                        className="rounded-lg bg-espresso-900 px-2.5 py-1.5 text-[11px] font-bold text-cream-50 disabled:opacity-50"
                      >
                        {lookupBusy ? '…' : 'Tìm'}
                      </button>
                    </div>
                    {lookupMsg && (
                      <p className="text-[10.5px] font-medium text-amber-800">{lookupMsg}</p>
                    )}
                    {quickAddOpen && (
                      <div className="flex gap-1.5 border-t border-cream-100 pt-2">
                        <input
                          type="text"
                          value={quickAddName}
                          onChange={(e) => setQuickAddName(e.target.value)}
                          placeholder="Họ tên khách mới…"
                          className="flex-1 rounded-lg border border-emerald-300 px-2.5 py-1 text-xs outline-none"
                        />
                        <button
                          type="button"
                          disabled={!quickAddName.trim() || quickCreateCustomerMut.isPending}
                          onClick={() => quickCreateCustomerMut.mutate()}
                          className="inline-flex items-center gap-1 rounded-lg bg-emerald-700 px-2.5 py-1 text-[11px] font-bold text-white disabled:opacity-50"
                        >
                          <UserPlus className="h-3 w-3" />
                          Thêm
                        </button>
                      </div>
                    )}
                  </div>
                )}
              </div>

              {/* Promotions (Voucher / Happy Hour / Combo) */}
              <div className="space-y-1.5 rounded-xl border border-cream-200 bg-white p-2.5">
                <div className="flex items-center gap-1.5">
                  <Tag className="h-3.5 w-3.5 shrink-0 text-roast-600" />
                  <input
                    type="text"
                    value={voucherInput}
                    onChange={(e) => setVoucherInput(e.target.value.toUpperCase())}
                    onKeyDown={(e) => {
                      if (e.key === 'Enter') {
                        e.preventDefault();
                        handleApplyVoucher();
                      }
                    }}
                    placeholder="Nhập mã Voucher (VD: CHAOBAN15)"
                    className="flex-1 rounded-lg border border-cream-300 px-2 py-1 font-mono text-[11px] font-bold uppercase outline-none focus:border-roast-500"
                  />
                  <button
                    type="button"
                    onClick={handleApplyVoucher}
                    className="rounded-lg bg-roast-600 px-2.5 py-1 text-[11px] font-bold text-white hover:bg-roast-700"
                  >
                    Áp dụng
                  </button>
                </div>
                {appliedVoucherCode && promoEval?.code_error && (
                  <p className="text-[10.5px] font-medium text-rose-600">{promoEval.code_error}</p>
                )}
                {eligiblePromos.length > 0 && (
                  <div className="flex flex-wrap gap-1 pt-0.5">
                    {eligiblePromos.map((ep) => {
                      const active = selectedPromoId === ep.promotion.id;
                      return (
                        <button
                          key={ep.promotion.id}
                          type="button"
                          onClick={() =>
                            setSelectedPromoId(active ? null : ep.promotion.id)
                          }
                          className={`rounded-lg px-2 py-1 text-[10.5px] font-bold tabular-nums transition ${
                            active
                              ? 'bg-emerald-700 text-white shadow-xs'
                              : `${PROMO_TYPE_META[ep.promotion.promo_type].badgeClass} hover:opacity-80`
                          }`}
                        >
                          {ep.promotion.code ?? ep.promotion.name}: -{formatVnd(ep.discount_amount)}
                        </button>
                      );
                    })}
                  </div>
                )}
              </div>

              <div className="grid grid-cols-12 gap-2">
                <select
                  value={discountType}
                  onChange={(e) => {
                    const next = e.target.value as DiscountType;
                    setDiscountType(next);
                    if (next === 'none') setDiscountValue(0);
                  }}
                  className="col-span-5 rounded-xl border border-cream-300 bg-white px-2.5 py-2 text-xs font-semibold text-espresso-900 outline-none"
                >
                  <option value="none">Giảm tay: 0</option>
                  <option value="percent">Giảm tay (%)</option>
                  <option value="fixed">Giảm tay (₫)</option>
                </select>
                <input
                  type="number"
                  min={0}
                  max={discountType === 'percent' ? 100 : undefined}
                  disabled={discountType === 'none'}
                  value={discountType === 'none' ? '' : discountValue}
                  onChange={(e) => setDiscountValue(Math.max(0, Number(e.target.value) || 0))}
                  placeholder={discountType === 'percent' ? '0–100%' : 'Số tiền'}
                  className="col-span-7 rounded-xl border border-cream-300 bg-white px-3 py-2 text-xs font-bold text-espresso-900 tabular-nums outline-none disabled:bg-cream-100"
                />
              </div>

              <input
                type="text"
                value={notes}
                onChange={(e) => setNotes(e.target.value)}
                placeholder="Ghi chú đơn hàng…"
                className="w-full rounded-xl border border-cream-300 bg-white px-3 py-2 text-xs text-espresso-900 outline-none focus:border-roast-500"
              />

              <div className="space-y-1 text-xs tabular-nums">
                <div className="flex justify-between text-espresso-600">
                  <span>Tạm tính</span>
                  <span>{formatVnd(subtotal)}</span>
                </div>
                {discountAmount > 0 && (
                  <div className="flex justify-between text-emerald-700">
                    <span>Giảm giá tay</span>
                    <span>-{formatVnd(discountAmount)}</span>
                  </div>
                )}
                {promoDiscountAmount > 0 && (
                  <div className="flex justify-between text-emerald-700">
                    <span>
                      KM ({selectedEvalPromo?.promotion.code ?? selectedEvalPromo?.promotion.name ?? 'Khuyến mãi'})
                    </span>
                    <span>-{formatVnd(promoDiscountAmount)}</span>
                  </div>
                )}
                {pointsDiscountAmount > 0 && (
                  <div className="flex justify-between text-sky-700">
                    <span>Đổi {effectivePoints} điểm</span>
                    <span>-{formatVnd(pointsDiscountAmount)}</span>
                  </div>
                )}
                {vatPercent > 0 && (
                  <div className="flex justify-between text-espresso-600">
                    <span>VAT ({vatPercent}%)</span>
                    <span>{formatVnd(vatAmount)}</span>
                  </div>
                )}
                <div className="flex justify-between border-t border-cream-200 pt-2 text-base font-extrabold text-espresso-950">
                  <span>Tổng cộng</span>
                  <span className="text-roast-700">{formatVnd(totalAmount)}</span>
                </div>
                {attachedCustomer && expectedEarnPoints > 0 && (
                  <p className="text-right text-[10.5px] font-semibold text-emerald-700">
                    Dự kiến tích +{expectedEarnPoints} điểm sau thanh toán
                  </p>
                )}
              </div>

              <div className="grid grid-cols-2 gap-2.5 pt-1">
                <button
                  type="button"
                  disabled={!canCheckout || saveDraftMutation.isPending}
                  onClick={() => saveDraftMutation.mutate()}
                  className="inline-flex items-center justify-center gap-1.5 rounded-2xl border border-espresso-900 bg-white px-3 py-3.5 text-xs font-bold text-espresso-900 transition hover:bg-cream-100 disabled:opacity-50"
                >
                  {saveDraftMutation.isPending ? (
                    <Loader2 className="h-4 w-4 animate-spin" />
                  ) : (
                    <Save className="h-4 w-4" />
                  )}
                  {isEditingServerOrder ? 'Cập nhật đơn' : 'Lưu tạm'}
                </button>
                <button
                  type="button"
                  disabled={!canCheckout}
                  onClick={handleOpenPayment}
                  className="inline-flex items-center justify-center gap-1.5 rounded-2xl bg-roast-600 px-3 py-3.5 text-xs font-bold text-white shadow-md shadow-roast-900/15 transition hover:bg-roast-700 disabled:opacity-50"
                >
                  <CreditCard className="h-4 w-4" />
                  Thanh toán
                </button>
              </div>
            </div>
          </div>
        </div>
      </div>

      {/* Item Modifier Modal */}
      <PosItemModal
        product={selectedProduct}
        modifierGroups={menu?.modifier_groups ?? []}
        onClose={() => setSelectedProduct(null)}
        onConfirm={handleAddConfiguredItem}
      />

      {/* Payment Modal */}
      {store && (
        <PaymentModal
          open={paymentModalOpen}
          totalAmount={totalAmount}
          invoiceLabel={invoiceLabel}
          store={store}
          submitting={payMutation.isPending}
          error={paymentError}
          onClose={() => setPaymentModalOpen(false)}
          onSubmit={(payments) => payMutation.mutate(payments)}
        />
      )}

      {/* Completed Order Receipt Modal */}
      {completedOrder && store && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-4 backdrop-blur-xs">
          <div className="flex max-h-[92vh] w-full max-w-md flex-col overflow-hidden rounded-3xl bg-cream-50 shadow-2xl">
            <div className="flex items-center justify-between border-b border-cream-200 bg-emerald-700 px-5 py-3.5 text-white">
              <div className="flex items-center gap-2">
                <CheckCircle2 className="h-5 w-5" />
                <div>
                  <p className="text-sm font-bold">Thanh toán thành công!</p>
                  <p className="text-[11px] text-emerald-100">
                    {completedOrder.invoice_number} · {formatVnd(completedOrder.total_amount)}
                  </p>
                </div>
              </div>
              <button
                type="button"
                onClick={() => setCompletedOrder(null)}
                className="rounded-lg p-1.5 hover:bg-emerald-600"
              >
                <X className="h-5 w-5" />
              </button>
            </div>

            <div className="flex-1 overflow-y-auto p-5">
              <ThermalReceipt
                order={completedOrder}
                store={store}
                paperWidth={receiptWidth}
                onChangePaperWidth={setReceiptWidth}
              />
            </div>

            <div className="border-t border-cream-200 bg-white px-5 py-3">
              <button
                type="button"
                onClick={() => setCompletedOrder(null)}
                className="w-full rounded-xl bg-espresso-900 py-2.5 text-sm font-bold text-cream-50 hover:bg-espresso-800"
              >
                Hoàn tất &amp; Bán đơn tiếp
              </button>
            </div>
          </div>
        </div>
      )}

      {/* Phase 6: QR Order Approval Slide-over Drawer */}
      {qrDrawerOpen && (
        <div className="fixed inset-0 z-50 flex justify-end bg-black/45">
          <div className="flex h-full w-full max-w-lg flex-col bg-white shadow-2xl">
            <div className="flex items-center justify-between border-b border-cream-200 bg-espresso-900 px-5 py-4 text-cream-50">
              <div className="flex items-center gap-2.5">
                <QrCode className="h-5 w-5 text-roast-400" />
                <div>
                  <h3 className="text-base font-extrabold">Hàng đợi gọi món QR</h3>
                  <p className="text-[11px] text-espresso-300">
                    Tự động đồng bộ realtime khi khách gửi đơn từ bàn
                  </p>
                </div>
              </div>
              <button
                type="button"
                onClick={() => {
                  setQrDrawerOpen(false);
                  setRejectingId(null);
                  setRejectReason('');
                }}
                className="rounded-xl p-1.5 text-espresso-200 hover:bg-espresso-800"
              >
                <X className="h-5 w-5" />
              </button>
            </div>

            <div className="flex gap-1.5 border-b border-cream-200 bg-cream-50 px-4 py-2.5">
              {(
                [
                  { id: 'pending', label: `Chờ duyệt (${pendingQrOrders.length})` },
                  { id: 'approved', label: 'Đã duyệt' },
                  { id: 'rejected', label: 'Đã từ chối' },
                ] as const
              ).map((tab) => (
                <button
                  key={tab.id}
                  type="button"
                  onClick={() => {
                    setQrTab(tab.id);
                    setRejectingId(null);
                    setRejectReason('');
                  }}
                  className={`rounded-xl px-3 py-1.5 text-xs font-bold transition ${
                    qrTab === tab.id
                      ? 'bg-espresso-900 text-cream-50'
                      : 'bg-white text-espresso-700 ring-1 ring-cream-200 hover:bg-cream-100'
                  }`}
                >
                  {tab.label}
                </button>
              ))}
            </div>

            <div className="flex-1 space-y-3 overflow-y-auto p-4">
              {qrListLoading && qrTab !== 'pending' ? (
                <div className="flex items-center justify-center py-12 text-xs text-espresso-500">
                  <Loader2 className="mr-2 h-4 w-4 animate-spin text-roast-600" />
                  Đang tải danh sách…
                </div>
              ) : displayedQrOrders.length === 0 ? (
                <div className="rounded-2xl border border-dashed border-cream-300 py-14 text-center text-xs text-espresso-500">
                  {qrTab === 'pending'
                    ? 'Hiện không có yêu cầu gọi món QR nào đang chờ duyệt.'
                    : 'Chưa có yêu cầu nào trong mục này.'}
                </div>
              ) : (
                displayedQrOrders.map((req) => (
                  <div
                    key={req.id}
                    className={`rounded-2xl border p-4 shadow-xs ${
                      req.status === 'pending'
                        ? 'border-roast-300 bg-roast-50/40'
                        : req.status === 'approved'
                          ? 'border-emerald-200 bg-emerald-50/40'
                          : 'border-rose-200 bg-rose-50/40'
                    }`}
                  >
                    <div className="flex items-start justify-between gap-2">
                      <div>
                        <p className="text-sm font-extrabold text-espresso-950">
                          {req.table_name}{' '}
                          <span className="text-xs font-semibold text-espresso-500">
                            · {req.zone_name}
                          </span>
                        </p>
                        <p className="text-[11px] text-espresso-500">
                          <span className="font-mono font-bold text-espresso-700">
                            {req.request_code}
                          </span>{' '}
                          · {formatDateTimeVN(req.created_at, store?.timezone)}
                        </p>
                      </div>
                      <span className="rounded-full bg-white px-2.5 py-0.5 text-[11px] font-extrabold text-roast-700 ring-1 ring-cream-300 tabular-nums">
                        {formatVnd(req.estimated_total)}
                      </span>
                    </div>

                    {(req.customer_name || req.customer_phone || req.notes) && (
                      <div className="mt-2 rounded-xl bg-white/85 px-3 py-1.5 text-[11px] text-espresso-700">
                        {(req.customer_name || req.customer_phone) && (
                          <p className="font-semibold">
                            Khách: {req.customer_name || 'Khách lẻ'}
                            {req.customer_phone ? ` · ${req.customer_phone}` : ''}
                          </p>
                        )}
                        {req.notes && <p className="italic text-roast-800">Ghi chú: {req.notes}</p>}
                      </div>
                    )}

                    <ul className="mt-2.5 space-y-1 border-t border-black/5 pt-2 text-xs">
                      {req.items.map((it, idx) => (
                        <li key={idx} className="flex justify-between gap-2">
                          <div className="min-w-0">
                            <span className="font-bold text-espresso-950">
                              {it.quantity}× {it.product_name}
                              {it.variant_name ? ` (${it.variant_name})` : ''}
                            </span>
                            {it.modifiers.length > 0 && (
                              <p className="text-[10px] text-espresso-500">
                                {it.modifiers.map((m) => m.option_name).join(', ')}
                              </p>
                            )}
                            {it.notes && (
                              <p className="text-[10px] italic text-roast-700">{it.notes}</p>
                            )}
                          </div>
                          <span className="shrink-0 font-semibold text-espresso-800 tabular-nums">
                            {formatVnd(it.line_total)}
                          </span>
                        </li>
                      ))}
                    </ul>

                    {req.status === 'pending' && (
                      <div className="mt-3 space-y-2 border-t border-black/5 pt-3">
                        {rejectingId === req.id ? (
                          <div className="space-y-2">
                            <input
                              type="text"
                              value={rejectReason}
                              onChange={(e) => setRejectReason(e.target.value)}
                              placeholder="Nhập lý do từ chối (bắt buộc)…"
                              className="w-full rounded-xl border border-rose-300 bg-white px-3 py-2 text-xs outline-none focus:border-rose-500"
                            />
                            <div className="flex justify-end gap-1.5">
                              <button
                                type="button"
                                onClick={() => {
                                  setRejectingId(null);
                                  setRejectReason('');
                                }}
                                className="rounded-xl border border-cream-300 bg-white px-3 py-1.5 text-xs font-bold text-espresso-700"
                              >
                                Hủy
                              </button>
                              <button
                                type="button"
                                disabled={!rejectReason.trim() || rejectQrMutation.isPending}
                                onClick={() =>
                                  rejectQrMutation.mutate({
                                    id: req.id,
                                    reason: rejectReason.trim(),
                                  })
                                }
                                className="rounded-xl bg-rose-600 px-3.5 py-1.5 text-xs font-bold text-white disabled:opacity-50"
                              >
                                Xác nhận từ chối
                              </button>
                            </div>
                          </div>
                        ) : (
                          <div className="flex gap-2">
                            <button
                              type="button"
                              disabled={approveQrMutation.isPending}
                              onClick={() => approveQrMutation.mutate(req.id)}
                              className="flex flex-1 items-center justify-center gap-1.5 rounded-xl bg-emerald-600 py-2 text-xs font-bold text-white shadow-xs hover:bg-emerald-700 disabled:opacity-50"
                            >
                              <CheckCircle2 className="h-3.5 w-3.5" />
                              Duyệt vào bàn
                            </button>
                            <button
                              type="button"
                              onClick={() => {
                                setRejectingId(req.id);
                                setRejectReason('');
                              }}
                              className="inline-flex items-center justify-center gap-1 rounded-xl border border-rose-200 bg-white px-3.5 py-2 text-xs font-bold text-rose-700 hover:bg-rose-50"
                            >
                              <XCircle className="h-3.5 w-3.5" />
                              Từ chối
                            </button>
                          </div>
                        )}
                      </div>
                    )}

                    {req.status === 'approved' && req.approved_invoice_number && (
                      <p className="mt-2 border-t border-black/5 pt-2 text-[11px] font-bold text-emerald-800">
                        Đã gộp/mở hóa đơn: <span className="font-mono">{req.approved_invoice_number}</span>
                        {req.reviewed_by_name ? ` · bởi ${req.reviewed_by_name}` : ''}
                      </p>
                    )}

                    {req.status === 'rejected' && req.reject_reason && (
                      <p className="mt-2 border-t border-black/5 pt-2 text-[11px] font-semibold text-rose-800">
                        Lý do từ chối: {req.reject_reason}
                        {req.reviewed_by_name ? ` · bởi ${req.reviewed_by_name}` : ''}
                      </p>
                    )}
                  </div>
                ))
              )}
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
