import { useState, type FormEvent } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import {
  Edit2,
  FlaskConical,
  Loader2,
  Plus,
  Search,
  Trash2,
  X,
} from 'lucide-react';
import { api } from '../api/client';
import { useAuth } from '../contexts/AuthContext';
import { RecipeBomModal } from '../components/RecipeBomModal';
import type {
  Category,
  ModifierGroup,
  ModifierOptionInput,
  Product,
  ProductStatus,
  ProductVariantInput,
  SelectionType,
} from '../types';
import {
  PRODUCT_STATUS_META,
  formatVnd,
  isManagementRole,
} from '../utils/format';

type TabId = 'products' | 'categories' | 'modifiers';

export function MenuPage() {
  const { user } = useAuth();
  const canManage = user ? isManagementRole(user.role) : false;
  const canToggleStock = user
    ? ['admin', 'manager', 'barista'].includes(user.role)
    : false;
  const queryClient = useQueryClient();

  const [tab, setTab] = useState<TabId>('products');
  const [search, setSearch] = useState('');
  const [catFilter, setCatFilter] = useState('');
  const [feedback, setFeedback] = useState<{ kind: 'success' | 'error'; text: string } | null>(null);

  // Category modal state
  const [catModal, setCatModal] = useState<{ open: boolean; editing: Category | null }>({
    open: false,
    editing: null,
  });
  const [catName, setCatName] = useState('');
  const [catDesc, setCatDesc] = useState('');
  const [catOrder, setCatOrder] = useState(0);
  const [catActive, setCatActive] = useState(true);

  // Product modal state
  const [prodModal, setProdModal] = useState<{ open: boolean; editing: Product | null }>({
    open: false,
    editing: null,
  });
  const [pCatId, setPCatId] = useState('');
  const [pSku, setPSku] = useState('');
  const [pName, setPName] = useState('');
  const [pDesc, setPDesc] = useState('');
  const [pBasePrice, setPBasePrice] = useState(35000);
  const [pStatus, setPStatus] = useState<ProductStatus>('available');
  const [pOrder, setPOrder] = useState(0);
  const [pVariants, setPVariants] = useState<ProductVariantInput[]>([]);
  const [pModGroupIds, setPModGroupIds] = useState<string[]>([]);

  // Modifier group modal state
  const [modModal, setModModal] = useState<{ open: boolean; editing: ModifierGroup | null }>({
    open: false,
    editing: null,
  });
  const [mName, setMName] = useState('');
  const [mType, setMType] = useState<SelectionType>('single');
  const [mRequired, setMRequired] = useState(false);
  const [mOrder, setMOrder] = useState(0);
  const [mOptions, setMOptions] = useState<ModifierOptionInput[]>([]);
  const [bomProduct, setBomProduct] = useState<{ id: string; name: string } | null>(null);

  const { data: categories = [], isLoading: catsLoading } = useQuery({
    queryKey: ['categories'],
    queryFn: () => api.listCategories(true),
  });

  const { data: products = [], isLoading: prodsLoading } = useQuery({
    queryKey: ['products', catFilter, search],
    queryFn: () =>
      api.listProducts({
        category_id: catFilter || undefined,
        search: search || undefined,
      }),
  });

  const { data: modGroups = [], isLoading: modsLoading } = useQuery({
    queryKey: ['modifier-groups'],
    queryFn: api.listModifierGroups,
  });

  const refresh = () => {
    void queryClient.invalidateQueries({ queryKey: ['categories'] });
    void queryClient.invalidateQueries({ queryKey: ['products'] });
    void queryClient.invalidateQueries({ queryKey: ['modifier-groups'] });
    void queryClient.invalidateQueries({ queryKey: ['pos-menu'] });
    void queryClient.invalidateQueries({ queryKey: ['overview'] });
  };

  const toggleStatusMut = useMutation({
    mutationFn: ({ id, status }: { id: string; status: ProductStatus }) =>
      api.updateProductStatus(id, status),
    onSuccess: (p) => {
      setFeedback({
        kind: 'success',
        text: `Đã chuyển "${p.name}" sang trạng thái ${PRODUCT_STATUS_META[p.status].label}.`,
      });
      refresh();
    },
    onError: (err) => {
      setFeedback({
        kind: 'error',
        text: err instanceof Error ? err.message : 'Đổi trạng thái thất bại.',
      });
    },
  });

  const saveCatMut = useMutation({
    mutationFn: async () => {
      if (catModal.editing) {
        return api.updateCategory(catModal.editing.id, {
          name: catName,
          description: catDesc,
          sort_order: catOrder,
          is_active: catActive,
        });
      }
      return api.createCategory({
        name: catName,
        description: catDesc,
        sort_order: catOrder,
        is_active: catActive,
      });
    },
    onSuccess: () => {
      setCatModal({ open: false, editing: null });
      setFeedback({ kind: 'success', text: 'Đã lưu danh mục thành công.' });
      refresh();
    },
    onError: (err) => {
      setFeedback({
        kind: 'error',
        text: err instanceof Error ? err.message : 'Lưu danh mục thất bại.',
      });
    },
  });

  const delCatMut = useMutation({
    mutationFn: (id: string) => api.deleteCategory(id),
    onSuccess: () => {
      setFeedback({ kind: 'success', text: 'Đã xóa danh mục.' });
      refresh();
    },
    onError: (err) => {
      setFeedback({
        kind: 'error',
        text: err instanceof Error ? err.message : 'Không thể xóa danh mục.',
      });
    },
  });

  const saveProdMut = useMutation({
    mutationFn: async () => {
      const payload = {
        category_id: pCatId,
        sku: pSku,
        name: pName,
        description: pDesc,
        base_price: pBasePrice,
        status: pStatus,
        sort_order: pOrder,
        variants: pVariants.filter((v) => v.name.trim()),
        modifier_group_ids: pModGroupIds,
      };
      if (prodModal.editing) {
        return api.updateProduct(prodModal.editing.id, payload);
      }
      return api.createProduct(payload);
    },
    onSuccess: () => {
      setProdModal({ open: false, editing: null });
      setFeedback({ kind: 'success', text: 'Đã lưu món uống thành công.' });
      refresh();
    },
    onError: (err) => {
      setFeedback({
        kind: 'error',
        text: err instanceof Error ? err.message : 'Lưu món thất bại.',
      });
    },
  });

  const saveModMut = useMutation({
    mutationFn: async () => {
      const payload = {
        name: mName,
        selection_type: mType,
        is_required: mRequired,
        sort_order: mOrder,
        options: mOptions.filter((o) => o.name.trim()),
      };
      if (modModal.editing) {
        return api.updateModifierGroup(modModal.editing.id, payload);
      }
      return api.createModifierGroup(payload);
    },
    onSuccess: () => {
      setModModal({ open: false, editing: null });
      setFeedback({ kind: 'success', text: 'Đã lưu nhóm tùy chọn thành công.' });
      refresh();
    },
    onError: (err) => {
      setFeedback({
        kind: 'error',
        text: err instanceof Error ? err.message : 'Lưu nhóm tùy chọn thất bại.',
      });
    },
  });

  const delModMut = useMutation({
    mutationFn: (id: string) => api.deleteModifierGroup(id),
    onSuccess: () => {
      setFeedback({ kind: 'success', text: 'Đã xóa nhóm tùy chọn.' });
      refresh();
    },
    onError: (err) => {
      setFeedback({
        kind: 'error',
        text: err instanceof Error ? err.message : 'Xóa nhóm tùy chọn thất bại.',
      });
    },
  });

  const openEditProduct = (p: Product | null) => {
    if (p) {
      setPCatId(p.category_id);
      setPSku(p.sku);
      setPName(p.name);
      setPDesc(p.description);
      setPBasePrice(p.base_price);
      setPStatus(p.status);
      setPOrder(p.sort_order);
      setPVariants(
        p.variants.map((v) => ({
          id: v.id,
          name: v.name,
          price_adjustment: v.price_adjustment,
          is_default: v.is_default,
          sort_order: v.sort_order,
        })),
      );
      setPModGroupIds(p.modifier_group_ids);
    } else {
      setPCatId(categories[0]?.id ?? '');
      setPSku('');
      setPName('');
      setPDesc('');
      setPBasePrice(35000);
      setPStatus('available');
      setPOrder(products.length + 1);
      setPVariants([
        { name: 'Size S', price_adjustment: 0, is_default: true, sort_order: 1 },
        { name: 'Size M', price_adjustment: 6000, is_default: false, sort_order: 2 },
        { name: 'Size L', price_adjustment: 12000, is_default: false, sort_order: 3 },
      ]);
      setPModGroupIds(modGroups.map((g) => g.id));
    }
    setProdModal({ open: true, editing: p });
  };

  const openEditModGroup = (g: ModifierGroup | null) => {
    if (g) {
      setMName(g.name);
      setMType(g.selection_type);
      setMRequired(g.is_required);
      setMOrder(g.sort_order);
      setMOptions(
        g.options.map((o) => ({
          id: o.id,
          name: o.name,
          price_adjustment: o.price_adjustment,
          is_available: o.is_available,
          sort_order: o.sort_order,
        })),
      );
    } else {
      setMName('');
      setMType('multiple');
      setMRequired(false);
      setMOrder(modGroups.length + 1);
      setMOptions([{ name: '', price_adjustment: 0, is_available: true, sort_order: 1 }]);
    }
    setModModal({ open: true, editing: g });
  };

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
          {[
            { id: 'products' as const, label: `Món uống (${products.length})` },
            { id: 'categories' as const, label: `Danh mục (${categories.length})` },
            { id: 'modifiers' as const, label: `Tùy chọn & Topping (${modGroups.length})` },
          ].map((t) => (
            <button
              key={t.id}
              type="button"
              onClick={() => setTab(t.id)}
              className={`rounded-xl px-4 py-2 text-xs font-bold transition ${
                tab === t.id
                  ? 'bg-espresso-900 text-cream-50'
                  : 'text-espresso-600 hover:text-espresso-950'
              }`}
            >
              {t.label}
            </button>
          ))}
        </div>

        {canManage && tab === 'products' && (
          <button
            type="button"
            onClick={() => openEditProduct(null)}
            className="inline-flex items-center gap-1.5 rounded-xl bg-roast-600 px-4 py-2.5 text-xs font-bold text-white shadow-xs hover:bg-roast-700"
          >
            <Plus className="h-4 w-4" />
            Thêm món mới
          </button>
        )}
        {canManage && tab === 'categories' && (
          <button
            type="button"
            onClick={() => {
              setCatName('');
              setCatDesc('');
              setCatOrder(categories.length + 1);
              setCatActive(true);
              setCatModal({ open: true, editing: null });
            }}
            className="inline-flex items-center gap-1.5 rounded-xl bg-roast-600 px-4 py-2.5 text-xs font-bold text-white shadow-xs hover:bg-roast-700"
          >
            <Plus className="h-4 w-4" />
            Thêm danh mục
          </button>
        )}
        {canManage && tab === 'modifiers' && (
          <button
            type="button"
            onClick={() => openEditModGroup(null)}
            className="inline-flex items-center gap-1.5 rounded-xl bg-roast-600 px-4 py-2.5 text-xs font-bold text-white shadow-xs hover:bg-roast-700"
          >
            <Plus className="h-4 w-4" />
            Thêm nhóm tùy chọn
          </button>
        )}
      </div>

      {/* PRODUCTS TAB */}
      {tab === 'products' && (
        <div className="space-y-4">
          <div className="flex flex-col gap-3 rounded-2xl border border-cream-200 bg-white p-4 shadow-xs sm:flex-row">
            <div className="relative flex-1">
              <Search className="pointer-events-none absolute top-1/2 left-3.5 h-4 w-4 -translate-y-1/2 text-espresso-400" />
              <input
                type="text"
                value={search}
                onChange={(e) => setSearch(e.target.value)}
                placeholder="Tìm theo tên món hoặc mã SKU…"
                className="w-full rounded-xl border border-cream-200 bg-cream-50/60 py-2.5 pr-4 pl-10 text-sm outline-none focus:border-roast-500 focus:bg-white"
              />
            </div>
            <select
              value={catFilter}
              onChange={(e) => setCatFilter(e.target.value)}
              className="rounded-xl border border-cream-200 bg-cream-50/60 px-3 py-2.5 text-sm font-semibold text-espresso-800 outline-none sm:w-56"
            >
              <option value="">Tất cả danh mục</option>
              {categories.map((c) => (
                <option key={c.id} value={c.id}>
                  {c.name}
                </option>
              ))}
            </select>
          </div>

          <div className="overflow-hidden rounded-2xl border border-cream-200 bg-white shadow-xs">
            <div className="overflow-x-auto">
              <table className="w-full min-w-[720px] text-left text-sm">
                <thead className="border-b border-cream-200 bg-cream-50 text-[11px] font-bold tracking-wider text-espresso-600 uppercase">
                  <tr>
                    <th className="px-4 py-3">SKU</th>
                    <th className="px-4 py-3">Tên món</th>
                    <th className="px-4 py-3">Danh mục</th>
                    <th className="px-4 py-3">Giá cơ bản</th>
                    <th className="px-4 py-3">Size / Biến thể</th>
                    <th className="px-4 py-3">Trạng thái</th>
                    <th className="px-4 py-3 text-right">Thao tác</th>
                  </tr>
                </thead>
                <tbody className="divide-y divide-cream-100">
                  {prodsLoading ? (
                    <tr>
                      <td colSpan={7} className="px-4 py-12 text-center text-espresso-500">
                        <Loader2 className="mr-2 inline h-4 w-4 animate-spin" />
                        Đang tải…
                      </td>
                    </tr>
                  ) : products.length === 0 ? (
                    <tr>
                      <td colSpan={7} className="px-4 py-12 text-center text-espresso-500">
                        Chưa có món nào khớp bộ lọc.
                      </td>
                    </tr>
                  ) : (
                    products.map((p) => (
                      <tr key={p.id} className="hover:bg-cream-50/60">
                        <td className="px-4 py-3 font-mono text-xs font-semibold text-espresso-600">
                          {p.sku}
                        </td>
                        <td className="px-4 py-3">
                          <p className="font-bold text-espresso-950">{p.name}</p>
                          {p.description && (
                            <p className="max-w-xs truncate text-xs text-espresso-500">
                              {p.description}
                            </p>
                          )}
                        </td>
                        <td className="px-4 py-3 text-xs font-medium text-espresso-700">
                          {p.category_name}
                        </td>
                        <td className="px-4 py-3 font-bold text-roast-700 tabular-nums">
                          {formatVnd(p.base_price)}
                        </td>
                        <td className="px-4 py-3 text-xs text-espresso-600">
                          {p.variants.length > 0
                            ? p.variants
                                .map(
                                  (v) =>
                                    `${v.name}${v.price_adjustment > 0 ? ` (+${v.price_adjustment / 1000}k)` : ''}`,
                                )
                                .join(', ')
                            : 'Tiêu chuẩn'}
                        </td>
                        <td className="px-4 py-3">
                          <span
                            className={`inline-flex rounded-full px-2.5 py-0.5 text-[11px] font-bold ${PRODUCT_STATUS_META[p.status].badgeClass}`}
                          >
                            {PRODUCT_STATUS_META[p.status].label}
                          </span>
                        </td>
                        <td className="px-4 py-3">
                          <div className="flex items-center justify-end gap-2">
                            {canToggleStock && p.status !== 'inactive' && (
                              <button
                                type="button"
                                onClick={() =>
                                  toggleStatusMut.mutate({
                                    id: p.id,
                                    status:
                                      p.status === 'available'
                                        ? 'out_of_stock'
                                        : 'available',
                                  })
                                }
                                className={`rounded-lg px-2.5 py-1 text-[11px] font-bold transition ${
                                  p.status === 'available'
                                    ? 'bg-amber-50 text-amber-800 ring-1 ring-amber-200 hover:bg-amber-100'
                                    : 'bg-emerald-50 text-emerald-700 ring-1 ring-emerald-200 hover:bg-emerald-100'
                                }`}
                              >
                                {p.status === 'available' ? 'Báo hết' : 'Mở bán'}
                              </button>
                            )}
                            {canManage && (
                              <button
                                type="button"
                                onClick={() => setBomProduct({ id: p.id, name: p.name })}
                                className="inline-flex items-center gap-1 rounded-lg bg-roast-50 px-2.5 py-1 text-[11px] font-bold text-roast-800 ring-1 ring-roast-200 hover:bg-roast-100"
                                title="Công thức định mức & Giá vốn (BOM)"
                              >
                                <FlaskConical className="h-3.5 w-3.5" />
                                Công thức
                              </button>
                            )}
                            {canManage && (
                              <button
                                type="button"
                                onClick={() => openEditProduct(p)}
                                className="rounded-lg border border-cream-300 bg-white p-1.5 text-espresso-700 hover:bg-cream-100"
                                title="Sửa món"
                              >
                                <Edit2 className="h-3.5 w-3.5" />
                              </button>
                            )}
                          </div>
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

      {/* CATEGORIES TAB */}
      {tab === 'categories' && (
        <div className="grid grid-cols-1 gap-4 sm:grid-cols-2 lg:grid-cols-3">
          {catsLoading ? (
            <Loader2 className="h-5 w-5 animate-spin text-roast-600" />
          ) : (
            categories.map((c) => (
              <div
                key={c.id}
                className="flex flex-col justify-between rounded-2xl border border-cream-200 bg-white p-5 shadow-xs"
              >
                <div>
                  <div className="flex items-start justify-between gap-2">
                    <h3 className="text-base font-bold text-espresso-950">{c.name}</h3>
                    <span
                      className={`rounded-full px-2.5 py-0.5 text-[10px] font-bold ${
                        c.is_active
                          ? 'bg-emerald-50 text-emerald-700 ring-1 ring-emerald-200'
                          : 'bg-slate-100 text-slate-600'
                      }`}
                    >
                      {c.is_active ? 'Hiển thị' : 'Đang ẩn'}
                    </span>
                  </div>
                  <p className="mt-1 text-xs text-espresso-500">
                    {c.description || 'Không có mô tả'}
                  </p>
                  <p className="mt-2 text-[11px] font-medium text-espresso-400">
                    Thứ tự: {c.sort_order}
                  </p>
                </div>
                {canManage && (
                  <div className="mt-4 flex items-center justify-end gap-2 border-t border-cream-100 pt-3">
                    <button
                      type="button"
                      onClick={() => {
                        setCatName(c.name);
                        setCatDesc(c.description);
                        setCatOrder(c.sort_order);
                        setCatActive(c.is_active);
                        setCatModal({ open: true, editing: c });
                      }}
                      className="rounded-lg border border-cream-300 px-3 py-1.5 text-xs font-semibold text-espresso-800 hover:bg-cream-100"
                    >
                      Chỉnh sửa
                    </button>
                    <button
                      type="button"
                      onClick={() => delCatMut.mutate(c.id)}
                      className="rounded-lg border border-rose-200 bg-rose-50 px-2.5 py-1.5 text-rose-600 hover:bg-rose-100"
                    >
                      <Trash2 className="h-3.5 w-3.5" />
                    </button>
                  </div>
                )}
              </div>
            ))
          )}
        </div>
      )}

      {/* MODIFIERS TAB */}
      {tab === 'modifiers' && (
        <div className="grid grid-cols-1 gap-4 md:grid-cols-2">
          {modsLoading ? (
            <Loader2 className="h-5 w-5 animate-spin text-roast-600" />
          ) : (
            modGroups.map((g) => (
              <div
                key={g.id}
                className="rounded-2xl border border-cream-200 bg-white p-5 shadow-xs"
              >
                <div className="flex items-start justify-between gap-3">
                  <div>
                    <h3 className="text-base font-bold text-espresso-950">{g.name}</h3>
                    <p className="mt-0.5 text-xs text-espresso-500">
                      {g.selection_type === 'single' ? 'Chọn 1' : 'Chọn nhiều'}
                      {g.is_required ? ' · Bắt buộc' : ' · Không bắt buộc'}
                    </p>
                  </div>
                  {canManage && (
                    <div className="flex gap-1.5">
                      <button
                        type="button"
                        onClick={() => openEditModGroup(g)}
                        className="rounded-lg border border-cream-300 p-1.5 text-espresso-700 hover:bg-cream-100"
                      >
                        <Edit2 className="h-3.5 w-3.5" />
                      </button>
                      <button
                        type="button"
                        onClick={() => delModMut.mutate(g.id)}
                        className="rounded-lg border border-rose-200 bg-rose-50 p-1.5 text-rose-600 hover:bg-rose-100"
                      >
                        <Trash2 className="h-3.5 w-3.5" />
                      </button>
                    </div>
                  )}
                </div>

                <div className="mt-3 flex flex-wrap gap-2">
                  {g.options.map((o) => (
                    <span
                      key={o.id}
                      className={`rounded-xl px-3 py-1.5 text-xs font-medium ring-1 ${
                        o.is_available
                          ? 'bg-cream-50 text-espresso-800 ring-cream-200'
                          : 'bg-cream-100 text-espresso-400 line-through ring-cream-200'
                      }`}
                    >
                      {o.name}
                      {o.price_adjustment > 0 && (
                        <strong className="ml-1 text-roast-700 tabular-nums">
                          +{formatVnd(o.price_adjustment)}
                        </strong>
                      )}
                    </span>
                  ))}
                </div>
              </div>
            ))
          )}
        </div>
      )}

      {/* CATEGORY MODAL */}
      {catModal.open && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/55 p-4">
          <form
            onSubmit={(e: FormEvent) => {
              e.preventDefault();
              saveCatMut.mutate();
            }}
            className="w-full max-w-md space-y-4 rounded-3xl bg-white p-6 shadow-2xl"
          >
            <h3 className="text-lg font-bold text-espresso-950">
              {catModal.editing ? 'Cập nhật danh mục' : 'Thêm danh mục'}
            </h3>
            <div>
              <label className="mb-1 block text-xs font-bold text-espresso-700">Tên danh mục</label>
              <input
                required
                type="text"
                value={catName}
                onChange={(e) => setCatName(e.target.value)}
                className="w-full rounded-xl border border-cream-300 px-3 py-2 text-sm outline-none focus:border-roast-500"
              />
            </div>
            <div>
              <label className="mb-1 block text-xs font-bold text-espresso-700">Mô tả</label>
              <input
                type="text"
                value={catDesc}
                onChange={(e) => setCatDesc(e.target.value)}
                className="w-full rounded-xl border border-cream-300 px-3 py-2 text-sm outline-none"
              />
            </div>
            <div className="flex items-center justify-between gap-4">
              <div className="w-28">
                <label className="mb-1 block text-xs font-bold text-espresso-700">Thứ tự</label>
                <input
                  type="number"
                  value={catOrder}
                  onChange={(e) => setCatOrder(Number(e.target.value) || 0)}
                  className="w-full rounded-xl border border-cream-300 px-3 py-2 text-sm"
                />
              </div>
              <label className="mt-5 inline-flex items-center gap-2 text-xs font-semibold text-espresso-800">
                <input
                  type="checkbox"
                  checked={catActive}
                  onChange={(e) => setCatActive(e.target.checked)}
                />
                Hiển thị trên POS
              </label>
            </div>
            <div className="flex justify-end gap-2 pt-2">
              <button
                type="button"
                onClick={() => setCatModal({ open: false, editing: null })}
                className="rounded-xl border border-cream-300 px-4 py-2 text-xs font-bold text-espresso-700"
              >
                Hủy
              </button>
              <button
                type="submit"
                disabled={saveCatMut.isPending}
                className="rounded-xl bg-espresso-900 px-5 py-2 text-xs font-bold text-cream-50"
              >
                Lưu danh mục
              </button>
            </div>
          </form>
        </div>
      )}

      {/* PRODUCT MODAL */}
      {prodModal.open && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/55 p-4">
          <form
            onSubmit={(e: FormEvent) => {
              e.preventDefault();
              saveProdMut.mutate();
            }}
            className="flex max-h-[90vh] w-full max-w-2xl flex-col overflow-hidden rounded-3xl bg-white shadow-2xl"
          >
            <div className="flex items-center justify-between border-b border-cream-200 px-6 py-4">
              <h3 className="text-lg font-bold text-espresso-950">
                {prodModal.editing ? 'Chỉnh sửa món uống' : 'Thêm món uống mới'}
              </h3>
              <button type="button" onClick={() => setProdModal({ open: false, editing: null })}>
                <X className="h-5 w-5 text-espresso-500" />
              </button>
            </div>

            <div className="flex-1 space-y-4 overflow-y-auto p-6">
              <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
                <div>
                  <label className="mb-1 block text-xs font-bold text-espresso-700">Mã SKU</label>
                  <input
                    required
                    type="text"
                    value={pSku}
                    onChange={(e) => setPSku(e.target.value.toUpperCase())}
                    placeholder="VD: CF05"
                    className="w-full rounded-xl border border-cream-300 px-3 py-2 font-mono text-sm uppercase outline-none focus:border-roast-500"
                  />
                </div>
                <div className="sm:col-span-2">
                  <label className="mb-1 block text-xs font-bold text-espresso-700">Tên món</label>
                  <input
                    required
                    type="text"
                    value={pName}
                    onChange={(e) => setPName(e.target.value)}
                    placeholder="VD: Cà phê trứng"
                    className="w-full rounded-xl border border-cream-300 px-3 py-2 text-sm outline-none focus:border-roast-500"
                  />
                </div>
              </div>

              <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
                <div>
                  <label className="mb-1 block text-xs font-bold text-espresso-700">Danh mục</label>
                  <select
                    required
                    value={pCatId}
                    onChange={(e) => setPCatId(e.target.value)}
                    className="w-full rounded-xl border border-cream-300 px-3 py-2 text-sm outline-none"
                  >
                    {categories.map((c) => (
                      <option key={c.id} value={c.id}>
                        {c.name}
                      </option>
                    ))}
                  </select>
                </div>
                <div>
                  <label className="mb-1 block text-xs font-bold text-espresso-700">
                    Giá cơ bản (VNĐ)
                  </label>
                  <input
                    required
                    type="number"
                    min={0}
                    step={1000}
                    value={pBasePrice}
                    onChange={(e) => setPBasePrice(Math.max(0, Number(e.target.value) || 0))}
                    className="w-full rounded-xl border border-cream-300 px-3 py-2 text-sm font-bold tabular-nums outline-none"
                  />
                </div>
                <div>
                  <label className="mb-1 block text-xs font-bold text-espresso-700">Trạng thái</label>
                  <select
                    value={pStatus}
                    onChange={(e) => setPStatus(e.target.value as ProductStatus)}
                    className="w-full rounded-xl border border-cream-300 px-3 py-2 text-sm outline-none"
                  >
                    <option value="available">Đang bán</option>
                    <option value="out_of_stock">Tạm hết</option>
                    <option value="inactive">Ngừng bán</option>
                  </select>
                </div>
              </div>

              <div>
                <label className="mb-1 block text-xs font-bold text-espresso-700">Mô tả ngắn</label>
                <input
                  type="text"
                  value={pDesc}
                  onChange={(e) => setPDesc(e.target.value)}
                  className="w-full rounded-xl border border-cream-300 px-3 py-2 text-sm outline-none"
                />
              </div>

              {/* Variants */}
              <div className="rounded-2xl bg-cream-50 p-4 ring-1 ring-cream-200">
                <div className="mb-2.5 flex items-center justify-between">
                  <p className="text-xs font-bold text-espresso-800 uppercase">Size / Biến thể</p>
                  <button
                    type="button"
                    onClick={() =>
                      setPVariants((prev) => [
                        ...prev,
                        {
                          name: '',
                          price_adjustment: 0,
                          is_default: prev.length === 0,
                          sort_order: prev.length + 1,
                        },
                      ])
                    }
                    className="inline-flex items-center gap-1 rounded-lg bg-espresso-900 px-2.5 py-1 text-[11px] font-bold text-cream-50"
                  >
                    <Plus className="h-3 w-3" /> Thêm Size
                  </button>
                </div>
                <div className="space-y-2">
                  {pVariants.map((v, idx) => (
                    <div key={idx} className="flex flex-wrap items-center gap-2">
                      <input
                        type="text"
                        value={v.name}
                        onChange={(e) =>
                          setPVariants((prev) =>
                            prev.map((x, i) => (i === idx ? { ...x, name: e.target.value } : x)),
                          )
                        }
                        placeholder="Size S / M / L"
                        className="flex-1 rounded-lg border border-cream-300 bg-white px-2.5 py-1.5 text-xs outline-none"
                      />
                      <input
                        type="number"
                        step={1000}
                        value={v.price_adjustment}
                        onChange={(e) =>
                          setPVariants((prev) =>
                            prev.map((x, i) =>
                              i === idx
                                ? { ...x, price_adjustment: Number(e.target.value) || 0 }
                                : x,
                            ),
                          )
                        }
                        placeholder="+VNĐ"
                        className="w-28 rounded-lg border border-cream-300 bg-white px-2.5 py-1.5 text-xs font-bold tabular-nums outline-none"
                      />
                      <label className="inline-flex items-center gap-1 text-[11px] text-espresso-700">
                        <input
                          type="radio"
                          checked={v.is_default}
                          onChange={() =>
                            setPVariants((prev) =>
                              prev.map((x, i) => ({ ...x, is_default: i === idx })),
                            )
                          }
                        />
                        Mặc định
                      </label>
                      <button
                        type="button"
                        onClick={() => setPVariants((prev) => prev.filter((_, i) => i !== idx))}
                        className="rounded-lg p-1 text-rose-500 hover:bg-rose-50"
                      >
                        <Trash2 className="h-3.5 w-3.5" />
                      </button>
                    </div>
                  ))}
                </div>
              </div>

              {/* Linked Modifier Groups */}
              <div>
                <p className="mb-2 text-xs font-bold text-espresso-800 uppercase">
                  Nhóm tùy chọn áp dụng
                </p>
                <div className="flex flex-wrap gap-2">
                  {modGroups.map((g) => {
                    const active = pModGroupIds.includes(g.id);
                    return (
                      <button
                        key={g.id}
                        type="button"
                        onClick={() =>
                          setPModGroupIds((prev) =>
                            active ? prev.filter((id) => id !== g.id) : [...prev, g.id],
                          )
                        }
                        className={`rounded-xl border px-3 py-1.5 text-xs font-semibold transition ${
                          active
                            ? 'border-roast-500 bg-roast-50 text-roast-900'
                            : 'border-cream-300 bg-white text-espresso-600'
                        }`}
                      >
                        {g.name}
                      </button>
                    );
                  })}
                </div>
              </div>
            </div>

            <div className="flex justify-end gap-2 border-t border-cream-200 px-6 py-4">
              <button
                type="button"
                onClick={() => setProdModal({ open: false, editing: null })}
                className="rounded-xl border border-cream-300 px-4 py-2 text-xs font-bold text-espresso-700"
              >
                Hủy
              </button>
              <button
                type="submit"
                disabled={saveProdMut.isPending}
                className="rounded-xl bg-roast-600 px-5 py-2 text-xs font-bold text-white"
              >
                Lưu món
              </button>
            </div>
          </form>
        </div>
      )}

      {/* MODIFIER GROUP MODAL */}
      {modModal.open && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/55 p-4">
          <form
            onSubmit={(e: FormEvent) => {
              e.preventDefault();
              saveModMut.mutate();
            }}
            className="flex max-h-[90vh] w-full max-w-lg flex-col overflow-hidden rounded-3xl bg-white shadow-2xl"
          >
            <div className="flex items-center justify-between border-b border-cream-200 px-6 py-4">
              <h3 className="text-lg font-bold text-espresso-950">
                {modModal.editing ? 'Chỉnh sửa nhóm tùy chọn' : 'Thêm nhóm tùy chọn'}
              </h3>
              <button type="button" onClick={() => setModModal({ open: false, editing: null })}>
                <X className="h-5 w-5 text-espresso-500" />
              </button>
            </div>
            <div className="flex-1 space-y-4 overflow-y-auto p-6">
              <div>
                <label className="mb-1 block text-xs font-bold text-espresso-700">Tên nhóm</label>
                <input
                  required
                  type="text"
                  value={mName}
                  onChange={(e) => setMName(e.target.value)}
                  placeholder="VD: Mức đường, Topping…"
                  className="w-full rounded-xl border border-cream-300 px-3 py-2 text-sm outline-none"
                />
              </div>
              <div className="flex flex-wrap items-center gap-4">
                <select
                  value={mType}
                  onChange={(e) => setMType(e.target.value as SelectionType)}
                  className="rounded-xl border border-cream-300 px-3 py-2 text-xs font-semibold"
                >
                  <option value="single">Chọn 1 (single)</option>
                  <option value="multiple">Chọn nhiều (multiple)</option>
                </select>
                <label className="inline-flex items-center gap-2 text-xs font-semibold text-espresso-800">
                  <input
                    type="checkbox"
                    checked={mRequired}
                    onChange={(e) => setMRequired(e.target.checked)}
                  />
                  Bắt buộc chọn
                </label>
              </div>
              <div className="rounded-2xl bg-cream-50 p-4 ring-1 ring-cream-200">
                <div className="mb-2 flex items-center justify-between">
                  <p className="text-xs font-bold text-espresso-800 uppercase">Các lựa chọn</p>
                  <button
                    type="button"
                    onClick={() =>
                      setMOptions((prev) => [
                        ...prev,
                        {
                          name: '',
                          price_adjustment: 0,
                          is_available: true,
                          sort_order: prev.length + 1,
                        },
                      ])
                    }
                    className="rounded-lg bg-espresso-900 px-2.5 py-1 text-[11px] font-bold text-cream-50"
                  >
                    + Thêm lựa chọn
                  </button>
                </div>
                <div className="space-y-2">
                  {mOptions.map((o, idx) => (
                    <div key={idx} className="flex items-center gap-2">
                      <input
                        type="text"
                        value={o.name}
                        onChange={(e) =>
                          setMOptions((prev) =>
                            prev.map((x, i) => (i === idx ? { ...x, name: e.target.value } : x)),
                          )
                        }
                        placeholder="Tên lựa chọn"
                        className="flex-1 rounded-lg border border-cream-300 bg-white px-2.5 py-1.5 text-xs outline-none"
                      />
                      <input
                        type="number"
                        step={1000}
                        value={o.price_adjustment}
                        onChange={(e) =>
                          setMOptions((prev) =>
                            prev.map((x, i) =>
                              i === idx
                                ? { ...x, price_adjustment: Number(e.target.value) || 0 }
                                : x,
                            ),
                          )
                        }
                        placeholder="+VNĐ"
                        className="w-24 rounded-lg border border-cream-300 bg-white px-2.5 py-1.5 text-xs font-bold tabular-nums"
                      />
                      <button
                        type="button"
                        onClick={() => setMOptions((prev) => prev.filter((_, i) => i !== idx))}
                        className="rounded-lg p-1 text-rose-500 hover:bg-rose-50"
                      >
                        <Trash2 className="h-3.5 w-3.5" />
                      </button>
                    </div>
                  ))}
                </div>
              </div>
            </div>
            <div className="flex justify-end gap-2 border-t border-cream-200 px-6 py-4">
              <button
                type="button"
                onClick={() => setModModal({ open: false, editing: null })}
                className="rounded-xl border border-cream-300 px-4 py-2 text-xs font-bold text-espresso-700"
              >
                Hủy
              </button>
              <button
                type="submit"
                disabled={saveModMut.isPending}
                className="rounded-xl bg-roast-600 px-5 py-2 text-xs font-bold text-white"
              >
                Lưu nhóm
              </button>
            </div>
          </form>
        </div>
      )}

      <RecipeBomModal
        productId={bomProduct?.id ?? null}
        productName={bomProduct?.name}
        onClose={() => setBomProduct(null)}
        onSaved={refresh}
      />
    </div>
  );
}
