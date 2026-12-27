import { useMemo, useState, type FormEvent } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import {
  AlertTriangle,
  ArrowDownRight,
  ArrowUpRight,
  CheckCircle2,
  ClipboardCheck,
  Edit2,
  FlaskConical,
  History,
  Loader2,
  Package,
  Plus,
  Search,
  Trash2,
  TrendingUp,
  X,
} from 'lucide-react';
import { api } from '../api/client';
import { useAuth } from '../contexts/AuthContext';
import { RecipeBomModal } from '../components/RecipeBomModal';
import type {
  FundSource,
  Ingredient,
  InventoryTxType,
  PaymentMethod,
  PurchaseOrderDetail,
  SaveIngredientPayload,
  StocktakeDetail,
} from '../types';
import {
  FUND_SOURCE_LABELS,
  INV_TX_TYPE_META,
  PO_PAYMENT_STATUS_META,
  PO_STATUS_META,
  buildVietQrPreviewUrl,
  formatDateTimeVN,
  formatQty,
  formatVnd,
  formatWac,
  isManagementRole,
} from '../utils/format';

type TabId = 'stock' | 'purchase-orders' | 'stocktakes' | 'history-cost';

interface PoDraftItem {
  ingredient_id: string;
  quantity_in_purchase_unit: string;
  unit_price: string;
  batch_number: string;
  expiry_date: string;
}

export function InventoryPage() {
  const { user } = useAuth();
  const canManage = user ? isManagementRole(user.role) : false;
  const queryClient = useQueryClient();

  const [tab, setTab] = useState<TabId>('stock');
  const [feedback, setFeedback] = useState<{ kind: 'success' | 'error'; text: string } | null>(
    null,
  );

  // Stock filters
  const [search, setSearch] = useState('');
  const [categoryFilter, setCategoryFilter] = useState('');
  const [lowStockOnly, setLowStockOnly] = useState(false);

  // Ingredient modal
  const [ingModal, setIngModal] = useState<{ open: boolean; editing: Ingredient | null }>({
    open: false,
    editing: null,
  });
  const [ingForm, setIngForm] = useState<SaveIngredientPayload>({
    sku: '',
    name: '',
    category: 'Cà phê',
    base_unit: 'g',
    purchase_unit: 'kg',
    conversion_factor: 1000,
    current_stock: 0,
    min_stock: 500,
    weighted_avg_cost: 0,
    last_purchase_price: 0,
    is_active: true,
  });

  // Waste modal
  const [wasteModal, setWasteModal] = useState<Ingredient | null>(null);
  const [wasteQty, setWasteQty] = useState('');
  const [wasteType, setWasteType] = useState('Pha hỏng');
  const [wasteReason, setWasteReason] = useState('');

  // PO create modal & detail modal
  const [poModalOpen, setPoModalOpen] = useState(false);
  const [poSupplierId, setPoSupplierId] = useState('');
  const [poDiscount, setPoDiscount] = useState('0');
  const [poVat, setPoVat] = useState('0');
  const [poDueDate, setPoDueDate] = useState('');
  const [poNotes, setPoNotes] = useState('');
  const [poItems, setPoItems] = useState<PoDraftItem[]>([]);
  const [poDetailModal, setPoDetailModal] = useState<PurchaseOrderDetail | null>(null);
  const [receivePayNow, setReceivePayNow] = useState(false);
  const [receivePayAmount, setReceivePayAmount] = useState('');
  const [receivePayMethod, setReceivePayMethod] = useState<PaymentMethod>('bank_transfer');
  const [receiveFundSource, setReceiveFundSource] = useState<FundSource>('bank_account');

  // Stocktake state
  const [stValues, setStValues] = useState<Record<string, string>>({});
  const [stNotes, setStNotes] = useState('');
  const [stDetailModal, setStDetailModal] = useState<StocktakeDetail | null>(null);

  // History filters & BOM modal
  const [txIngFilter, setTxIngFilter] = useState('');
  const [txTypeFilter, setTxTypeFilter] = useState<InventoryTxType | ''>('');
  const [txPage, setTxPage] = useState(1);
  const [bomTarget, setBomTarget] = useState<{ id: string; name: string } | null>(null);

  const { data: allIngredients = [], isLoading: loadingIngs } = useQuery({
    queryKey: ['ingredients', 'all'],
    queryFn: () => api.listIngredients({ include_inactive: true }),
  });

  const { data: alerts } = useQuery({
    queryKey: ['inventory-alerts'],
    queryFn: api.getInventoryAlerts,
    refetchInterval: 30_000,
  });

  const { data: suppliers = [] } = useQuery({
    queryKey: ['suppliers'],
    queryFn: () => api.listSuppliers(),
    enabled: canManage,
  });

  const { data: poList, isLoading: loadingPos } = useQuery({
    queryKey: ['purchase-orders'],
    queryFn: () => api.listPurchaseOrders({ page: 1, page_size: 50 }),
    enabled: canManage && tab === 'purchase-orders',
  });

  const { data: stocktakes = [], isLoading: loadingStocktakes } = useQuery({
    queryKey: ['stocktakes'],
    queryFn: api.listStocktakes,
    enabled: canManage && tab === 'stocktakes',
  });

  const { data: txData, isLoading: loadingTx } = useQuery({
    queryKey: ['inventory-transactions', txIngFilter, txTypeFilter, txPage],
    queryFn: () =>
      api.listInventoryTransactions({
        ingredient_id: txIngFilter || undefined,
        tx_type: txTypeFilter || undefined,
        page: txPage,
        page_size: 20,
      }),
    enabled: canManage && tab === 'history-cost',
  });

  const { data: costAnalysis, isLoading: loadingCost } = useQuery({
    queryKey: ['recipes-cost-analysis'],
    queryFn: api.getRecipesCostAnalysis,
    enabled: canManage && tab === 'history-cost',
  });

  const categories = useMemo(() => {
    const set = new Set<string>();
    for (const i of allIngredients) {
      if (i.category.trim()) set.add(i.category.trim());
    }
    return Array.from(set).sort((a, b) => a.localeCompare(b, 'vi'));
  }, [allIngredients]);

  const filteredIngredients = useMemo(() => {
    const needle = search.trim().toLowerCase();
    return allIngredients.filter((ing) => {
      if (lowStockOnly && !ing.is_low_stock) return false;
      if (categoryFilter && ing.category !== categoryFilter) return false;
      if (needle) {
        return (
          ing.sku.toLowerCase().includes(needle) ||
          ing.name.toLowerCase().includes(needle) ||
          ing.category.toLowerCase().includes(needle)
        );
      }
      return true;
    });
  }, [allIngredients, search, categoryFilter, lowStockOnly]);

  const totalInventoryValue = useMemo(
    () => allIngredients.reduce((sum, i) => sum + (i.stock_value > 0 ? i.stock_value : 0), 0),
    [allIngredients],
  );

  const refreshAll = () => {
    void queryClient.invalidateQueries({ queryKey: ['ingredients'] });
    void queryClient.invalidateQueries({ queryKey: ['inventory-alerts'] });
    void queryClient.invalidateQueries({ queryKey: ['purchase-orders'] });
    void queryClient.invalidateQueries({ queryKey: ['payables-summary'] });
    void queryClient.invalidateQueries({ queryKey: ['stocktakes'] });
    void queryClient.invalidateQueries({ queryKey: ['inventory-transactions'] });
    void queryClient.invalidateQueries({ queryKey: ['recipes-cost-analysis'] });
    void queryClient.invalidateQueries({ queryKey: ['overview'] });
  };

  const saveIngMut = useMutation({
    mutationFn: () => {
      if (ingModal.editing) {
        return api.updateIngredient(ingModal.editing.id, {
          sku: ingForm.sku,
          name: ingForm.name,
          category: ingForm.category,
          base_unit: ingForm.base_unit,
          purchase_unit: ingForm.purchase_unit,
          conversion_factor: ingForm.conversion_factor,
          min_stock: ingForm.min_stock,
          last_purchase_price: ingForm.last_purchase_price,
          is_active: ingForm.is_active,
        });
      }
      return api.createIngredient(ingForm);
    },
    onSuccess: (saved) => {
      setIngModal({ open: false, editing: null });
      setFeedback({ kind: 'success', text: `Đã lưu nguyên liệu "${saved.name}".` });
      refreshAll();
    },
    onError: (err) => {
      setFeedback({
        kind: 'error',
        text: err instanceof Error ? err.message : 'Lưu nguyên liệu thất bại.',
      });
    },
  });

  const wasteMut = useMutation({
    mutationFn: () => {
      if (!wasteModal) throw new Error('Thiếu nguyên liệu');
      return api.createWaste({
        ingredient_id: wasteModal.id,
        quantity: Number(wasteQty),
        waste_type: wasteType,
        reason: wasteReason,
      });
    },
    onSuccess: () => {
      setWasteModal(null);
      setWasteQty('');
      setWasteReason('');
      setFeedback({ kind: 'success', text: 'Đã ghi nhận phiếu xuất hủy / hao hụt kho.' });
      refreshAll();
    },
    onError: (err) => {
      setFeedback({
        kind: 'error',
        text: err instanceof Error ? err.message : 'Xuất hủy thất bại.',
      });
    },
  });

  const createPoMut = useMutation({
    mutationFn: () =>
      api.createPurchaseOrder({
        supplier_id: poSupplierId,
        discount_amount: Number(poDiscount) || 0,
        vat_amount: Number(poVat) || 0,
        due_date: poDueDate || null,
        notes: poNotes,
        items: poItems
          .filter((i) => i.ingredient_id && Number(i.quantity_in_purchase_unit) > 0)
          .map((i) => ({
            ingredient_id: i.ingredient_id,
            quantity_in_purchase_unit: Number(i.quantity_in_purchase_unit),
            unit_price: Math.round(Number(i.unit_price) || 0),
            batch_number: i.batch_number.trim(),
            expiry_date: i.expiry_date || null,
          })),
      }),
    onSuccess: (created) => {
      setPoModalOpen(false);
      setPoDetailModal(created);
      setReceivePayNow(false);
      setReceivePayAmount(String(created.total_amount));
      setFeedback({
        kind: 'success',
        text: `Đã tạo phiếu nhập nháp ${created.po_number}. Kiểm tra và bấm "Xác nhận nhập kho" để cập nhật tồn & giá vốn WAC.`,
      });
      refreshAll();
    },
    onError: (err) => {
      setFeedback({
        kind: 'error',
        text: err instanceof Error ? err.message : 'Tạo phiếu nhập thất bại.',
      });
    },
  });

  const receivePoMut = useMutation({
    mutationFn: (po: PurchaseOrderDetail) =>
      api.receivePurchaseOrder(po.id, {
        initial_payment:
          receivePayNow && Number(receivePayAmount) > 0
            ? {
                amount: Math.round(Number(receivePayAmount)),
                payment_method: receivePayMethod,
                fund_source: receiveFundSource,
                note: `Thanh toán khi nhập ${po.po_number}`,
              }
            : undefined,
      }),
    onSuccess: (updated) => {
      setPoDetailModal(updated);
      setReceivePayNow(false);
      setFeedback({
        kind: 'success',
        text: `Đã nhập kho ${updated.po_number}, cập nhật giá vốn bình quân (WAC) và công nợ NCC.`,
      });
      refreshAll();
    },
    onError: (err) => {
      setFeedback({
        kind: 'error',
        text: err instanceof Error ? err.message : 'Xác nhận nhập kho thất bại.',
      });
    },
  });

  const cancelPoMut = useMutation({
    mutationFn: (poId: string) => api.cancelPurchaseOrder(poId, 'Hủy từ màn hình Kho'),
    onSuccess: (updated) => {
      setPoDetailModal(updated);
      setFeedback({ kind: 'success', text: `Đã hủy phiếu nhập nháp ${updated.po_number}.` });
      refreshAll();
    },
    onError: (err) => {
      setFeedback({
        kind: 'error',
        text: err instanceof Error ? err.message : 'Hủy phiếu nhập thất bại.',
      });
    },
  });

  const createStocktakeMut = useMutation({
    mutationFn: () => {
      const items = Object.entries(stValues)
        .filter(([, val]) => val.trim() !== '')
        .map(([ingredient_id, val]) => ({
          ingredient_id,
          actual_stock: Number(val),
        }));
      return api.createStocktake({ note: stNotes, items });
    },
    onSuccess: (created) => {
      setStValues({});
      setStNotes('');
      setStDetailModal(created);
      setFeedback({
        kind: 'success',
        text: `Đã hoàn tất phiếu kiểm kho ${created.stocktake_code} và tự động cân bằng tồn kho.`,
      });
      refreshAll();
    },
    onError: (err) => {
      setFeedback({
        kind: 'error',
        text: err instanceof Error ? err.message : 'Lưu kiểm kho thất bại.',
      });
    },
  });

  const openIngModal = (ing: Ingredient | null) => {
    if (ing) {
      setIngForm({
        sku: ing.sku,
        name: ing.name,
        category: ing.category,
        base_unit: ing.base_unit,
        purchase_unit: ing.purchase_unit,
        conversion_factor: ing.conversion_factor,
        current_stock: ing.current_stock,
        min_stock: ing.min_stock,
        weighted_avg_cost: ing.weighted_avg_cost,
        last_purchase_price: ing.last_purchase_price,
        is_active: ing.is_active,
      });
    } else {
      setIngForm({
        sku: '',
        name: '',
        category: 'Cà phê',
        base_unit: 'g',
        purchase_unit: 'kg',
        conversion_factor: 1000,
        current_stock: 0,
        min_stock: 500,
        weighted_avg_cost: 0,
        last_purchase_price: 0,
        is_active: true,
      });
    }
    setIngModal({ open: true, editing: ing });
  };

  const openCreatePoModal = () => {
    const firstSup = suppliers.find((s) => s.is_active) ?? suppliers[0];
    const firstIng = allIngredients.find((i) => i.is_active) ?? allIngredients[0];
    setPoSupplierId(firstSup?.id ?? '');
    setPoDiscount('0');
    setPoVat('0');
    setPoDueDate('');
    setPoNotes('');
    setPoItems(
      firstIng
        ? [
            {
              ingredient_id: firstIng.id,
              quantity_in_purchase_unit: '1',
              unit_price: String(firstIng.last_purchase_price || 0),
              batch_number: '',
              expiry_date: '',
            },
          ]
        : [],
    );
    setPoModalOpen(true);
  };

  const poSubtotalPreview = poItems.reduce((sum, item) => {
    const q = Number(item.quantity_in_purchase_unit) || 0;
    const p = Number(item.unit_price) || 0;
    return sum + Math.round(q * p);
  }, 0);
  const poTotalPreview = Math.max(
    0,
    poSubtotalPreview - (Number(poDiscount) || 0) + (Number(poVat) || 0),
  );

  const stocktakePreviewRows = useMemo(() => {
    return allIngredients
      .filter((i) => i.is_active)
      .map((i) => {
        const raw = stValues[i.id];
        const hasVal = raw !== undefined && raw.trim() !== '';
        const actual = hasVal ? Number(raw) : i.current_stock;
        const varQty = hasVal ? Math.round((actual - i.current_stock) * 1000) / 1000 : 0;
        const varVal = hasVal ? Math.round(varQty * i.weighted_avg_cost) : 0;
        return { ing: i, hasVal, raw: raw ?? '', varQty, varVal };
      });
  }, [allIngredients, stValues]);

  const stocktakeChangedCount = stocktakePreviewRows.filter((r) => r.hasVal).length;
  const stocktakeTotalVariance = stocktakePreviewRows.reduce((s, r) => s + r.varVal, 0);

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

      {/* KPI Summary */}
      <section className="grid grid-cols-1 gap-4 sm:grid-cols-2 xl:grid-cols-4">
        <div className="rounded-2xl border border-cream-200 bg-white p-5 shadow-xs">
          <div className="flex items-center justify-between">
            <span className="text-xs font-semibold text-espresso-500">Tổng giá trị tồn kho</span>
            <div className="flex h-9 w-9 items-center justify-center rounded-xl bg-roast-50 text-roast-700">
              <Package className="h-4 w-4" />
            </div>
          </div>
          <p className="mt-2 text-2xl font-extrabold text-espresso-950 tabular-nums">
            {formatVnd(totalInventoryValue)}
          </p>
          <p className="mt-1 text-xs text-espresso-500">
            {allIngredients.length} nguyên liệu đang theo dõi (theo WAC)
          </p>
        </div>

        <div
          className={`rounded-2xl border p-5 shadow-xs ${
            (alerts?.low_stock_count ?? 0) > 0
              ? 'border-amber-300 bg-amber-50/70'
              : 'border-cream-200 bg-white'
          }`}
        >
          <div className="flex items-center justify-between">
            <span className="text-xs font-semibold text-amber-900">Sắp hết hàng</span>
            <AlertTriangle className="h-4 w-4 text-amber-600" />
          </div>
          <p className="mt-2 text-2xl font-extrabold text-amber-900 tabular-nums">
            {alerts?.low_stock_count ?? 0}
          </p>
          <p className="mt-1 text-xs text-amber-800/80">
            Tồn lý thuyết &le; ngưỡng tối thiểu (min_stock)
          </p>
        </div>

        <div
          className={`rounded-2xl border p-5 shadow-xs ${
            (alerts?.negative_stock_count ?? 0) > 0
              ? 'border-rose-300 bg-rose-50'
              : 'border-cream-200 bg-white'
          }`}
        >
          <div className="flex items-center justify-between">
            <span className="text-xs font-semibold text-rose-800">Tồn kho âm</span>
            <ArrowDownRight className="h-4 w-4 text-rose-600" />
          </div>
          <p className="mt-2 text-2xl font-extrabold text-rose-800 tabular-nums">
            {alerts?.negative_stock_count ?? 0}
          </p>
          <p className="mt-1 text-xs text-rose-700/80">
            POS vẫn cho phép bán &mdash; cần nhập hàng hoặc kiểm kho
          </p>
        </div>

        <div className="rounded-2xl border border-cream-200 bg-white p-5 shadow-xs">
          <div className="flex items-center justify-between">
            <span className="text-xs font-semibold text-espresso-500">Lô sắp hết hạn (14 ngày)</span>
            <TrendingUp className="h-4 w-4 text-sky-600" />
          </div>
          <p className="mt-2 text-2xl font-extrabold text-espresso-950 tabular-nums">
            {alerts?.expiring_count ?? 0}
          </p>
          <p className="mt-1 text-xs text-espresso-500">
            Theo hạn sử dụng ghi trên phiếu nhập PO
          </p>
        </div>
      </section>

      {/* Tabs + Actions */}
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="inline-flex flex-wrap rounded-2xl border border-cream-200 bg-white p-1 shadow-xs">
          {[
            { id: 'stock' as const, label: 'Tồn kho & Cảnh báo', icon: Package, show: true },
            { id: 'purchase-orders' as const, label: 'Phiếu Nhập hàng (PO)', icon: ArrowUpRight, show: canManage },
            { id: 'stocktakes' as const, label: 'Kiểm kho (Stocktake)', icon: ClipboardCheck, show: canManage },
            { id: 'history-cost' as const, label: 'Lịch sử & Giá vốn BOM', icon: History, show: canManage },
          ]
            .filter((t) => t.show)
            .map((t) => {
              const Icon = t.icon;
              return (
                <button
                  key={t.id}
                  type="button"
                  onClick={() => setTab(t.id)}
                  className={`inline-flex items-center gap-1.5 rounded-xl px-3.5 py-2 text-xs font-bold transition ${
                    tab === t.id
                      ? 'bg-espresso-900 text-cream-50'
                      : 'text-espresso-600 hover:text-espresso-950'
                  }`}
                >
                  <Icon className="h-3.5 w-3.5" />
                  {t.label}
                </button>
              );
            })}
        </div>

        {canManage && tab === 'stock' && (
          <button
            type="button"
            onClick={() => openIngModal(null)}
            className="inline-flex items-center gap-1.5 rounded-xl bg-roast-600 px-4 py-2.5 text-xs font-bold text-white shadow-xs hover:bg-roast-700"
          >
            <Plus className="h-4 w-4" />
            Thêm nguyên liệu
          </button>
        )}
        {canManage && tab === 'purchase-orders' && (
          <button
            type="button"
            onClick={openCreatePoModal}
            className="inline-flex items-center gap-1.5 rounded-xl bg-roast-600 px-4 py-2.5 text-xs font-bold text-white shadow-xs hover:bg-roast-700"
          >
            <Plus className="h-4 w-4" />
            Lập phiếu nhập hàng (PO)
          </button>
        )}
      </div>

      {/* TAB 1: STOCK & ALERTS */}
      {tab === 'stock' && (
        <div className="space-y-4">
          {alerts && alerts.expiring_batches.length > 0 && (
            <div className="rounded-2xl border border-amber-300 bg-amber-50 p-4">
              <p className="mb-2 flex items-center gap-2 text-xs font-bold text-amber-900">
                <AlertTriangle className="h-4 w-4 text-amber-600" />
                Cảnh báo lô hàng sắp hết hạn / đã hết hạn ({alerts.expiring_batches.length})
              </p>
              <div className="grid grid-cols-1 gap-2 sm:grid-cols-2 lg:grid-cols-3">
                {alerts.expiring_batches.map((b) => (
                  <div
                    key={b.po_item_id}
                    className="rounded-xl bg-white px-3 py-2 text-xs ring-1 ring-amber-200"
                  >
                    <p className="font-bold text-espresso-950">{b.ingredient_name}</p>
                    <p className="text-espresso-600">
                      {b.po_number} · Lô: {b.batch_number || '—'} · HSD:{' '}
                      <strong className={b.days_remaining <= 3 ? 'text-rose-700' : 'text-amber-800'}>
                        {b.expiry_date} ({b.days_remaining < 0 ? 'Đã hết hạn' : `còn ${b.days_remaining} ngày`})
                      </strong>
                    </p>
                  </div>
                ))}
              </div>
            </div>
          )}

          {/* Filters */}
          <div className="flex flex-col gap-3 rounded-2xl border border-cream-200 bg-white p-4 shadow-xs sm:flex-row sm:items-center">
            <div className="relative flex-1">
              <Search className="pointer-events-none absolute top-1/2 left-3.5 h-4 w-4 -translate-y-1/2 text-espresso-400" />
              <input
                type="text"
                value={search}
                onChange={(e) => setSearch(e.target.value)}
                placeholder="Tìm theo tên nguyên liệu, mã SKU…"
                className="w-full rounded-xl border border-cream-200 bg-cream-50/60 py-2.5 pr-4 pl-10 text-sm outline-none focus:border-roast-500 focus:bg-white"
              />
            </div>
            <select
              value={categoryFilter}
              onChange={(e) => setCategoryFilter(e.target.value)}
              className="rounded-xl border border-cream-200 bg-cream-50/60 px-3 py-2.5 text-sm font-semibold text-espresso-800 outline-none sm:w-48"
            >
              <option value="">Tất cả nhóm</option>
              {categories.map((c) => (
                <option key={c} value={c}>
                  {c}
                </option>
              ))}
            </select>
            <label className="inline-flex cursor-pointer items-center gap-2 rounded-xl border border-cream-200 bg-cream-50/60 px-3.5 py-2.5 text-xs font-bold text-espresso-800">
              <input
                type="checkbox"
                checked={lowStockOnly}
                onChange={(e) => setLowStockOnly(e.target.checked)}
                className="h-4 w-4 accent-amber-600"
              />
              Sắp hết hàng
            </label>
          </div>

          <div className="overflow-hidden rounded-2xl border border-cream-200 bg-white shadow-xs">
            <div className="overflow-x-auto">
              <table className="w-full min-w-[820px] text-left text-sm">
                <thead className="border-b border-cream-200 bg-cream-50 text-[11px] font-bold tracking-wider text-espresso-600 uppercase">
                  <tr>
                    <th className="px-4 py-3">SKU</th>
                    <th className="px-4 py-3">Nguyên liệu</th>
                    <th className="px-4 py-3">Nhóm</th>
                    <th className="px-4 py-3 text-right">Tồn pha chế</th>
                    <th className="px-4 py-3 text-right">Quy đổi đơn vị nhập</th>
                    <th className="px-4 py-3 text-right">Giá vốn BQ (WAC)</th>
                    <th className="px-4 py-3 text-right">Giá trị tồn</th>
                    <th className="px-4 py-3 text-right">Thao tác</th>
                  </tr>
                </thead>
                <tbody className="divide-y divide-cream-100">
                  {loadingIngs ? (
                    <tr>
                      <td colSpan={8} className="px-4 py-12 text-center text-espresso-500">
                        <Loader2 className="mr-2 inline h-4 w-4 animate-spin" />
                        Đang tải…
                      </td>
                    </tr>
                  ) : filteredIngredients.length === 0 ? (
                    <tr>
                      <td colSpan={8} className="px-4 py-12 text-center text-espresso-500">
                        Không có nguyên liệu nào phù hợp.
                      </td>
                    </tr>
                  ) : (
                    filteredIngredients.map((ing) => (
                      <tr
                        key={ing.id}
                        className={`hover:bg-cream-50/60 ${
                          ing.is_negative_stock
                            ? 'bg-rose-50/50'
                            : ing.is_low_stock
                              ? 'bg-amber-50/40'
                              : ''
                        }`}
                      >
                        <td className="px-4 py-3 font-mono text-xs font-semibold text-espresso-600">
                          {ing.sku}
                        </td>
                        <td className="px-4 py-3">
                          <div className="flex items-center gap-2">
                            <span className="font-bold text-espresso-950">{ing.name}</span>
                            {ing.is_negative_stock ? (
                              <span className="rounded-full bg-rose-600 px-2 py-0.5 text-[10px] font-bold text-white">
                                Tồn âm
                              </span>
                            ) : ing.is_low_stock ? (
                              <span className="rounded-full bg-amber-100 px-2 py-0.5 text-[10px] font-bold text-amber-900 ring-1 ring-amber-300">
                                Sắp hết
                              </span>
                            ) : null}
                          </div>
                          <p className="text-[11px] text-espresso-400">
                            Tối thiểu: {formatQty(ing.min_stock)} {ing.base_unit} · 1{' '}
                            {ing.purchase_unit} = {formatQty(ing.conversion_factor)} {ing.base_unit}
                          </p>
                        </td>
                        <td className="px-4 py-3 text-xs text-espresso-600">
                          {ing.category || '—'}
                        </td>
                        <td
                          className={`px-4 py-3 text-right font-extrabold tabular-nums ${
                            ing.is_negative_stock
                              ? 'text-rose-700'
                              : ing.is_low_stock
                                ? 'text-amber-800'
                                : 'text-espresso-950'
                          }`}
                        >
                          {formatQty(ing.current_stock)} {ing.base_unit}
                        </td>
                        <td className="px-4 py-3 text-right text-xs text-espresso-600 tabular-nums">
                          {formatQty(ing.stock_in_purchase_unit)} {ing.purchase_unit}
                        </td>
                        <td className="px-4 py-3 text-right text-xs font-bold text-roast-700 tabular-nums">
                          {formatWac(ing.weighted_avg_cost)}₫/{ing.base_unit}
                        </td>
                        <td className="px-4 py-3 text-right text-xs font-bold text-espresso-900 tabular-nums">
                          {formatVnd(ing.stock_value)}
                        </td>
                        <td className="px-4 py-3">
                          {canManage ? (
                            <div className="flex items-center justify-end gap-1.5">
                              <button
                                type="button"
                                onClick={() => {
                                  setWasteModal(ing);
                                  setWasteQty('');
                                  setWasteReason('');
                                }}
                                className="rounded-lg bg-rose-50 px-2.5 py-1 text-[11px] font-bold text-rose-700 ring-1 ring-rose-200 hover:bg-rose-100"
                              >
                                Xuất hủy
                              </button>
                              <button
                                type="button"
                                onClick={() => openIngModal(ing)}
                                className="rounded-lg border border-cream-300 bg-white p-1.5 text-espresso-700 hover:bg-cream-100"
                                title="Sửa nguyên liệu"
                              >
                                <Edit2 className="h-3.5 w-3.5" />
                              </button>
                            </div>
                          ) : (
                            <span className="text-[11px] text-espresso-400">Chỉ xem</span>
                          )}
                        </td>
                      </tr>
                    ))
                  )}
                </tbody>
              </table>
            </div>
          </div>
        </div>
      )}

      {/* TAB 2: PURCHASE ORDERS */}
      {tab === 'purchase-orders' && canManage && (
        <div className="overflow-hidden rounded-2xl border border-cream-200 bg-white shadow-xs">
          <div className="overflow-x-auto">
            <table className="w-full min-w-[820px] text-left text-sm">
              <thead className="border-b border-cream-200 bg-cream-50 text-[11px] font-bold tracking-wider text-espresso-600 uppercase">
                <tr>
                  <th className="px-4 py-3">Mã phiếu</th>
                  <th className="px-4 py-3">Nhà cung cấp</th>
                  <th className="px-4 py-3">Trạng thái kho</th>
                  <th className="px-4 py-3">Thanh toán</th>
                  <th className="px-4 py-3 text-right">Tổng tiền</th>
                  <th className="px-4 py-3 text-right">Còn nợ</th>
                  <th className="px-4 py-3">Hạn nợ</th>
                  <th className="px-4 py-3 text-right">Chi tiết</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-cream-100">
                {loadingPos ? (
                  <tr>
                    <td colSpan={8} className="px-4 py-12 text-center text-espresso-500">
                      <Loader2 className="mr-2 inline h-4 w-4 animate-spin" />
                      Đang tải…
                    </td>
                  </tr>
                ) : !poList || poList.items.length === 0 ? (
                  <tr>
                    <td colSpan={8} className="px-4 py-12 text-center text-espresso-500">
                      Chưa có phiếu nhập hàng nào. Bấm &ldquo;Lập phiếu nhập hàng (PO)&rdquo; để bắt đầu.
                    </td>
                  </tr>
                ) : (
                  poList.items.map((po) => (
                    <tr key={po.id} className="hover:bg-cream-50/60">
                      <td className="px-4 py-3 font-mono text-xs font-bold text-espresso-900">
                        {po.po_number}
                        <p className="font-sans text-[10px] font-normal text-espresso-400">
                          {formatDateTimeVN(po.created_at)}
                        </p>
                      </td>
                      <td className="px-4 py-3">
                        <p className="font-semibold text-espresso-950">{po.supplier_name}</p>
                        <p className="text-[11px] text-espresso-400">{po.supplier_code} · {po.item_count} mặt hàng</p>
                      </td>
                      <td className="px-4 py-3">
                        <span
                          className={`inline-flex rounded-full px-2.5 py-0.5 text-[11px] font-bold ${PO_STATUS_META[po.status].badgeClass}`}
                        >
                          {PO_STATUS_META[po.status].label}
                        </span>
                      </td>
                      <td className="px-4 py-3">
                        <div className="flex items-center gap-1.5">
                          <span
                            className={`inline-flex rounded-full px-2.5 py-0.5 text-[11px] font-bold ${PO_PAYMENT_STATUS_META[po.payment_status].badgeClass}`}
                          >
                            {PO_PAYMENT_STATUS_META[po.payment_status].label}
                          </span>
                          {po.is_overdue && (
                            <span className="rounded-full bg-rose-600 px-2 py-0.5 text-[10px] font-bold text-white">
                              Quá hạn
                            </span>
                          )}
                        </div>
                      </td>
                      <td className="px-4 py-3 text-right font-bold tabular-nums">
                        {formatVnd(po.total_amount)}
                      </td>
                      <td className="px-4 py-3 text-right font-bold text-rose-700 tabular-nums">
                        {po.status === 'received' ? formatVnd(po.remaining_amount) : '—'}
                      </td>
                      <td className="px-4 py-3 text-xs text-espresso-600">
                        {po.due_date ?? '—'}
                      </td>
                      <td className="px-4 py-3 text-right">
                        <button
                          type="button"
                          onClick={async () => {
                            const detail = await api.getPurchaseOrder(po.id);
                            setPoDetailModal(detail);
                            setReceivePayNow(false);
                            setReceivePayAmount(String(detail.total_amount));
                          }}
                          className="rounded-lg border border-cream-300 bg-white px-3 py-1.5 text-xs font-bold text-espresso-800 hover:bg-cream-100"
                        >
                          {po.status === 'draft' ? 'Xử lý / Nhập kho' : 'Xem chi tiết'}
                        </button>
                      </td>
                    </tr>
                  ))
                )}
              </tbody>
            </table>
          </div>
        </div>
      )}

      {/* TAB 3: STOCKTAKES */}
      {tab === 'stocktakes' && canManage && (
        <div className="grid grid-cols-1 gap-6 lg:grid-cols-12">
          <div className="rounded-2xl border border-cream-200 bg-white p-5 shadow-xs lg:col-span-8">
            <div className="mb-4 flex flex-wrap items-center justify-between gap-2">
              <div>
                <h3 className="text-base font-bold text-espresso-950">Lập phiếu kiểm kho mới</h3>
                <p className="text-xs text-espresso-500">
                  Nhập tồn thực tế cho các nguyên liệu cần kiểm &mdash; hệ thống tính chênh lệch và tự cân bằng kho.
                </p>
              </div>
              <div className="rounded-xl bg-cream-50 px-3 py-2 text-right text-xs ring-1 ring-cream-200">
                <p className="text-espresso-500">
                  Đã nhập: <strong>{stocktakeChangedCount}</strong> NL
                </p>
                <p
                  className={`font-extrabold tabular-nums ${
                    stocktakeTotalVariance < 0
                      ? 'text-rose-700'
                      : stocktakeTotalVariance > 0
                        ? 'text-emerald-700'
                        : 'text-espresso-900'
                  }`}
                >
                  Chênh lệch: {stocktakeTotalVariance >= 0 ? '+' : ''}
                  {formatVnd(stocktakeTotalVariance)}
                </p>
              </div>
            </div>

            <div className="max-h-[460px] overflow-y-auto rounded-xl border border-cream-200">
              <table className="w-full text-left text-xs">
                <thead className="sticky top-0 border-b border-cream-200 bg-cream-50 text-[10px] font-bold tracking-wider text-espresso-600 uppercase">
                  <tr>
                    <th className="px-3 py-2.5">Nguyên liệu</th>
                    <th className="px-3 py-2.5 text-right">Tồn lý thuyết</th>
                    <th className="px-3 py-2.5 text-right">Tồn thực tế</th>
                    <th className="px-3 py-2.5 text-right">Lệch SL</th>
                    <th className="px-3 py-2.5 text-right">Lệch VNĐ</th>
                  </tr>
                </thead>
                <tbody className="divide-y divide-cream-100">
                  {stocktakePreviewRows.map(({ ing, hasVal, raw, varQty, varVal }) => (
                    <tr key={ing.id} className={hasVal ? 'bg-roast-50/40' : ''}>
                      <td className="px-3 py-2">
                        <p className="font-bold text-espresso-950">{ing.name}</p>
                        <p className="text-[10px] text-espresso-400">
                          {ing.sku} · {formatWac(ing.weighted_avg_cost)}₫/{ing.base_unit}
                        </p>
                      </td>
                      <td className="px-3 py-2 text-right font-semibold tabular-nums">
                        {formatQty(ing.current_stock)} {ing.base_unit}
                      </td>
                      <td className="px-3 py-2 text-right">
                        <input
                          type="number"
                          step="any"
                          min="0"
                          placeholder={String(ing.current_stock)}
                          value={raw}
                          onChange={(e) =>
                            setStValues((prev) => ({ ...prev, [ing.id]: e.target.value }))
                          }
                          className="w-28 rounded-lg border border-cream-300 bg-white px-2 py-1 text-right font-bold tabular-nums outline-none focus:border-roast-500"
                        />
                      </td>
                      <td
                        className={`px-3 py-2 text-right font-bold tabular-nums ${
                          !hasVal
                            ? 'text-espresso-300'
                            : varQty < 0
                              ? 'text-rose-700'
                              : varQty > 0
                                ? 'text-emerald-700'
                                : 'text-espresso-600'
                        }`}
                      >
                        {hasVal ? `${varQty > 0 ? '+' : ''}${formatQty(varQty)}` : '—'}
                      </td>
                      <td
                        className={`px-3 py-2 text-right font-bold tabular-nums ${
                          !hasVal
                            ? 'text-espresso-300'
                            : varVal < 0
                              ? 'text-rose-700'
                              : varVal > 0
                                ? 'text-emerald-700'
                                : 'text-espresso-600'
                        }`}
                      >
                        {hasVal ? `${varVal > 0 ? '+' : ''}${formatVnd(varVal)}` : '—'}
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>

            <div className="mt-4 flex flex-col gap-3 sm:flex-row sm:items-center">
              <input
                type="text"
                value={stNotes}
                onChange={(e) => setStNotes(e.target.value)}
                placeholder="Ghi chú đợt kiểm kho (VD: Kiểm kho cuối ca / cuối tuần)…"
                className="flex-1 rounded-xl border border-cream-300 px-3 py-2.5 text-sm outline-none focus:border-roast-500"
              />
              <button
                type="button"
                disabled={stocktakeChangedCount === 0 || createStocktakeMut.isPending}
                onClick={() => createStocktakeMut.mutate()}
                className="inline-flex items-center justify-center gap-1.5 rounded-xl bg-roast-600 px-5 py-2.5 text-xs font-bold text-white hover:bg-roast-700 disabled:opacity-50"
              >
                <CheckCircle2 className="h-4 w-4" />
                Hoàn tất kiểm kho ({stocktakeChangedCount})
              </button>
            </div>
          </div>

          <div className="rounded-2xl border border-cream-200 bg-white p-5 shadow-xs lg:col-span-4">
            <h3 className="mb-3 text-base font-bold text-espresso-950">Lịch sử phiếu kiểm kho</h3>
            {loadingStocktakes ? (
              <Loader2 className="h-4 w-4 animate-spin text-roast-600" />
            ) : stocktakes.length === 0 ? (
              <p className="py-8 text-center text-xs text-espresso-400">Chưa có phiếu kiểm kho nào.</p>
            ) : (
              <div className="space-y-2.5">
                {stocktakes.map((st) => (
                  <button
                    key={st.id}
                    type="button"
                    onClick={async () => {
                      const detail = await api.getStocktake(st.id);
                      setStDetailModal(detail);
                    }}
                    className="w-full rounded-xl border border-cream-200 bg-cream-50/50 p-3 text-left transition hover:border-roast-300"
                  >
                    <div className="flex items-center justify-between">
                      <span className="font-mono text-xs font-bold text-espresso-950">
                        {st.stocktake_code}
                      </span>
                      <span
                        className={`text-xs font-extrabold tabular-nums ${
                          st.total_variance_value < 0
                            ? 'text-rose-700'
                            : st.total_variance_value > 0
                              ? 'text-emerald-700'
                              : 'text-espresso-600'
                        }`}
                      >
                        {st.total_variance_value > 0 ? '+' : ''}
                        {formatVnd(st.total_variance_value)}
                      </span>
                    </div>
                    <p className="mt-1 text-[11px] text-espresso-500">
                      {formatDateTimeVN(st.created_at)} · {st.created_by_name ?? '—'}
                    </p>
                    {st.note && <p className="mt-0.5 truncate text-[11px] text-espresso-600">{st.note}</p>}
                  </button>
                ))}
              </div>
            )}
          </div>
        </div>
      )}

      {/* TAB 4: TRANSACTIONS & BOM COST ANALYSIS */}
      {tab === 'history-cost' && canManage && (
        <div className="space-y-6">
          {/* Theoretical vs Actual Summary */}
          {costAnalysis && (
            <section className="space-y-4">
              <div className="grid grid-cols-1 gap-4 sm:grid-cols-2 lg:grid-cols-4">
                <div className="rounded-2xl border border-cream-200 bg-white p-4 shadow-xs">
                  <p className="text-xs font-semibold text-espresso-500">Doanh thu đã thu</p>
                  <p className="mt-1 text-xl font-extrabold text-espresso-950 tabular-nums">
                    {formatVnd(costAnalysis.theoretical_vs_actual.total_sales_revenue)}
                  </p>
                </div>
                <div className="rounded-2xl border border-cream-200 bg-white p-4 shadow-xs">
                  <p className="text-xs font-semibold text-espresso-500">Giá vốn lý thuyết (Snapshot BOM)</p>
                  <p className="mt-1 text-xl font-extrabold text-roast-700 tabular-nums">
                    {formatVnd(costAnalysis.theoretical_vs_actual.total_snapshot_cogs)}
                  </p>
                  <p className="text-[11px] text-espresso-500">
                    {costAnalysis.theoretical_vs_actual.snapshot_food_cost_percent.toFixed(1)}% doanh thu
                  </p>
                </div>
                <div className="rounded-2xl border border-cream-200 bg-white p-4 shadow-xs">
                  <p className="text-xs font-semibold text-espresso-500">Hao hụt &amp; lệch kiểm kho</p>
                  <p className="mt-1 text-xl font-extrabold text-rose-700 tabular-nums">
                    {formatVnd(
                      costAnalysis.theoretical_vs_actual.total_waste_cost +
                        costAnalysis.theoretical_vs_actual.total_stocktake_variance_cost,
                    )}
                  </p>
                  <p className="text-[11px] text-espresso-500">
                    Hủy: {formatVnd(costAnalysis.theoretical_vs_actual.total_waste_cost)} · Kiểm kho:{' '}
                    {formatVnd(costAnalysis.theoretical_vs_actual.total_stocktake_variance_cost)}
                  </p>
                </div>
                <div className="rounded-2xl border border-roast-300 bg-roast-50/60 p-4 shadow-xs">
                  <p className="text-xs font-bold text-roast-900">Lợi nhuận gộp thực tế</p>
                  <p className="mt-1 text-xl font-extrabold text-roast-950 tabular-nums">
                    {formatVnd(costAnalysis.theoretical_vs_actual.actual_gross_profit)}
                  </p>
                  <p className="text-[11px] text-roast-800">
                    Giá vốn thực tế: {costAnalysis.theoretical_vs_actual.actual_food_cost_percent.toFixed(1)}%
                  </p>
                </div>
              </div>

              {/* Menu Cost Analysis Table */}
              <div className="overflow-hidden rounded-2xl border border-cream-200 bg-white shadow-xs">
                <div className="flex flex-wrap items-center justify-between gap-2 border-b border-cream-200 px-5 py-3.5">
                  <div>
                    <h3 className="text-sm font-bold text-espresso-950">
                      Phân tích giá vốn &amp; biên lợi nhuận thực đơn (BOM)
                    </h3>
                    <p className="text-xs text-espresso-500">
                      {costAnalysis.products_with_recipe}/{costAnalysis.total_products} món đã có công thức · TB Food Cost:{' '}
                      <strong>{costAnalysis.average_food_cost_percent.toFixed(1)}%</strong> · Cảnh báo &gt;{costAnalysis.threshold_percent}%:{' '}
                      <strong className="text-rose-700">{costAnalysis.high_cost_count}</strong> món
                    </p>
                  </div>
                </div>
                <div className="overflow-x-auto">
                  <table className="w-full min-w-[760px] text-left text-xs">
                    <thead className="border-b border-cream-200 bg-cream-50 text-[10px] font-bold tracking-wider text-espresso-600 uppercase">
                      <tr>
                        <th className="px-4 py-2.5">Món</th>
                        <th className="px-4 py-2.5">Danh mục</th>
                        <th className="px-4 py-2.5 text-right">Giá bán</th>
                        <th className="px-4 py-2.5 text-right">Giá vốn BOM</th>
                        <th className="px-4 py-2.5 text-right">Lãi gộp</th>
                        <th className="px-4 py-2.5 text-right">Food Cost %</th>
                        <th className="px-4 py-2.5 text-right">Thiết lập</th>
                      </tr>
                    </thead>
                    <tbody className="divide-y divide-cream-100">
                      {loadingCost ? (
                        <tr>
                          <td colSpan={7} className="px-4 py-8 text-center text-espresso-500">
                            Đang tải phân tích giá vốn…
                          </td>
                        </tr>
                      ) : (
                        costAnalysis.items.map((item) => (
                          <tr key={item.product_id} className="hover:bg-cream-50/50">
                            <td className="px-4 py-2.5">
                              <span className="font-bold text-espresso-950">{item.product_name}</span>
                              <span className="ml-1.5 font-mono text-[10px] text-espresso-400">
                                {item.product_sku}
                              </span>
                            </td>
                            <td className="px-4 py-2.5 text-espresso-600">{item.category_name}</td>
                            <td className="px-4 py-2.5 text-right font-semibold tabular-nums">
                              {formatVnd(item.selling_price)}
                            </td>
                            <td className="px-4 py-2.5 text-right font-bold text-roast-700 tabular-nums">
                              {item.has_recipe ? formatVnd(item.estimated_cogs) : '—'}
                            </td>
                            <td className="px-4 py-2.5 text-right font-bold text-emerald-700 tabular-nums">
                              {item.has_recipe ? formatVnd(item.gross_profit) : '—'}
                            </td>
                            <td className="px-4 py-2.5 text-right tabular-nums">
                              {item.has_recipe ? (
                                <span
                                  className={`inline-flex items-center gap-1 rounded-full px-2 py-0.5 text-[11px] font-bold ${
                                    item.high_cost_warning
                                      ? 'bg-rose-100 text-rose-800 ring-1 ring-rose-300'
                                      : 'bg-emerald-50 text-emerald-800 ring-1 ring-emerald-200'
                                  }`}
                                >
                                  {item.high_cost_warning && <AlertTriangle className="h-3 w-3" />}
                                  {item.food_cost_percent.toFixed(1)}%
                                </span>
                              ) : (
                                <span className="text-espresso-400">Chưa có BOM</span>
                              )}
                            </td>
                            <td className="px-4 py-2.5 text-right">
                              <button
                                type="button"
                                onClick={() =>
                                  setBomTarget({ id: item.product_id, name: item.product_name })
                                }
                                className="inline-flex items-center gap-1 rounded-lg bg-roast-50 px-2.5 py-1 text-[11px] font-bold text-roast-800 ring-1 ring-roast-200 hover:bg-roast-100"
                              >
                                <FlaskConical className="h-3 w-3" />
                                Công thức
                              </button>
                            </td>
                          </tr>
                        ))
                      )}
                    </tbody>
                  </table>
                </div>
              </div>
            </section>
          )}

          {/* Inventory Transaction Ledger */}
          <section className="overflow-hidden rounded-2xl border border-cream-200 bg-white shadow-xs">
            <div className="flex flex-wrap items-center justify-between gap-3 border-b border-cream-200 px-5 py-3.5">
              <h3 className="text-sm font-bold text-espresso-950">Sổ biến động kho</h3>
              <div className="flex flex-wrap gap-2">
                <select
                  value={txIngFilter}
                  onChange={(e) => {
                    setTxIngFilter(e.target.value);
                    setTxPage(1);
                  }}
                  className="rounded-lg border border-cream-300 px-2.5 py-1.5 text-xs font-semibold outline-none"
                >
                  <option value="">Tất cả nguyên liệu</option>
                  {allIngredients.map((i) => (
                    <option key={i.id} value={i.id}>
                      {i.name}
                    </option>
                  ))}
                </select>
                <select
                  value={txTypeFilter}
                  onChange={(e) => {
                    setTxTypeFilter(e.target.value as InventoryTxType | '');
                    setTxPage(1);
                  }}
                  className="rounded-lg border border-cream-300 px-2.5 py-1.5 text-xs font-semibold outline-none"
                >
                  <option value="">Tất cả loại GD</option>
                  {Object.entries(INV_TX_TYPE_META).map(([k, m]) => (
                    <option key={k} value={k}>
                      {m.label}
                    </option>
                  ))}
                </select>
              </div>
            </div>
            <div className="overflow-x-auto">
              <table className="w-full min-w-[780px] text-left text-xs">
                <thead className="border-b border-cream-200 bg-cream-50 text-[10px] font-bold tracking-wider text-espresso-600 uppercase">
                  <tr>
                    <th className="px-4 py-2.5">Thời gian</th>
                    <th className="px-4 py-2.5">Nguyên liệu</th>
                    <th className="px-4 py-2.5">Loại</th>
                    <th className="px-4 py-2.5 text-right">Biến động</th>
                    <th className="px-4 py-2.5 text-right">Tồn sau GD</th>
                    <th className="px-4 py-2.5 text-right">Giá trị</th>
                    <th className="px-4 py-2.5">Diễn giải</th>
                  </tr>
                </thead>
                <tbody className="divide-y divide-cream-100">
                  {loadingTx ? (
                    <tr>
                      <td colSpan={7} className="px-4 py-8 text-center text-espresso-500">
                        Đang tải lịch sử…
                      </td>
                    </tr>
                  ) : !txData || txData.items.length === 0 ? (
                    <tr>
                      <td colSpan={7} className="px-4 py-8 text-center text-espresso-400">
                        Chưa có giao dịch biến động kho nào.
                      </td>
                    </tr>
                  ) : (
                    txData.items.map((tx) => (
                      <tr key={tx.id} className="hover:bg-cream-50/50">
                        <td className="px-4 py-2.5 whitespace-nowrap text-espresso-500">
                          {formatDateTimeVN(tx.created_at)}
                        </td>
                        <td className="px-4 py-2.5 font-semibold text-espresso-950">
                          {tx.ingredient_name}
                        </td>
                        <td className="px-4 py-2.5">
                          <span
                            className={`inline-flex rounded-full px-2 py-0.5 text-[10px] font-bold ${INV_TX_TYPE_META[tx.tx_type].badgeClass}`}
                          >
                            {INV_TX_TYPE_META[tx.tx_type].label}
                          </span>
                        </td>
                        <td
                          className={`px-4 py-2.5 text-right font-extrabold tabular-nums ${
                            tx.quantity_delta >= 0 ? 'text-emerald-700' : 'text-rose-700'
                          }`}
                        >
                          {tx.quantity_delta > 0 ? '+' : ''}
                          {formatQty(tx.quantity_delta)} {tx.base_unit}
                        </td>
                        <td className="px-4 py-2.5 text-right font-semibold tabular-nums">
                          {formatQty(tx.stock_after)} {tx.base_unit}
                        </td>
                        <td className="px-4 py-2.5 text-right font-bold tabular-nums">
                          {formatVnd(tx.total_cost)}
                        </td>
                        <td className="max-w-xs truncate px-4 py-2.5 text-espresso-600" title={tx.note}>
                          {tx.note}
                        </td>
                      </tr>
                    ))
                  )}
                </tbody>
              </table>
            </div>
            {txData && txData.total_pages > 1 && (
              <div className="flex items-center justify-between border-t border-cream-200 px-5 py-3 text-xs">
                <span className="text-espresso-500">
                  Trang {txData.page}/{txData.total_pages} ({txData.total} bút toán)
                </span>
                <div className="flex gap-2">
                  <button
                    type="button"
                    disabled={txPage <= 1}
                    onClick={() => setTxPage((p) => p - 1)}
                    className="rounded-lg border border-cream-300 px-3 py-1 font-bold disabled:opacity-40"
                  >
                    Trước
                  </button>
                  <button
                    type="button"
                    disabled={txPage >= txData.total_pages}
                    onClick={() => setTxPage((p) => p + 1)}
                    className="rounded-lg border border-cream-300 px-3 py-1 font-bold disabled:opacity-40"
                  >
                    Sau
                  </button>
                </div>
              </div>
            )}
          </section>
        </div>
      )}

      {/* INGREDIENT CREATE/EDIT MODAL */}
      {ingModal.open && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-4">
          <form
            onSubmit={(e: FormEvent) => {
              e.preventDefault();
              saveIngMut.mutate();
            }}
            className="w-full max-w-xl rounded-3xl bg-white shadow-2xl"
          >
            <div className="flex items-center justify-between border-b border-cream-200 px-6 py-4">
              <h3 className="text-lg font-bold text-espresso-950">
                {ingModal.editing ? 'Cập nhật nguyên liệu' : 'Thêm nguyên liệu mới'}
              </h3>
              <button
                type="button"
                onClick={() => setIngModal({ open: false, editing: null })}
                className="rounded-lg p-1 hover:bg-cream-100"
              >
                <X className="h-5 w-5" />
              </button>
            </div>
            <div className="grid grid-cols-1 gap-3 p-6 sm:grid-cols-2">
              <label className="text-xs font-bold text-espresso-700">
                Mã SKU *
                <input
                  required
                  value={ingForm.sku}
                  onChange={(e) => setIngForm((f) => ({ ...f, sku: e.target.value }))}
                  placeholder="NL-CAFE-ROBUSTA"
                  className="mt-1 w-full rounded-xl border border-cream-300 px-3 py-2 text-sm font-mono uppercase outline-none focus:border-roast-500"
                />
              </label>
              <label className="text-xs font-bold text-espresso-700">
                Nhóm nguyên liệu
                <input
                  value={ingForm.category ?? ''}
                  onChange={(e) => setIngForm((f) => ({ ...f, category: e.target.value }))}
                  placeholder="Cà phê / Sữa / Trà / Bao bì"
                  className="mt-1 w-full rounded-xl border border-cream-300 px-3 py-2 text-sm outline-none focus:border-roast-500"
                />
              </label>
              <label className="text-xs font-bold text-espresso-700 sm:col-span-2">
                Tên nguyên liệu *
                <input
                  required
                  value={ingForm.name}
                  onChange={(e) => setIngForm((f) => ({ ...f, name: e.target.value }))}
                  className="mt-1 w-full rounded-xl border border-cream-300 px-3 py-2 text-sm outline-none focus:border-roast-500"
                />
              </label>
              <label className="text-xs font-bold text-espresso-700">
                Đơn vị nhập (VD: kg, lít, hộp, cây) *
                <input
                  required
                  value={ingForm.purchase_unit}
                  onChange={(e) => setIngForm((f) => ({ ...f, purchase_unit: e.target.value }))}
                  className="mt-1 w-full rounded-xl border border-cream-300 px-3 py-2 text-sm outline-none focus:border-roast-500"
                />
              </label>
              <label className="text-xs font-bold text-espresso-700">
                Đơn vị pha chế (VD: g, ml, cái) *
                <input
                  required
                  value={ingForm.base_unit}
                  onChange={(e) => setIngForm((f) => ({ ...f, base_unit: e.target.value }))}
                  className="mt-1 w-full rounded-xl border border-cream-300 px-3 py-2 text-sm outline-none focus:border-roast-500"
                />
              </label>
              <label className="text-xs font-bold text-espresso-700">
                Hệ số quy đổi (1 đơn vị nhập = ? pha chế) *
                <input
                  required
                  type="number"
                  step="any"
                  min="0.001"
                  value={ingForm.conversion_factor}
                  onChange={(e) =>
                    setIngForm((f) => ({ ...f, conversion_factor: Number(e.target.value) }))
                  }
                  className="mt-1 w-full rounded-xl border border-cream-300 px-3 py-2 text-sm tabular-nums outline-none focus:border-roast-500"
                />
              </label>
              <label className="text-xs font-bold text-espresso-700">
                Tồn tối thiểu cảnh báo ({ingForm.base_unit})
                <input
                  type="number"
                  step="any"
                  min="0"
                  value={ingForm.min_stock ?? 0}
                  onChange={(e) =>
                    setIngForm((f) => ({ ...f, min_stock: Number(e.target.value) }))
                  }
                  className="mt-1 w-full rounded-xl border border-cream-300 px-3 py-2 text-sm tabular-nums outline-none focus:border-roast-500"
                />
              </label>
              {!ingModal.editing && (
                <>
                  <label className="text-xs font-bold text-espresso-700">
                    Tồn khởi tạo ({ingForm.base_unit})
                    <input
                      type="number"
                      step="any"
                      value={ingForm.current_stock ?? 0}
                      onChange={(e) =>
                        setIngForm((f) => ({ ...f, current_stock: Number(e.target.value) }))
                      }
                      className="mt-1 w-full rounded-xl border border-cream-300 px-3 py-2 text-sm tabular-nums outline-none focus:border-roast-500"
                    />
                  </label>
                  <label className="text-xs font-bold text-espresso-700">
                    Giá vốn ban đầu (VNĐ/{ingForm.base_unit})
                    <input
                      type="number"
                      step="any"
                      min="0"
                      value={ingForm.weighted_avg_cost ?? 0}
                      onChange={(e) =>
                        setIngForm((f) => ({ ...f, weighted_avg_cost: Number(e.target.value) }))
                      }
                      className="mt-1 w-full rounded-xl border border-cream-300 px-3 py-2 text-sm tabular-nums outline-none focus:border-roast-500"
                    />
                  </label>
                </>
              )}
              <label className="text-xs font-bold text-espresso-700 sm:col-span-2">
                Giá nhập tham khảo (VNĐ/{ingForm.purchase_unit})
                <input
                  type="number"
                  min="0"
                  value={ingForm.last_purchase_price ?? 0}
                  onChange={(e) =>
                    setIngForm((f) => ({ ...f, last_purchase_price: Number(e.target.value) }))
                  }
                  className="mt-1 w-full rounded-xl border border-cream-300 px-3 py-2 text-sm tabular-nums outline-none focus:border-roast-500"
                />
              </label>
            </div>
            <div className="flex justify-end gap-2 border-t border-cream-200 px-6 py-4">
              <button
                type="button"
                onClick={() => setIngModal({ open: false, editing: null })}
                className="rounded-xl border border-cream-300 px-4 py-2 text-xs font-bold text-espresso-700"
              >
                Hủy
              </button>
              <button
                type="submit"
                disabled={saveIngMut.isPending}
                className="rounded-xl bg-roast-600 px-5 py-2 text-xs font-bold text-white"
              >
                Lưu nguyên liệu
              </button>
            </div>
          </form>
        </div>
      )}

      {/* WASTE MODAL */}
      {wasteModal && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-4">
          <form
            onSubmit={(e: FormEvent) => {
              e.preventDefault();
              wasteMut.mutate();
            }}
            className="w-full max-w-md rounded-3xl bg-white p-6 shadow-2xl"
          >
            <h3 className="text-lg font-bold text-espresso-950">
              Xuất hủy / Hao hụt: {wasteModal.name}
            </h3>
            <p className="mt-1 text-xs text-espresso-500">
              Tồn hiện tại: <strong>{formatQty(wasteModal.current_stock)} {wasteModal.base_unit}</strong> · WAC: {formatWac(wasteModal.weighted_avg_cost)}₫/{wasteModal.base_unit}
            </p>
            <div className="mt-4 space-y-3">
              <label className="block text-xs font-bold text-espresso-700">
                Loại hao hụt
                <select
                  value={wasteType}
                  onChange={(e) => setWasteType(e.target.value)}
                  className="mt-1 w-full rounded-xl border border-cream-300 px-3 py-2 text-sm outline-none"
                >
                  <option value="Pha hỏng">Pha hỏng / Đổ vỡ</option>
                  <option value="Hết hạn">Hết hạn sử dụng</option>
                  <option value="Test món">Test công thức / Mẫu thử</option>
                  <option value="Đồ uống NV">Đồ uống nhân viên</option>
                </select>
              </label>
              <label className="block text-xs font-bold text-espresso-700">
                Số lượng xuất hủy ({wasteModal.base_unit}) *
                <input
                  required
                  type="number"
                  step="any"
                  min="0.001"
                  value={wasteQty}
                  onChange={(e) => setWasteQty(e.target.value)}
                  className="mt-1 w-full rounded-xl border border-cream-300 px-3 py-2 text-sm font-bold tabular-nums outline-none focus:border-rose-500"
                />
                {Number(wasteQty) > 0 && (
                  <span className="mt-1 block text-[11px] font-semibold text-rose-700">
                    Giá trị hao hụt ước tính: {formatVnd(Number(wasteQty) * wasteModal.weighted_avg_cost)}
                  </span>
                )}
              </label>
              <label className="block text-xs font-bold text-espresso-700">
                Lý do chi tiết *
                <textarea
                  required
                  rows={2}
                  value={wasteReason}
                  onChange={(e) => setWasteReason(e.target.value)}
                  className="mt-1 w-full rounded-xl border border-cream-300 px-3 py-2 text-sm outline-none focus:border-rose-500"
                />
              </label>
            </div>
            <div className="mt-5 flex justify-end gap-2">
              <button
                type="button"
                onClick={() => setWasteModal(null)}
                className="rounded-xl border border-cream-300 px-4 py-2 text-xs font-bold"
              >
                Đóng
              </button>
              <button
                type="submit"
                disabled={wasteMut.isPending}
                className="rounded-xl bg-rose-600 px-5 py-2 text-xs font-bold text-white"
              >
                Xác nhận xuất hủy
              </button>
            </div>
          </form>
        </div>
      )}

      {/* CREATE PO MODAL */}
      {poModalOpen && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-4">
          <form
            onSubmit={(e: FormEvent) => {
              e.preventDefault();
              createPoMut.mutate();
            }}
            className="flex max-h-[90vh] w-full max-w-4xl flex-col overflow-hidden rounded-3xl bg-white shadow-2xl"
          >
            <div className="flex items-center justify-between border-b border-cream-200 px-6 py-4">
              <h3 className="text-lg font-bold text-espresso-950">Lập phiếu nhập hàng mới (PO)</h3>
              <button type="button" onClick={() => setPoModalOpen(false)}>
                <X className="h-5 w-5" />
              </button>
            </div>
            <div className="flex-1 space-y-4 overflow-y-auto p-6">
              <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
                <label className="text-xs font-bold text-espresso-700 sm:col-span-2">
                  Nhà cung cấp *
                  <select
                    required
                    value={poSupplierId}
                    onChange={(e) => setPoSupplierId(e.target.value)}
                    className="mt-1 w-full rounded-xl border border-cream-300 px-3 py-2 text-sm outline-none"
                  >
                    {suppliers.map((s) => (
                      <option key={s.id} value={s.id}>
                        {s.code} — {s.name} (Công nợ {s.payment_term_days} ngày)
                      </option>
                    ))}
                  </select>
                </label>
                <label className="text-xs font-bold text-espresso-700">
                  Hạn thanh toán (tùy chọn)
                  <input
                    type="date"
                    value={poDueDate}
                    onChange={(e) => setPoDueDate(e.target.value)}
                    className="mt-1 w-full rounded-xl border border-cream-300 px-3 py-2 text-sm outline-none"
                  />
                </label>
              </div>

              <div className="space-y-2">
                <div className="flex items-center justify-between">
                  <span className="text-xs font-bold text-espresso-700 uppercase">
                    Danh sách nguyên liệu nhập ({poItems.length})
                  </span>
                  <button
                    type="button"
                    onClick={() => {
                      const ing = allIngredients[0];
                      if (!ing) return;
                      setPoItems((prev) => [
                        ...prev,
                        {
                          ingredient_id: ing.id,
                          quantity_in_purchase_unit: '1',
                          unit_price: String(ing.last_purchase_price || 0),
                          batch_number: '',
                          expiry_date: '',
                        },
                      ]);
                    }}
                    className="inline-flex items-center gap-1 rounded-xl bg-cream-100 px-3 py-1.5 text-xs font-bold text-espresso-800 hover:bg-cream-200"
                  >
                    <Plus className="h-3.5 w-3.5" /> Thêm dòng
                  </button>
                </div>

                {poItems.map((item, idx) => {
                  const ing = allIngredients.find((i) => i.id === item.ingredient_id);
                  return (
                    <div
                      key={idx}
                      className="grid grid-cols-12 items-end gap-2 rounded-2xl border border-cream-200 bg-cream-50/50 p-3"
                    >
                      <label className="col-span-12 text-[10px] font-bold text-espresso-600 sm:col-span-4">
                        Nguyên liệu
                        <select
                          value={item.ingredient_id}
                          onChange={(e) => {
                            const selected = allIngredients.find((i) => i.id === e.target.value);
                            setPoItems((prev) =>
                              prev.map((row, i) =>
                                i === idx
                                  ? {
                                      ...row,
                                      ingredient_id: e.target.value,
                                      unit_price: String(selected?.last_purchase_price || row.unit_price),
                                    }
                                  : row,
                              ),
                            );
                          }}
                          className="mt-0.5 w-full rounded-lg border border-cream-300 bg-white px-2 py-1.5 text-xs font-semibold"
                        >
                          {allIngredients.map((i) => (
                            <option key={i.id} value={i.id}>
                              {i.name} ({i.purchase_unit})
                            </option>
                          ))}
                        </select>
                      </label>
                      <label className="col-span-4 text-[10px] font-bold text-espresso-600 sm:col-span-2">
                        SL ({ing?.purchase_unit})
                        <input
                          type="number"
                          step="any"
                          min="0.001"
                          value={item.quantity_in_purchase_unit}
                          onChange={(e) =>
                            setPoItems((prev) =>
                              prev.map((row, i) =>
                                i === idx ? { ...row, quantity_in_purchase_unit: e.target.value } : row,
                              ),
                            )
                          }
                          className="mt-0.5 w-full rounded-lg border border-cream-300 bg-white px-2 py-1.5 text-right text-xs font-bold tabular-nums"
                        />
                      </label>
                      <label className="col-span-5 text-[10px] font-bold text-espresso-600 sm:col-span-2">
                        Đơn giá (VNĐ)
                        <input
                          type="number"
                          min="0"
                          value={item.unit_price}
                          onChange={(e) =>
                            setPoItems((prev) =>
                              prev.map((row, i) =>
                                i === idx ? { ...row, unit_price: e.target.value } : row,
                              ),
                            )
                          }
                          className="mt-0.5 w-full rounded-lg border border-cream-300 bg-white px-2 py-1.5 text-right text-xs font-bold tabular-nums"
                        />
                      </label>
                      <label className="col-span-5 text-[10px] font-bold text-espresso-600 sm:col-span-2">
                        Số lô
                        <input
                          value={item.batch_number}
                          onChange={(e) =>
                            setPoItems((prev) =>
                              prev.map((row, i) =>
                                i === idx ? { ...row, batch_number: e.target.value } : row,
                              ),
                            )
                          }
                          placeholder="LOT-..."
                          className="mt-0.5 w-full rounded-lg border border-cream-300 bg-white px-2 py-1.5 text-xs"
                        />
                      </label>
                      <label className="col-span-5 text-[10px] font-bold text-espresso-600 sm:col-span-1">
                        HSD
                        <input
                          type="date"
                          value={item.expiry_date}
                          onChange={(e) =>
                            setPoItems((prev) =>
                              prev.map((row, i) =>
                                i === idx ? { ...row, expiry_date: e.target.value } : row,
                              ),
                            )
                          }
                          className="mt-0.5 w-full rounded-lg border border-cream-300 bg-white px-1 py-1.5 text-[10px]"
                        />
                      </label>
                      <div className="col-span-2 flex justify-end sm:col-span-1">
                        <button
                          type="button"
                          onClick={() => setPoItems((prev) => prev.filter((_, i) => i !== idx))}
                          className="rounded-lg p-1.5 text-rose-500 hover:bg-rose-50"
                        >
                          <Trash2 className="h-4 w-4" />
                        </button>
                      </div>
                    </div>
                  );
                })}
              </div>

              <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
                <label className="text-xs font-bold text-espresso-700">
                  Chiết khấu (VNĐ)
                  <input
                    type="number"
                    min="0"
                    value={poDiscount}
                    onChange={(e) => setPoDiscount(e.target.value)}
                    className="mt-1 w-full rounded-xl border border-cream-300 px-3 py-2 text-sm tabular-nums"
                  />
                </label>
                <label className="text-xs font-bold text-espresso-700">
                  VAT (VNĐ)
                  <input
                    type="number"
                    min="0"
                    value={poVat}
                    onChange={(e) => setPoVat(e.target.value)}
                    className="mt-1 w-full rounded-xl border border-cream-300 px-3 py-2 text-sm tabular-nums"
                  />
                </label>
                <div className="rounded-xl bg-roast-50 px-4 py-2 text-right ring-1 ring-roast-200">
                  <p className="text-[11px] font-semibold text-roast-800">Tổng phiếu nhập</p>
                  <p className="text-lg font-extrabold text-roast-950 tabular-nums">
                    {formatVnd(poTotalPreview)}
                  </p>
                </div>
              </div>

              <label className="block text-xs font-bold text-espresso-700">
                Ghi chú
                <input
                  value={poNotes}
                  onChange={(e) => setPoNotes(e.target.value)}
                  placeholder="Ghi chú giao hàng, hóa đơn đỏ…"
                  className="mt-1 w-full rounded-xl border border-cream-300 px-3 py-2 text-sm"
                />
              </label>
            </div>
            <div className="flex justify-end gap-2 border-t border-cream-200 px-6 py-4">
              <button
                type="button"
                onClick={() => setPoModalOpen(false)}
                className="rounded-xl border border-cream-300 px-4 py-2 text-xs font-bold"
              >
                Đóng
              </button>
              <button
                type="submit"
                disabled={createPoMut.isPending || poItems.length === 0}
                className="rounded-xl bg-roast-600 px-5 py-2 text-xs font-bold text-white"
              >
                Lưu phiếu nháp
              </button>
            </div>
          </form>
        </div>
      )}

      {/* PO DETAIL & RECEIVE MODAL */}
      {poDetailModal && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-4">
          <div className="flex max-h-[90vh] w-full max-w-3xl flex-col overflow-hidden rounded-3xl bg-white shadow-2xl">
            <div className="flex items-center justify-between border-b border-cream-200 px-6 py-4">
              <div>
                <h3 className="text-lg font-bold text-espresso-950">
                  Phiếu nhập {poDetailModal.po_number}
                </h3>
                <p className="text-xs text-espresso-500">
                  {poDetailModal.supplier_code} — {poDetailModal.supplier_name}
                </p>
              </div>
              <button type="button" onClick={() => setPoDetailModal(null)}>
                <X className="h-5 w-5" />
              </button>
            </div>
            <div className="flex-1 space-y-4 overflow-y-auto p-6">
              <div className="flex flex-wrap gap-2 text-xs">
                <span className={`rounded-full px-3 py-1 font-bold ${PO_STATUS_META[poDetailModal.status].badgeClass}`}>
                  {PO_STATUS_META[poDetailModal.status].label}
                </span>
                <span className={`rounded-full px-3 py-1 font-bold ${PO_PAYMENT_STATUS_META[poDetailModal.payment_status].badgeClass}`}>
                  {PO_PAYMENT_STATUS_META[poDetailModal.payment_status].label}
                </span>
                {poDetailModal.due_date && (
                  <span className="rounded-full bg-cream-100 px-3 py-1 font-semibold text-espresso-700">
                    Hạn nợ: {poDetailModal.due_date}
                  </span>
                )}
              </div>

              <div className="overflow-x-auto rounded-xl border border-cream-200">
                <table className="w-full text-left text-xs">
                  <thead className="bg-cream-50 text-[10px] font-bold uppercase text-espresso-600">
                    <tr>
                      <th className="px-3 py-2">Nguyên liệu</th>
                      <th className="px-3 py-2 text-right">SL nhập</th>
                      <th className="px-3 py-2 text-right">Quy đổi</th>
                      <th className="px-3 py-2 text-right">Đơn giá</th>
                      <th className="px-3 py-2 text-right">Thành tiền</th>
                      <th className="px-3 py-2">Lô / HSD</th>
                    </tr>
                  </thead>
                  <tbody className="divide-y divide-cream-100">
                    {poDetailModal.items.map((it) => (
                      <tr key={it.id}>
                        <td className="px-3 py-2 font-semibold">{it.ingredient_name}</td>
                        <td className="px-3 py-2 text-right tabular-nums">
                          {formatQty(it.quantity_in_purchase_unit)} {it.purchase_unit}
                        </td>
                        <td className="px-3 py-2 text-right tabular-nums text-espresso-500">
                          {formatQty(it.base_quantity)} {it.base_unit}
                        </td>
                        <td className="px-3 py-2 text-right tabular-nums">
                          {formatVnd(it.unit_price)}
                        </td>
                        <td className="px-3 py-2 text-right font-bold tabular-nums">
                          {formatVnd(it.line_total)}
                        </td>
                        <td className="px-3 py-2 text-espresso-500">
                          {it.batch_number || '—'} {it.expiry_date ? `/ ${it.expiry_date}` : ''}
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>

              <div className="rounded-2xl bg-cream-50 p-4 text-xs tabular-nums">
                <div className="flex justify-between"><span>Tạm tính:</span><strong>{formatVnd(poDetailModal.subtotal)}</strong></div>
                <div className="flex justify-between"><span>Chiết khấu:</span><span>-{formatVnd(poDetailModal.discount_amount)}</span></div>
                <div className="flex justify-between"><span>VAT:</span><span>+{formatVnd(poDetailModal.vat_amount)}</span></div>
                <div className="mt-1 flex justify-between border-t border-cream-200 pt-1 text-sm font-extrabold">
                  <span>Tổng cộng:</span><span>{formatVnd(poDetailModal.total_amount)}</span>
                </div>
                <div className="flex justify-between text-emerald-700"><span>Đã thanh toán:</span><strong>{formatVnd(poDetailModal.paid_amount)}</strong></div>
                <div className="flex justify-between text-rose-700"><span>Còn nợ:</span><strong>{formatVnd(poDetailModal.remaining_amount)}</strong></div>
              </div>

              {poDetailModal.status === 'draft' && (
                <div className="space-y-3 rounded-2xl border border-emerald-200 bg-emerald-50/50 p-4">
                  <label className="flex cursor-pointer items-center gap-2 text-xs font-bold text-emerald-900">
                    <input
                      type="checkbox"
                      checked={receivePayNow}
                      onChange={(e) => setReceivePayNow(e.target.checked)}
                      className="h-4 w-4 accent-emerald-600"
                    />
                    Thanh toán ngay một phần / toàn bộ khi xác nhận nhập kho
                  </label>
                  {receivePayNow && (
                    <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
                      <label className="text-[11px] font-bold text-espresso-700">
                        Số tiền trả ngay (VNĐ)
                        <input
                          type="number"
                          min="1"
                          max={poDetailModal.total_amount}
                          value={receivePayAmount}
                          onChange={(e) => setReceivePayAmount(e.target.value)}
                          className="mt-1 w-full rounded-lg border border-cream-300 bg-white px-2.5 py-1.5 text-sm font-bold tabular-nums"
                        />
                      </label>
                      <label className="text-[11px] font-bold text-espresso-700">
                        Phương thức
                        <select
                          value={receivePayMethod}
                          onChange={(e) => setReceivePayMethod(e.target.value as PaymentMethod)}
                          className="mt-1 w-full rounded-lg border border-cream-300 bg-white px-2.5 py-1.5 text-xs"
                        >
                          <option value="bank_transfer">Chuyển khoản (VietQR)</option>
                          <option value="cash">Tiền mặt</option>
                          <option value="card">Thẻ</option>
                          <option value="ewallet">Ví điện tử</option>
                        </select>
                      </label>
                      <label className="text-[11px] font-bold text-espresso-700">
                        Nguồn quỹ chi
                        <select
                          value={receiveFundSource}
                          onChange={(e) => setReceiveFundSource(e.target.value as FundSource)}
                          className="mt-1 w-full rounded-lg border border-cream-300 bg-white px-2.5 py-1.5 text-xs"
                        >
                          {Object.entries(FUND_SOURCE_LABELS).map(([k, v]) => (
                            <option key={k} value={k}>
                              {v}
                            </option>
                          ))}
                        </select>
                      </label>
                      {receivePayMethod === 'bank_transfer' &&
                        poDetailModal.supplier_bank_bin &&
                        poDetailModal.supplier_bank_account_no && (
                          <div className="sm:col-span-3 flex justify-center">
                            <img
                              src={
                                buildVietQrPreviewUrl({
                                  bankBin: poDetailModal.supplier_bank_bin,
                                  accountNo: poDetailModal.supplier_bank_account_no,
                                  accountName: poDetailModal.supplier_bank_account_name,
                                  amount: Number(receivePayAmount) || 0,
                                  addInfo: `TT ${poDetailModal.po_number}`,
                                }) ?? ''
                              }
                              alt="VietQR NCC"
                              className="h-44 rounded-xl border border-cream-200 bg-white p-1"
                            />
                          </div>
                        )}
                    </div>
                  )}
                </div>
              )}

              {poDetailModal.payments.length > 0 && (
                <div>
                  <h4 className="mb-2 text-xs font-bold text-espresso-700 uppercase">Lịch sử thanh toán</h4>
                  <div className="space-y-1.5 text-xs">
                    {poDetailModal.payments.map((p) => (
                      <div key={p.id} className="flex items-center justify-between rounded-xl bg-cream-50 px-3 py-2 ring-1 ring-cream-200">
                        <div>
                          <p className="font-bold text-emerald-700 tabular-nums">{formatVnd(p.amount)}</p>
                          <p className="text-[11px] text-espresso-500">
                            {formatDateTimeVN(p.paid_at)} · {FUND_SOURCE_LABELS[p.fund_source]}
                          </p>
                        </div>
                        <span className="text-[11px] text-espresso-600">{p.reference_code || p.note || '—'}</span>
                      </div>
                    ))}
                  </div>
                </div>
              )}
            </div>
            <div className="flex flex-wrap justify-between gap-2 border-t border-cream-200 px-6 py-4">
              {poDetailModal.status === 'draft' ? (
                <button
                  type="button"
                  disabled={cancelPoMut.isPending}
                  onClick={() => cancelPoMut.mutate(poDetailModal.id)}
                  className="rounded-xl border border-rose-300 bg-rose-50 px-4 py-2 text-xs font-bold text-rose-700"
                >
                  Hủy phiếu nháp
                </button>
              ) : (
                <span />
              )}
              <div className="flex gap-2">
                <button
                  type="button"
                  onClick={() => setPoDetailModal(null)}
                  className="rounded-xl border border-cream-300 px-4 py-2 text-xs font-bold"
                >
                  Đóng
                </button>
                {poDetailModal.status === 'draft' && (
                  <button
                    type="button"
                    disabled={receivePoMut.isPending}
                    onClick={() => receivePoMut.mutate(poDetailModal)}
                    className="rounded-xl bg-emerald-600 px-5 py-2 text-xs font-bold text-white hover:bg-emerald-700"
                  >
                    Xác nhận nhập kho (cập nhật WAC)
                  </button>
                )}
              </div>
            </div>
          </div>
        </div>
      )}

      {/* STOCKTAKE DETAIL MODAL */}
      {stDetailModal && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-4">
          <div className="w-full max-w-2xl overflow-hidden rounded-3xl bg-white shadow-2xl">
            <div className="flex items-center justify-between border-b border-cream-200 px-6 py-4">
              <div>
                <h3 className="text-lg font-bold text-espresso-950">
                  Phiếu kiểm kho {stDetailModal.stocktake_code}
                </h3>
                <p className="text-xs text-espresso-500">
                  {formatDateTimeVN(stDetailModal.created_at)} · {stDetailModal.created_by_name ?? '—'}
                </p>
              </div>
              <button type="button" onClick={() => setStDetailModal(null)}>
                <X className="h-5 w-5" />
              </button>
            </div>
            <div className="max-h-[65vh] overflow-y-auto p-6">
              <table className="w-full text-left text-xs">
                <thead className="border-b border-cream-200 bg-cream-50 text-[10px] font-bold uppercase text-espresso-600">
                  <tr>
                    <th className="px-3 py-2">Nguyên liệu</th>
                    <th className="px-3 py-2 text-right">Lý thuyết</th>
                    <th className="px-3 py-2 text-right">Thực tế</th>
                    <th className="px-3 py-2 text-right">Chênh lệch</th>
                    <th className="px-3 py-2 text-right">Giá trị</th>
                  </tr>
                </thead>
                <tbody className="divide-y divide-cream-100">
                  {stDetailModal.items.map((it) => (
                    <tr key={it.id}>
                      <td className="px-3 py-2 font-semibold">{it.ingredient_name}</td>
                      <td className="px-3 py-2 text-right tabular-nums">{formatQty(it.theoretical_stock)} {it.base_unit}</td>
                      <td className="px-3 py-2 text-right font-bold tabular-nums">{formatQty(it.actual_stock)} {it.base_unit}</td>
                      <td className={`px-3 py-2 text-right font-bold tabular-nums ${it.variance_qty < 0 ? 'text-rose-700' : 'text-emerald-700'}`}>
                        {it.variance_qty > 0 ? '+' : ''}{formatQty(it.variance_qty)}
                      </td>
                      <td className={`px-3 py-2 text-right font-bold tabular-nums ${it.variance_value < 0 ? 'text-rose-700' : 'text-emerald-700'}`}>
                        {it.variance_value > 0 ? '+' : ''}{formatVnd(it.variance_value)}
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
            <div className="flex items-center justify-between border-t border-cream-200 px-6 py-4 text-sm font-extrabold">
              <span>Tổng giá trị chênh lệch:</span>
              <span className={stDetailModal.total_variance_value < 0 ? 'text-rose-700' : 'text-emerald-700'}>
                {stDetailModal.total_variance_value > 0 ? '+' : ''}{formatVnd(stDetailModal.total_variance_value)}
              </span>
            </div>
          </div>
        </div>
      )}

      {/* BOM MODAL */}
      <RecipeBomModal
        productId={bomTarget?.id ?? null}
        productName={bomTarget?.name}
        onClose={() => setBomTarget(null)}
        onSaved={refreshAll}
      />
    </div>
  );
}
