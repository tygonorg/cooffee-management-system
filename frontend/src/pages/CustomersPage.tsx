import { useEffect, useState, type FormEvent } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import {
  AlertCircle,
  Award,
  CheckCircle2,
  Clock,
  Coffee,
  Edit3,
  Gift,
  Layers,
  Loader2,
  Plus,
  Search,
  Sparkles,
  Tag,
  Trash2,
  UserPlus,
  Users,
  X,
} from 'lucide-react';
import { api } from '../api/client';
import { useAuth } from '../contexts/AuthContext';
import type {
  Customer,
  CustomerTier,
  PromoDiscountType,
  PromoType,
  Promotion,
  SavePromotionPayload,
} from '../types';
import {
  CUSTOMER_TIER_META,
  LOYALTY_TX_TYPE_META,
  ORDER_STATUS_META,
  PROMO_TYPE_META,
  formatDateTimeVN,
  formatVnd,
  isManagementRole,
} from '../utils/format';

type Tab = 'customers' | 'promotions';

export function CustomersPage() {
  const { user } = useAuth();
  const isMgmt = user ? isManagementRole(user.role) : false;
  const queryClient = useQueryClient();

  const [tab, setTab] = useState<Tab>('customers');
  const [feedback, setFeedback] = useState<{ kind: 'success' | 'error'; text: string } | null>(null);

  // Customers state
  const [custSearch, setCustSearch] = useState('');
  const [custTier, setCustTier] = useState<CustomerTier | ''>('');
  const [custActive, setCustActive] = useState<'true' | 'false' | ''>('');
  const [custPage, setCustPage] = useState(1);
  const [custModalOpen, setCustModalOpen] = useState(false);
  const [editingCust, setEditingCust] = useState<Customer | null>(null);
  const [detailCustId, setDetailCustId] = useState<string | null>(null);

  // Customer form
  const [custPhone, setCustPhone] = useState('');
  const [custName, setCustName] = useState('');
  const [custBirthday, setCustBirthday] = useState('');
  const [custNotes, setCustNotes] = useState('');
  const [custIsActive, setCustIsActive] = useState(true);

  // Adjust points form
  const [adjDelta, setAdjDelta] = useState<string>('');
  const [adjNote, setAdjNote] = useState('');

  // Promotions state
  const [promoTypeFilter, setPromoTypeFilter] = useState<PromoType | ''>('');
  const [promoSearch, setPromoSearch] = useState('');
  const [promoModalOpen, setPromoModalOpen] = useState(false);
  const [editingPromo, setEditingPromo] = useState<Promotion | null>(null);

  // Promo form
  const [pType, setPType] = useState<PromoType>('voucher');
  const [pCode, setPCode] = useState('');
  const [pName, setPName] = useState('');
  const [pDesc, setPDesc] = useState('');
  const [pDiscType, setPDiscType] = useState<PromoDiscountType>('percent');
  const [pDiscVal, setPDiscVal] = useState<number>(10);
  const [pMaxDisc, setPMaxDisc] = useState<string>('');
  const [pMinOrder, setPMinOrder] = useState<number>(0);
  const [pHhStart, setPHhStart] = useState('14:00');
  const [pHhEnd, setPHhEnd] = useState('17:00');
  const [pStartAt, setPStartAt] = useState('');
  const [pEndAt, setPEndAt] = useState('');
  const [pUsageLimit, setPUsageLimit] = useState<string>('');
  const [pActive, setPActive] = useState(true);
  const [pComboItems, setPComboItems] = useState<{ product_id: string; min_quantity: number }[]>([]);

  const { data: settings } = useQuery({
    queryKey: ['settings'],
    queryFn: api.getSettings,
  });

  const { data: customersRes, isLoading: custLoading } = useQuery({
    queryKey: ['customers', custSearch, custTier, custActive, custPage],
    queryFn: () =>
      api.listCustomers({
        search: custSearch,
        tier: custTier,
        is_active: custActive,
        page: custPage,
        page_size: 20,
      }),
  });

  const { data: custDetail, isLoading: detailLoading } = useQuery({
    queryKey: ['customer-detail', detailCustId],
    queryFn: () => api.getCustomer(detailCustId!),
    enabled: Boolean(detailCustId),
  });

  const { data: promotions = [], isLoading: promoLoading } = useQuery({
    queryKey: ['promotions', promoTypeFilter, promoSearch],
    queryFn: () =>
      api.listPromotions({
        promo_type: promoTypeFilter,
        search: promoSearch,
      }),
  });

  const { data: products = [] } = useQuery({
    queryKey: ['products-for-combo'],
    queryFn: () => api.listProducts(),
    enabled: promoModalOpen && pType === 'combo',
  });

  useEffect(() => {
    setCustPage(1);
  }, [custSearch, custTier, custActive]);

  const openCreateCustomer = () => {
    setEditingCust(null);
    setCustPhone('');
    setCustName('');
    setCustBirthday('');
    setCustNotes('');
    setCustIsActive(true);
    setCustModalOpen(true);
  };

  const openEditCustomer = (c: Customer) => {
    setEditingCust(c);
    setCustPhone(c.phone);
    setCustName(c.full_name);
    setCustBirthday(c.birthday ?? '');
    setCustNotes(c.notes);
    setCustIsActive(c.is_active);
    setCustModalOpen(true);
  };

  const saveCustomerMut = useMutation({
    mutationFn: () => {
      const payload = {
        phone: custPhone.trim(),
        full_name: custName.trim(),
        birthday: custBirthday.trim() || null,
        clear_birthday: Boolean(editingCust && !custBirthday.trim()),
        notes: custNotes.trim(),
        ...(isMgmt && editingCust ? { is_active: custIsActive } : {}),
      };
      return editingCust
        ? api.updateCustomer(editingCust.id, payload)
        : api.createCustomer(payload);
    },
    onSuccess: (saved) => {
      setCustModalOpen(false);
      setFeedback({
        kind: 'success',
        text: editingCust
          ? `Đã cập nhật khách hàng ${saved.full_name}.`
          : `Đã thêm khách hàng mới ${saved.full_name} (${saved.phone}).`,
      });
      void queryClient.invalidateQueries({ queryKey: ['customers'] });
      if (detailCustId === saved.id) {
        void queryClient.invalidateQueries({ queryKey: ['customer-detail', saved.id] });
      }
    },
    onError: (err) => {
      setFeedback({
        kind: 'error',
        text: err instanceof Error ? err.message : 'Lưu khách hàng thất bại.',
      });
    },
  });

  const adjustPointsMut = useMutation({
    mutationFn: () => {
      const delta = Number.parseInt(adjDelta, 10);
      if (!Number.isFinite(delta) || delta === 0) {
        throw new Error('Vui lòng nhập số điểm điều chỉnh khác 0 (âm để trừ, dương để cộng).');
      }
      if (!adjNote.trim()) {
        throw new Error('Bắt buộc nhập lý do điều chỉnh điểm.');
      }
      return api.adjustCustomerPoints(detailCustId!, delta, adjNote.trim());
    },
    onSuccess: () => {
      setAdjDelta('');
      setAdjNote('');
      setFeedback({ kind: 'success', text: 'Đã điều chỉnh điểm tích lũy thành công.' });
      void queryClient.invalidateQueries({ queryKey: ['customers'] });
      void queryClient.invalidateQueries({ queryKey: ['customer-detail', detailCustId] });
      void queryClient.invalidateQueries({ queryKey: ['audit-logs'] });
    },
    onError: (err) => {
      setFeedback({
        kind: 'error',
        text: err instanceof Error ? err.message : 'Điều chỉnh điểm thất bại.',
      });
    },
  });

  const openCreatePromo = () => {
    setEditingPromo(null);
    setPType('voucher');
    setPCode('');
    setPName('');
    setPDesc('');
    setPDiscType('percent');
    setPDiscVal(15);
    setPMaxDisc('30000');
    setPMinOrder(50000);
    setPHhStart('14:00');
    setPHhEnd('17:00');
    setPStartAt('');
    setPEndAt('');
    setPUsageLimit('');
    setPActive(true);
    setPComboItems([]);
    setPromoModalOpen(true);
  };

  const openEditPromo = (p: Promotion) => {
    setEditingPromo(p);
    setPType(p.promo_type);
    setPCode(p.code ?? '');
    setPName(p.name);
    setPDesc(p.description);
    setPDiscType(p.discount_type);
    setPDiscVal(p.discount_value);
    setPMaxDisc(p.max_discount_amount !== null ? String(p.max_discount_amount) : '');
    setPMinOrder(p.min_order_amount);
    setPHhStart(p.happy_hour_start ?? '14:00');
    setPHhEnd(p.happy_hour_end ?? '17:00');
    setPStartAt(p.start_at ? p.start_at.slice(0, 16) : '');
    setPEndAt(p.end_at ? p.end_at.slice(0, 16) : '');
    setPUsageLimit(p.usage_limit !== null ? String(p.usage_limit) : '');
    setPActive(p.is_active);
    setPComboItems(
      p.combo_items.map((ci) => ({ product_id: ci.product_id, min_quantity: ci.min_quantity })),
    );
    setPromoModalOpen(true);
  };

  const savePromoMut = useMutation({
    mutationFn: () => {
      const toIso = (val: string) => (val.trim() ? new Date(val).toISOString() : null);
      const maxDiscParsed = pMaxDisc.trim() ? Math.max(0, Number.parseInt(pMaxDisc, 10) || 0) : null;
      const limitParsed = pUsageLimit.trim()
        ? Math.max(1, Number.parseInt(pUsageLimit, 10) || 1)
        : null;
      const payload: SavePromotionPayload = {
        promo_type: pType,
        code: pType === 'voucher' ? pCode.trim().toUpperCase() : null,
        name: pName.trim(),
        description: pDesc.trim(),
        discount_type: pDiscType,
        discount_value: Math.max(1, Math.round(pDiscVal || 0)),
        max_discount_amount: maxDiscParsed,
        clear_max_discount: Boolean(editingPromo && maxDiscParsed === null),
        min_order_amount: Math.max(0, Math.round(pMinOrder || 0)),
        happy_hour_start: pType === 'happy_hour' ? pHhStart : null,
        happy_hour_end: pType === 'happy_hour' ? pHhEnd : null,
        combo_items: pType === 'combo' ? pComboItems : [],
        start_at: toIso(pStartAt),
        clear_start_at: Boolean(editingPromo && !pStartAt.trim()),
        end_at: toIso(pEndAt),
        clear_end_at: Boolean(editingPromo && !pEndAt.trim()),
        usage_limit: limitParsed,
        clear_usage_limit: Boolean(editingPromo && limitParsed === null),
        is_active: pActive,
      };
      return editingPromo
        ? api.updatePromotion(editingPromo.id, payload)
        : api.createPromotion(payload);
    },
    onSuccess: (saved) => {
      setPromoModalOpen(false);
      setFeedback({
        kind: 'success',
        text: editingPromo
          ? `Đã cập nhật khuyến mãi "${saved.name}".`
          : `Đã tạo khuyến mãi mới "${saved.name}".`,
      });
      void queryClient.invalidateQueries({ queryKey: ['promotions'] });
      void queryClient.invalidateQueries({ queryKey: ['audit-logs'] });
    },
    onError: (err) => {
      setFeedback({
        kind: 'error',
        text: err instanceof Error ? err.message : 'Lưu khuyến mãi thất bại.',
      });
    },
  });

  const togglePromoMut = useMutation({
    mutationFn: (p: Promotion) => api.updatePromotion(p.id, { is_active: !p.is_active }),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: ['promotions'] });
    },
    onError: (err) => {
      setFeedback({
        kind: 'error',
        text: err instanceof Error ? err.message : 'Không thể đổi trạng thái khuyến mãi.',
      });
    },
  });

  const deletePromoMut = useMutation({
    mutationFn: (id: string) => api.deletePromotion(id),
    onSuccess: (res) => {
      setFeedback({
        kind: 'success',
        text: res.deactivated
          ? 'Khuyến mãi đã gắn hóa đơn lịch sử nên được chuyển sang Tạm ngưng để bảo toàn dữ liệu.'
          : 'Đã xóa chương trình khuyến mãi.',
      });
      void queryClient.invalidateQueries({ queryKey: ['promotions'] });
      void queryClient.invalidateQueries({ queryKey: ['audit-logs'] });
    },
    onError: (err) => {
      setFeedback({
        kind: 'error',
        text: err instanceof Error ? err.message : 'Xóa khuyến mãi thất bại.',
      });
    },
  });

  const handleCustSubmit = (e: FormEvent) => {
    e.preventDefault();
    setFeedback(null);
    saveCustomerMut.mutate();
  };

  const handlePromoSubmit = (e: FormEvent) => {
    e.preventDefault();
    setFeedback(null);
    savePromoMut.mutate();
  };

  const summary = customersRes?.summary ?? {
    total_customers: 0,
    member_count: 0,
    silver_count: 0,
    gold_count: 0,
  };
  const silverThreshold = settings?.loyalty_silver_threshold ?? 2_000_000;
  const goldThreshold = settings?.loyalty_gold_threshold ?? 5_000_000;
  const tz = settings?.timezone ?? 'Asia/Ho_Chi_Minh';

  return (
    <div className="space-y-5">
      {feedback && (
        <div
          className={`flex items-center justify-between gap-3 rounded-2xl border px-4 py-3 text-sm font-medium ${
            feedback.kind === 'success'
              ? 'border-emerald-200 bg-emerald-50 text-emerald-800'
              : 'border-rose-200 bg-rose-50 text-rose-800'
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

      {/* Tabs Header */}
      <div className="flex flex-wrap items-center justify-between gap-3 rounded-2xl border border-cream-200 bg-white p-2 shadow-xs">
        <div className="inline-flex gap-1 rounded-xl bg-cream-100 p-1">
          <button
            type="button"
            onClick={() => setTab('customers')}
            className={`inline-flex items-center gap-2 rounded-lg px-4 py-2 text-xs font-bold transition ${
              tab === 'customers'
                ? 'bg-espresso-900 text-cream-50 shadow-xs'
                : 'text-espresso-700 hover:bg-white'
            }`}
          >
            <Users className="h-4 w-4" />
            Khách hàng &amp; Tích điểm
          </button>
          <button
            type="button"
            onClick={() => setTab('promotions')}
            className={`inline-flex items-center gap-2 rounded-lg px-4 py-2 text-xs font-bold transition ${
              tab === 'promotions'
                ? 'bg-roast-600 text-white shadow-xs'
                : 'text-espresso-700 hover:bg-white'
            }`}
          >
            <Tag className="h-4 w-4" />
            Khuyến mãi ({promotions.length})
          </button>
        </div>

        <div className="flex items-center gap-2 pr-1">
          {tab === 'customers' ? (
            <button
              type="button"
              onClick={openCreateCustomer}
              className="inline-flex items-center gap-1.5 rounded-xl bg-espresso-900 px-4 py-2 text-xs font-bold text-cream-50 hover:bg-espresso-800"
            >
              <UserPlus className="h-4 w-4" />
              Thêm khách hàng
            </button>
          ) : isMgmt ? (
            <button
              type="button"
              onClick={openCreatePromo}
              className="inline-flex items-center gap-1.5 rounded-xl bg-roast-600 px-4 py-2 text-xs font-bold text-white hover:bg-roast-700"
            >
              <Plus className="h-4 w-4" />
              Tạo khuyến mãi
            </button>
          ) : null}
        </div>
      </div>

      {/* TAB 1: CUSTOMERS */}
      {tab === 'customers' && (
        <div className="space-y-4">
          {/* KPIs */}
          <div className="grid grid-cols-2 gap-3 lg:grid-cols-4">
            <div className="rounded-2xl border border-cream-200 bg-white p-4 shadow-xs">
              <p className="text-xs font-semibold text-espresso-500">Tổng khách hàng</p>
              <p className="mt-1 text-2xl font-extrabold text-espresso-950 tabular-nums">
                {summary.total_customers}
              </p>
            </div>
            <div className="rounded-2xl border border-slate-200 bg-slate-50/70 p-4 shadow-xs">
              <p className="text-xs font-semibold text-slate-600">Thành viên</p>
              <p className="mt-1 text-2xl font-extrabold text-slate-800 tabular-nums">
                {summary.member_count}
              </p>
            </div>
            <div className="rounded-2xl border border-sky-200 bg-sky-50/70 p-4 shadow-xs">
              <p className="text-xs font-semibold text-sky-700">Hạng Bạc (≥ {formatVnd(silverThreshold)})</p>
              <p className="mt-1 text-2xl font-extrabold text-sky-900 tabular-nums">
                {summary.silver_count}
              </p>
            </div>
            <div className="rounded-2xl border border-amber-200 bg-amber-50/80 p-4 shadow-xs">
              <p className="text-xs font-semibold text-amber-800">Hạng Vàng (≥ {formatVnd(goldThreshold)})</p>
              <p className="mt-1 text-2xl font-extrabold text-amber-950 tabular-nums">
                {summary.gold_count}
              </p>
            </div>
          </div>

          {/* Filter Bar */}
          <div className="flex flex-wrap items-center gap-3 rounded-2xl border border-cream-200 bg-white p-4 shadow-xs">
            <div className="relative min-w-[220px] flex-1">
              <Search className="pointer-events-none absolute top-1/2 left-3 h-4 w-4 -translate-y-1/2 text-espresso-400" />
              <input
                type="text"
                value={custSearch}
                onChange={(e) => setCustSearch(e.target.value)}
                placeholder="Tìm theo SĐT, tên khách hàng (có dấu) hoặc ghi chú…"
                className="w-full rounded-xl border border-cream-300 bg-cream-50/60 py-2 pr-3 pl-9 text-sm outline-none focus:border-roast-500 focus:bg-white"
              />
            </div>
            <select
              value={custTier}
              onChange={(e) => setCustTier(e.target.value as CustomerTier | '')}
              className="rounded-xl border border-cream-300 bg-white px-3 py-2 text-xs font-semibold text-espresso-800 outline-none"
            >
              <option value="">Tất cả hạng</option>
              <option value="member">Thành viên</option>
              <option value="silver">Hạng Bạc</option>
              <option value="gold">Hạng Vàng</option>
            </select>
            <select
              value={custActive}
              onChange={(e) => setCustActive(e.target.value as 'true' | 'false' | '')}
              className="rounded-xl border border-cream-300 bg-white px-3 py-2 text-xs font-semibold text-espresso-800 outline-none"
            >
              <option value="">Tất cả trạng thái</option>
              <option value="true">Đang hoạt động</option>
              <option value="false">Đã khóa</option>
            </select>
          </div>

          {/* Customers Table */}
          <div className="overflow-hidden rounded-2xl border border-cream-200 bg-white shadow-xs">
            <div className="overflow-x-auto">
              <table className="w-full text-left text-sm">
                <thead className="border-b border-cream-200 bg-cream-50 text-[11px] font-bold tracking-wider text-espresso-600 uppercase">
                  <tr>
                    <th className="px-4 py-3">Khách hàng</th>
                    <th className="px-4 py-3">SĐT</th>
                    <th className="px-4 py-3">Hạng</th>
                    <th className="px-4 py-3 text-right">Điểm khả dụng</th>
                    <th className="px-4 py-3 text-right">Tổng chi tiêu</th>
                    <th className="px-4 py-3 text-right">Lượt ghé</th>
                    <th className="px-4 py-3">Trạng thái</th>
                    <th className="px-4 py-3 text-right">Thao tác</th>
                  </tr>
                </thead>
                <tbody className="divide-y divide-cream-100">
                  {custLoading ? (
                    <tr>
                      <td colSpan={8} className="px-4 py-12 text-center text-sm text-espresso-500">
                        <Loader2 className="mx-auto mb-2 h-5 w-5 animate-spin text-roast-600" />
                        Đang tải danh sách khách hàng…
                      </td>
                    </tr>
                  ) : !customersRes?.items.length ? (
                    <tr>
                      <td colSpan={8} className="px-4 py-12 text-center text-sm text-espresso-500">
                        Không tìm thấy khách hàng phù hợp.
                      </td>
                    </tr>
                  ) : (
                    customersRes.items.map((c) => (
                      <tr key={c.id} className="hover:bg-cream-50/70">
                        <td className="px-4 py-3">
                          <button
                            type="button"
                            onClick={() => {
                              setDetailCustId(c.id);
                              setAdjDelta('');
                              setAdjNote('');
                            }}
                            className="text-left font-bold text-espresso-950 hover:text-roast-700"
                          >
                            {c.full_name}
                          </button>
                          {c.notes && (
                            <p className="max-w-xs truncate text-[11px] text-espresso-500">
                              {c.notes}
                            </p>
                          )}
                        </td>
                        <td className="px-4 py-3 font-mono text-xs font-semibold tabular-nums text-espresso-800">
                          {c.phone}
                        </td>
                        <td className="px-4 py-3">
                          <span
                            className={`inline-flex items-center gap-1 rounded-full px-2.5 py-0.5 text-[11px] font-bold ${CUSTOMER_TIER_META[c.tier].badgeClass}`}
                          >
                            <Award className="h-3 w-3" />
                            {CUSTOMER_TIER_META[c.tier].label}
                          </span>
                        </td>
                        <td className="px-4 py-3 text-right font-extrabold text-roast-700 tabular-nums">
                          {c.points_balance.toLocaleString('vi-VN')} điểm
                        </td>
                        <td className="px-4 py-3 text-right font-semibold tabular-nums text-espresso-900">
                          {formatVnd(c.total_spent)}
                        </td>
                        <td className="px-4 py-3 text-right tabular-nums text-espresso-700">
                          {c.visit_count}
                        </td>
                        <td className="px-4 py-3">
                          <span
                            className={`inline-flex rounded-full px-2.5 py-0.5 text-[11px] font-semibold ${
                              c.is_active
                                ? 'bg-emerald-50 text-emerald-700 ring-1 ring-emerald-200'
                                : 'bg-rose-50 text-rose-700 ring-1 ring-rose-200'
                            }`}
                          >
                            {c.is_active ? 'Hoạt động' : 'Đã khóa'}
                          </span>
                        </td>
                        <td className="px-4 py-3 text-right">
                          <div className="inline-flex items-center gap-1">
                            <button
                              type="button"
                              onClick={() => {
                                setDetailCustId(c.id);
                                setAdjDelta('');
                                setAdjNote('');
                              }}
                              className="rounded-lg bg-cream-100 px-2.5 py-1.5 text-[11px] font-bold text-espresso-800 hover:bg-cream-200"
                            >
                              Chi tiết
                            </button>
                            <button
                              type="button"
                              onClick={() => openEditCustomer(c)}
                              className="rounded-lg p-1.5 text-espresso-600 hover:bg-cream-100"
                              title="Chỉnh sửa"
                            >
                              <Edit3 className="h-4 w-4" />
                            </button>
                          </div>
                        </td>
                      </tr>
                    ))
                  )}
                </tbody>
              </table>
            </div>

            {customersRes && customersRes.total_pages > 1 && (
              <div className="flex items-center justify-between border-t border-cream-200 px-4 py-3 text-xs text-espresso-600">
                <span>
                  Trang {customersRes.page}/{customersRes.total_pages} · Tổng {customersRes.total} khách
                </span>
                <div className="flex gap-1.5">
                  <button
                    type="button"
                    disabled={custPage <= 1}
                    onClick={() => setCustPage((p) => Math.max(1, p - 1))}
                    className="rounded-lg border border-cream-300 px-3 py-1 font-semibold disabled:opacity-40"
                  >
                    Trước
                  </button>
                  <button
                    type="button"
                    disabled={custPage >= customersRes.total_pages}
                    onClick={() => setCustPage((p) => p + 1)}
                    className="rounded-lg border border-cream-300 px-3 py-1 font-semibold disabled:opacity-40"
                  >
                    Sau
                  </button>
                </div>
              </div>
            )}
          </div>
        </div>
      )}

      {/* TAB 2: PROMOTIONS */}
      {tab === 'promotions' && (
        <div className="space-y-4">
          <div className="flex flex-wrap items-center gap-3 rounded-2xl border border-cream-200 bg-white p-4 shadow-xs">
            <div className="relative min-w-[220px] flex-1">
              <Search className="pointer-events-none absolute top-1/2 left-3 h-4 w-4 -translate-y-1/2 text-espresso-400" />
              <input
                type="text"
                value={promoSearch}
                onChange={(e) => setPromoSearch(e.target.value)}
                placeholder="Tìm theo mã voucher hoặc tên chương trình…"
                className="w-full rounded-xl border border-cream-300 bg-cream-50/60 py-2 pr-3 pl-9 text-sm outline-none focus:border-roast-500 focus:bg-white"
              />
            </div>
            <select
              value={promoTypeFilter}
              onChange={(e) => setPromoTypeFilter(e.target.value as PromoType | '')}
              className="rounded-xl border border-cream-300 bg-white px-3 py-2 text-xs font-semibold text-espresso-800 outline-none"
            >
              <option value="">Tất cả loại KM</option>
              <option value="voucher">Mã Voucher</option>
              <option value="happy_hour">Happy Hour</option>
              <option value="combo">Combo món</option>
            </select>
          </div>

          {promoLoading ? (
            <div className="flex items-center justify-center rounded-2xl border border-cream-200 bg-white py-16 text-sm text-espresso-500">
              <Loader2 className="mr-2 h-5 w-5 animate-spin text-roast-600" />
              Đang tải chương trình khuyến mãi…
            </div>
          ) : promotions.length === 0 ? (
            <div className="rounded-2xl border border-dashed border-cream-300 bg-white py-16 text-center text-sm text-espresso-500">
              Chưa có chương trình khuyến mãi phù hợp.
            </div>
          ) : (
            <div className="grid grid-cols-1 gap-4 md:grid-cols-2 xl:grid-cols-3">
              {promotions.map((p) => (
                <div
                  key={p.id}
                  className={`flex flex-col justify-between rounded-2xl border bg-white p-5 shadow-xs transition ${
                    p.is_active ? 'border-cream-200' : 'border-slate-200 opacity-70'
                  }`}
                >
                  <div>
                    <div className="flex items-start justify-between gap-2">
                      <span
                        className={`inline-flex items-center gap-1 rounded-full px-2.5 py-0.5 text-[11px] font-bold ${PROMO_TYPE_META[p.promo_type].badgeClass}`}
                      >
                        {p.promo_type === 'voucher' ? (
                          <Gift className="h-3 w-3" />
                        ) : p.promo_type === 'happy_hour' ? (
                          <Clock className="h-3 w-3" />
                        ) : (
                          <Layers className="h-3 w-3" />
                        )}
                        {PROMO_TYPE_META[p.promo_type].label}
                      </span>
                      {isMgmt && (
                        <button
                          type="button"
                          onClick={() => togglePromoMut.mutate(p)}
                          className={`rounded-full px-2.5 py-0.5 text-[11px] font-bold transition ${
                            p.is_active
                              ? 'bg-emerald-50 text-emerald-700 ring-1 ring-emerald-200 hover:bg-emerald-100'
                              : 'bg-slate-100 text-slate-600 ring-1 ring-slate-200 hover:bg-slate-200'
                          }`}
                        >
                          {p.is_active ? 'Đang bật' : 'Tạm ngưng'}
                        </button>
                      )}
                    </div>

                    <h3 className="mt-3 text-base font-bold text-espresso-950">{p.name}</h3>
                    {p.code && (
                      <p className="mt-1 inline-block rounded-lg border border-dashed border-roast-400 bg-roast-50 px-2.5 py-1 font-mono text-xs font-extrabold text-roast-800">
                        {p.code}
                      </p>
                    )}
                    {p.description && (
                      <p className="mt-2 text-xs leading-relaxed text-espresso-600">
                        {p.description}
                      </p>
                    )}

                    <div className="mt-3 space-y-1 rounded-xl bg-cream-50 p-3 text-xs text-espresso-700 tabular-nums">
                      <div className="flex justify-between">
                        <span>Mức giảm:</span>
                        <span className="font-bold text-roast-700">
                          {p.discount_type === 'percent'
                            ? `${p.discount_value}%${
                                p.max_discount_amount ? ` (tối đa ${formatVnd(p.max_discount_amount)})` : ''
                              }`
                            : formatVnd(p.discount_value)}
                        </span>
                      </div>
                      {p.min_order_amount > 0 && (
                        <div className="flex justify-between">
                          <span>Đơn tối thiểu:</span>
                          <span className="font-semibold">{formatVnd(p.min_order_amount)}</span>
                        </div>
                      )}
                      {p.promo_type === 'happy_hour' && (
                        <div className="flex justify-between">
                          <span>Khung giờ:</span>
                          <span className="font-semibold text-amber-800">
                            {p.happy_hour_start} – {p.happy_hour_end}
                          </span>
                        </div>
                      )}
                      {p.promo_type === 'combo' && p.combo_items.length > 0 && (
                        <div className="pt-1">
                          <p className="font-semibold text-espresso-800">Món yêu cầu:</p>
                          <ul className="mt-0.5 space-y-0.5 pl-3 text-[11px]">
                            {p.combo_items.map((ci) => (
                              <li key={ci.product_id}>
                                • {ci.min_quantity}x {ci.product_name ?? ci.product_id}
                                {ci.product_sku ? ` (${ci.product_sku})` : ''}
                              </li>
                            ))}
                          </ul>
                        </div>
                      )}
                      <div className="flex justify-between border-t border-cream-200 pt-1">
                        <span>Lượt đã dùng:</span>
                        <span className="font-bold">
                          {p.usage_count} / {p.usage_limit ?? '∞'}
                        </span>
                      </div>
                    </div>
                  </div>

                  {isMgmt && (
                    <div className="mt-4 flex items-center justify-end gap-2">
                      <button
                        type="button"
                        onClick={() => openEditPromo(p)}
                        className="inline-flex items-center gap-1 rounded-xl border border-cream-300 bg-white px-3 py-1.5 text-xs font-semibold text-espresso-800 hover:bg-cream-50"
                      >
                        <Edit3 className="h-3.5 w-3.5" />
                        Sửa
                      </button>
                      <button
                        type="button"
                        onClick={() => {
                          if (
                            window.confirm(
                              `Xóa/tạm ngưng chương trình "${p.name}"? Nếu đã gắn đơn hàng, hệ thống sẽ tự chuyển sang Tạm ngưng.`,
                            )
                          ) {
                            deletePromoMut.mutate(p.id);
                          }
                        }}
                        className="inline-flex items-center gap-1 rounded-xl border border-rose-200 bg-rose-50 px-3 py-1.5 text-xs font-semibold text-rose-700 hover:bg-rose-100"
                      >
                        <Trash2 className="h-3.5 w-3.5" />
                        Xóa
                      </button>
                    </div>
                  )}
                </div>
              ))}
            </div>
          )}
        </div>
      )}

      {/* CUSTOMER CREATE/EDIT MODAL */}
      {custModalOpen && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-4 backdrop-blur-xs">
          <form
            onSubmit={handleCustSubmit}
            className="w-full max-w-md space-y-4 rounded-3xl bg-white p-6 shadow-2xl"
          >
            <div className="flex items-center justify-between">
              <h3 className="text-lg font-bold text-espresso-950">
                {editingCust ? 'Sửa hồ sơ khách hàng' : 'Thêm khách hàng mới'}
              </h3>
              <button
                type="button"
                onClick={() => setCustModalOpen(false)}
                className="rounded-lg p-1 text-espresso-400 hover:bg-cream-100"
              >
                <X className="h-5 w-5" />
              </button>
            </div>

            <div>
              <label className="mb-1 block text-xs font-semibold text-espresso-700">
                Số điện thoại *
              </label>
              <input
                type="text"
                required
                value={custPhone}
                onChange={(e) => setCustPhone(e.target.value)}
                placeholder="VD: 0909 123 456"
                className="w-full rounded-xl border border-cream-300 px-3.5 py-2.5 text-sm outline-none focus:border-roast-500"
              />
            </div>

            <div>
              <label className="mb-1 block text-xs font-semibold text-espresso-700">
                Họ và tên *
              </label>
              <input
                type="text"
                required
                value={custName}
                onChange={(e) => setCustName(e.target.value)}
                placeholder="VD: Nguyễn Minh Tâm"
                className="w-full rounded-xl border border-cream-300 px-3.5 py-2.5 text-sm outline-none focus:border-roast-500"
              />
            </div>

            <div>
              <label className="mb-1 block text-xs font-semibold text-espresso-700">
                Ngày sinh (tùy chọn)
              </label>
              <input
                type="date"
                value={custBirthday}
                onChange={(e) => setCustBirthday(e.target.value)}
                className="w-full rounded-xl border border-cream-300 px-3.5 py-2.5 text-sm outline-none focus:border-roast-500"
              />
            </div>

            <div>
              <label className="mb-1 block text-xs font-semibold text-espresso-700">
                Ghi chú khẩu vị / thói quen
              </label>
              <textarea
                rows={2}
                value={custNotes}
                onChange={(e) => setCustNotes(e.target.value)}
                placeholder="VD: Ít đường, hay uống Bạc xỉu sáng…"
                className="w-full rounded-xl border border-cream-300 px-3.5 py-2 text-sm outline-none focus:border-roast-500"
              />
            </div>

            {editingCust && isMgmt && (
              <label className="flex items-center gap-2 text-xs font-semibold text-espresso-800">
                <input
                  type="checkbox"
                  checked={custIsActive}
                  onChange={(e) => setCustIsActive(e.target.checked)}
                  className="h-4 w-4 rounded accent-roast-600"
                />
                Tài khoản đang hoạt động (bỏ tick để tạm khóa)
              </label>
            )}

            <div className="flex justify-end gap-2 pt-2">
              <button
                type="button"
                onClick={() => setCustModalOpen(false)}
                className="rounded-xl border border-cream-300 px-4 py-2 text-xs font-semibold text-espresso-700 hover:bg-cream-50"
              >
                Hủy
              </button>
              <button
                type="submit"
                disabled={saveCustomerMut.isPending}
                className="inline-flex items-center gap-1.5 rounded-xl bg-espresso-900 px-5 py-2 text-xs font-bold text-cream-50 hover:bg-espresso-800 disabled:opacity-60"
              >
                {saveCustomerMut.isPending && <Loader2 className="h-3.5 w-3.5 animate-spin" />}
                Lưu khách hàng
              </button>
            </div>
          </form>
        </div>
      )}

      {/* CUSTOMER DETAIL DRAWER/MODAL */}
      {detailCustId && (
        <div className="fixed inset-0 z-50 flex justify-end bg-black/50 backdrop-blur-xs">
          <div className="flex h-full w-full max-w-xl flex-col bg-cream-50 shadow-2xl">
            <div className="flex items-center justify-between bg-espresso-900 px-6 py-4 text-cream-50">
              <div>
                <p className="text-base font-bold">
                  {custDetail?.full_name ?? 'Đang tải hồ sơ…'}
                </p>
                {custDetail && (
                  <p className="text-xs text-espresso-300 tabular-nums">
                    {custDetail.phone} · {CUSTOMER_TIER_META[custDetail.tier].label}
                    {custDetail.birthday ? ` · SN: ${custDetail.birthday}` : ''}
                  </p>
                )}
              </div>
              <button
                type="button"
                onClick={() => setDetailCustId(null)}
                className="rounded-lg p-1.5 text-espresso-300 hover:bg-espresso-800 hover:text-white"
              >
                <X className="h-5 w-5" />
              </button>
            </div>

            <div className="flex-1 space-y-5 overflow-y-auto p-5">
              {detailLoading || !custDetail ? (
                <div className="flex items-center justify-center py-20 text-sm text-espresso-500">
                  <Loader2 className="mr-2 h-5 w-5 animate-spin text-roast-600" />
                  Đang tải chi tiết khách hàng…
                </div>
              ) : (
                <>
                  {/* Loyalty KPI Card */}
                  <div className="grid grid-cols-3 gap-3">
                    <div className="rounded-2xl border border-roast-200 bg-roast-50 p-3.5 text-center">
                      <p className="text-[11px] font-semibold text-roast-700">Điểm khả dụng</p>
                      <p className="mt-1 text-xl font-extrabold text-roast-900 tabular-nums">
                        {custDetail.points_balance.toLocaleString('vi-VN')}
                      </p>
                    </div>
                    <div className="rounded-2xl border border-cream-200 bg-white p-3.5 text-center">
                      <p className="text-[11px] font-semibold text-espresso-500">Tổng chi tiêu</p>
                      <p className="mt-1 text-base font-extrabold text-espresso-950 tabular-nums">
                        {formatVnd(custDetail.total_spent)}
                      </p>
                    </div>
                    <div className="rounded-2xl border border-cream-200 bg-white p-3.5 text-center">
                      <p className="text-[11px] font-semibold text-espresso-500">Lượt ghé</p>
                      <p className="mt-1 text-xl font-extrabold text-espresso-950 tabular-nums">
                        {custDetail.visit_count}
                      </p>
                    </div>
                  </div>

                  {/* Tier Progress */}
                  <div className="rounded-2xl border border-cream-200 bg-white p-4">
                    <div className="flex items-center justify-between text-xs">
                      <span className="font-bold text-espresso-800">
                        Hạng hiện tại: {CUSTOMER_TIER_META[custDetail.tier].label}
                      </span>
                      <span className="text-espresso-500 tabular-nums">
                        {custDetail.tier === 'gold'
                          ? 'Đã đạt hạng cao nhất'
                          : custDetail.tier === 'silver'
                            ? `Còn ${formatVnd(Math.max(0, goldThreshold - custDetail.total_spent))} lên Vàng`
                            : `Còn ${formatVnd(Math.max(0, silverThreshold - custDetail.total_spent))} lên Bạc`}
                      </span>
                    </div>
                    <div className="mt-2 h-2 overflow-hidden rounded-full bg-cream-200">
                      <div
                        className="h-full rounded-full bg-gradient-to-r from-roast-500 to-amber-500 transition-all"
                        style={{
                          width: `${Math.min(
                            100,
                            custDetail.tier === 'gold'
                              ? 100
                              : Math.round((custDetail.total_spent / Math.max(1, goldThreshold)) * 100),
                          )}%`,
                        }}
                      />
                    </div>
                  </div>

                  {/* Manual Adjust Points (admin/manager only) */}
                  {isMgmt && (
                    <div className="rounded-2xl border border-violet-200 bg-violet-50/50 p-4">
                      <h4 className="mb-2 flex items-center gap-1.5 text-xs font-bold text-violet-900 uppercase">
                        <Sparkles className="h-3.5 w-3.5" />
                        Điều chỉnh điểm thủ công (Chủ quán / Quản lý)
                      </h4>
                      <div className="grid grid-cols-1 gap-2 sm:grid-cols-12">
                        <input
                          type="number"
                          value={adjDelta}
                          onChange={(e) => setAdjDelta(e.target.value)}
                          placeholder="+/- điểm"
                          className="rounded-xl border border-violet-200 bg-white px-3 py-2 text-xs font-bold tabular-nums outline-none sm:col-span-3"
                        />
                        <input
                          type="text"
                          value={adjNote}
                          onChange={(e) => setAdjNote(e.target.value)}
                          placeholder="Lý do điều chỉnh (bắt buộc)…"
                          className="rounded-xl border border-violet-200 bg-white px-3 py-2 text-xs outline-none sm:col-span-6"
                        />
                        <button
                          type="button"
                          disabled={adjustPointsMut.isPending}
                          onClick={() => adjustPointsMut.mutate()}
                          className="rounded-xl bg-violet-700 px-3 py-2 text-xs font-bold text-white hover:bg-violet-800 disabled:opacity-60 sm:col-span-3"
                        >
                          Cập nhật
                        </button>
                      </div>
                    </div>
                  )}

                  {/* Favorite Products */}
                  <div className="rounded-2xl border border-cream-200 bg-white p-4">
                    <h4 className="mb-3 flex items-center gap-1.5 text-xs font-bold text-espresso-700 uppercase">
                      <Coffee className="h-3.5 w-3.5 text-roast-600" />
                      Món hay gọi nhất
                    </h4>
                    {custDetail.favorite_products.length === 0 ? (
                      <p className="text-xs text-espresso-400">Chưa có dữ liệu đơn đã thanh toán.</p>
                    ) : (
                      <div className="space-y-2">
                        {custDetail.favorite_products.map((fp, idx) => (
                          <div
                            key={`${fp.product_id ?? fp.product_name}-${idx}`}
                            className="flex items-center justify-between rounded-xl bg-cream-50 px-3 py-2 text-xs tabular-nums"
                          >
                            <span className="font-bold text-espresso-900">
                              #{idx + 1} {fp.product_name}
                            </span>
                            <span className="text-espresso-600">
                              <strong>{fp.total_quantity}</strong> ly · {formatVnd(fp.total_spent)}
                            </span>
                          </div>
                        ))}
                      </div>
                    )}
                  </div>

                  {/* Recent Orders */}
                  <div className="rounded-2xl border border-cream-200 bg-white p-4">
                    <h4 className="mb-3 text-xs font-bold text-espresso-700 uppercase">
                      Lịch sử đơn hàng gần nhất
                    </h4>
                    {custDetail.recent_orders.length === 0 ? (
                      <p className="text-xs text-espresso-400">Chưa có hóa đơn nào.</p>
                    ) : (
                      <div className="space-y-2">
                        {custDetail.recent_orders.map((o) => (
                          <div
                            key={o.id}
                            className="flex items-center justify-between rounded-xl bg-cream-50 px-3 py-2 text-xs tabular-nums"
                          >
                            <div>
                              <p className="font-bold text-espresso-900">
                                {o.invoice_number}{' '}
                                <span
                                  className={`ml-1 rounded-full px-2 py-0.5 text-[10px] font-semibold ${ORDER_STATUS_META[o.status].badgeClass}`}
                                >
                                  {ORDER_STATUS_META[o.status].label}
                                </span>
                              </p>
                              <p className="text-[11px] text-espresso-500">
                                {formatDateTimeVN(o.paid_at ?? o.created_at, tz)}
                                {o.promotion_code_snapshot ? ` · KM: ${o.promotion_code_snapshot}` : ''}
                              </p>
                            </div>
                            <div className="text-right">
                              <p className="font-bold text-espresso-950">
                                {formatVnd(o.total_amount)}
                              </p>
                              <p className="text-[11px]">
                                {o.points_earned > 0 && (
                                  <span className="font-semibold text-emerald-700">
                                    +{o.points_earned}đ{' '}
                                  </span>
                                )}
                                {o.points_redeemed > 0 && (
                                  <span className="font-semibold text-sky-700">
                                    -{o.points_redeemed}đ
                                  </span>
                                )}
                              </p>
                            </div>
                          </div>
                        ))}
                      </div>
                    )}
                  </div>

                  {/* Loyalty Transactions */}
                  <div className="rounded-2xl border border-cream-200 bg-white p-4">
                    <h4 className="mb-3 text-xs font-bold text-espresso-700 uppercase">
                      Lịch sử giao dịch điểm
                    </h4>
                    {custDetail.loyalty_transactions.length === 0 ? (
                      <p className="text-xs text-espresso-400">Chưa có giao dịch điểm.</p>
                    ) : (
                      <div className="space-y-2">
                        {custDetail.loyalty_transactions.map((tx) => (
                          <div
                            key={tx.id}
                            className="flex items-start justify-between gap-2 rounded-xl bg-cream-50 px-3 py-2 text-xs tabular-nums"
                          >
                            <div>
                              <span
                                className={`inline-flex rounded-full px-2 py-0.5 text-[10px] font-bold ${LOYALTY_TX_TYPE_META[tx.tx_type].badgeClass}`}
                              >
                                {LOYALTY_TX_TYPE_META[tx.tx_type].label}
                              </span>
                              {tx.invoice_number && (
                                <span className="ml-1.5 font-mono text-[11px] text-espresso-600">
                                  {tx.invoice_number}
                                </span>
                              )}
                              <p className="mt-1 text-[11px] text-espresso-600">{tx.note}</p>
                              <p className="text-[10px] text-espresso-400">
                                {formatDateTimeVN(tx.created_at, tz)}
                                {tx.created_by_name ? ` · ${tx.created_by_name}` : ''}
                              </p>
                            </div>
                            <div className="shrink-0 text-right">
                              <p
                                className={`font-extrabold ${
                                  tx.points_delta >= 0 ? 'text-emerald-700' : 'text-rose-700'
                                }`}
                              >
                                {tx.points_delta >= 0 ? `+${tx.points_delta}` : tx.points_delta}
                              </p>
                              <p className="text-[10px] text-espresso-500">
                                Sau GD: {tx.balance_after}
                              </p>
                            </div>
                          </div>
                        ))}
                      </div>
                    )}
                  </div>
                </>
              )}
            </div>
          </div>
        </div>
      )}

      {/* PROMOTION CREATE/EDIT MODAL */}
      {promoModalOpen && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-4 backdrop-blur-xs">
          <form
            onSubmit={handlePromoSubmit}
            className="flex max-h-[92vh] w-full max-w-xl flex-col overflow-hidden rounded-3xl bg-white shadow-2xl"
          >
            <div className="flex items-center justify-between border-b border-cream-200 bg-espresso-900 px-6 py-4 text-cream-50">
              <h3 className="text-base font-bold">
                {editingPromo ? 'Sửa chương trình khuyến mãi' : 'Tạo khuyến mãi mới'}
              </h3>
              <button
                type="button"
                onClick={() => setPromoModalOpen(false)}
                className="rounded-lg p-1 text-espresso-300 hover:bg-espresso-800 hover:text-white"
              >
                <X className="h-5 w-5" />
              </button>
            </div>

            <div className="flex-1 space-y-4 overflow-y-auto px-6 py-5">
              <div className="grid grid-cols-3 gap-2">
                {(['voucher', 'happy_hour', 'combo'] as PromoType[]).map((t) => (
                  <button
                    key={t}
                    type="button"
                    onClick={() => setPType(t)}
                    className={`rounded-xl border px-3 py-2 text-xs font-bold transition ${
                      pType === t
                        ? 'border-roast-500 bg-roast-50 text-roast-900'
                        : 'border-cream-200 bg-cream-50 text-espresso-600'
                    }`}
                  >
                    {PROMO_TYPE_META[t].label}
                  </button>
                ))}
              </div>

              <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                {pType === 'voucher' && (
                  <div>
                    <label className="mb-1 block text-xs font-semibold text-espresso-700">
                      Mã Voucher (IN HOA) *
                    </label>
                    <input
                      type="text"
                      required
                      value={pCode}
                      onChange={(e) => setPCode(e.target.value.toUpperCase().replace(/\s+/g, ''))}
                      placeholder="VD: CHAOBAN15"
                      className="w-full rounded-xl border border-cream-300 px-3 py-2 font-mono text-sm font-bold uppercase outline-none focus:border-roast-500"
                    />
                  </div>
                )}
                <div className={pType === 'voucher' ? '' : 'sm:col-span-2'}>
                  <label className="mb-1 block text-xs font-semibold text-espresso-700">
                    Tên chương trình *
                  </label>
                  <input
                    type="text"
                    required
                    value={pName}
                    onChange={(e) => setPName(e.target.value)}
                    placeholder="VD: Giảm 15% Chào Bạn Mới"
                    className="w-full rounded-xl border border-cream-300 px-3 py-2 text-sm outline-none focus:border-roast-500"
                  />
                </div>
              </div>

              <div>
                <label className="mb-1 block text-xs font-semibold text-espresso-700">Mô tả</label>
                <input
                  type="text"
                  value={pDesc}
                  onChange={(e) => setPDesc(e.target.value)}
                  className="w-full rounded-xl border border-cream-300 px-3 py-2 text-sm outline-none focus:border-roast-500"
                />
              </div>

              <div className="grid grid-cols-2 gap-3 sm:grid-cols-4">
                <div>
                  <label className="mb-1 block text-xs font-semibold text-espresso-700">Loại giảm</label>
                  <select
                    value={pDiscType}
                    onChange={(e) => setPDiscType(e.target.value as PromoDiscountType)}
                    className="w-full rounded-xl border border-cream-300 bg-white px-2.5 py-2 text-xs font-semibold outline-none"
                  >
                    <option value="percent">Theo %</option>
                    <option value="fixed">Số tiền (₫)</option>
                  </select>
                </div>
                <div>
                  <label className="mb-1 block text-xs font-semibold text-espresso-700">
                    Giá trị giảm *
                  </label>
                  <input
                    type="number"
                    required
                    min={1}
                    max={pDiscType === 'percent' ? 100 : undefined}
                    value={pDiscVal}
                    onChange={(e) => setPDiscVal(Number(e.target.value) || 0)}
                    className="w-full rounded-xl border border-cream-300 px-3 py-2 text-xs font-bold tabular-nums outline-none"
                  />
                </div>
                <div>
                  <label className="mb-1 block text-xs font-semibold text-espresso-700">
                    Giảm tối đa (₫)
                  </label>
                  <input
                    type="number"
                    min={0}
                    value={pMaxDisc}
                    onChange={(e) => setPMaxDisc(e.target.value)}
                    placeholder="Không giới hạn"
                    className="w-full rounded-xl border border-cream-300 px-3 py-2 text-xs tabular-nums outline-none"
                  />
                </div>
                <div>
                  <label className="mb-1 block text-xs font-semibold text-espresso-700">
                    Đơn tối thiểu (₫)
                  </label>
                  <input
                    type="number"
                    min={0}
                    value={pMinOrder}
                    onChange={(e) => setPMinOrder(Number(e.target.value) || 0)}
                    className="w-full rounded-xl border border-cream-300 px-3 py-2 text-xs tabular-nums outline-none"
                  />
                </div>
              </div>

              {pType === 'happy_hour' && (
                <div className="grid grid-cols-2 gap-3 rounded-xl bg-amber-50/70 p-3 ring-1 ring-amber-200">
                  <div>
                    <label className="mb-1 block text-xs font-semibold text-amber-900">
                      Giờ bắt đầu (HH:MM) *
                    </label>
                    <input
                      type="time"
                      required
                      value={pHhStart}
                      onChange={(e) => setPHhStart(e.target.value)}
                      className="w-full rounded-xl border border-amber-200 bg-white px-3 py-2 text-sm tabular-nums outline-none"
                    />
                  </div>
                  <div>
                    <label className="mb-1 block text-xs font-semibold text-amber-900">
                      Giờ kết thúc (HH:MM) *
                    </label>
                    <input
                      type="time"
                      required
                      value={pHhEnd}
                      onChange={(e) => setPHhEnd(e.target.value)}
                      className="w-full rounded-xl border border-amber-200 bg-white px-3 py-2 text-sm tabular-nums outline-none"
                    />
                  </div>
                </div>
              )}

              {pType === 'combo' && (
                <div className="space-y-2 rounded-xl bg-emerald-50/60 p-3 ring-1 ring-emerald-200">
                  <div className="flex items-center justify-between">
                    <span className="text-xs font-bold text-emerald-900">
                      Danh sách món yêu cầu trong Combo *
                    </span>
                    <button
                      type="button"
                      onClick={() =>
                        setPComboItems((prev) => [
                          ...prev,
                          { product_id: products[0]?.id ?? '', min_quantity: 1 },
                        ])
                      }
                      className="rounded-lg bg-emerald-700 px-2.5 py-1 text-[11px] font-bold text-white hover:bg-emerald-800"
                    >
                      + Thêm món
                    </button>
                  </div>
                  {pComboItems.length === 0 ? (
                    <p className="text-[11px] text-emerald-800">
                      Bấm "+ Thêm món" để chọn các món cần mua cùng lúc.
                    </p>
                  ) : (
                    pComboItems.map((ci, idx) => (
                      <div key={idx} className="flex items-center gap-2">
                        <select
                          value={ci.product_id}
                          onChange={(e) =>
                            setPComboItems((prev) =>
                              prev.map((row, i) =>
                                i === idx ? { ...row, product_id: e.target.value } : row,
                              ),
                            )
                          }
                          className="flex-1 rounded-lg border border-emerald-200 bg-white px-2.5 py-1.5 text-xs outline-none"
                        >
                          <option value="">-- Chọn món --</option>
                          {products.map((prod) => (
                            <option key={prod.id} value={prod.id}>
                              {prod.sku} · {prod.name}
                            </option>
                          ))}
                        </select>
                        <input
                          type="number"
                          min={1}
                          value={ci.min_quantity}
                          onChange={(e) =>
                            setPComboItems((prev) =>
                              prev.map((row, i) =>
                                i === idx
                                  ? { ...row, min_quantity: Math.max(1, Number(e.target.value) || 1) }
                                  : row,
                              ),
                            )
                          }
                          className="w-20 rounded-lg border border-emerald-200 bg-white px-2 py-1.5 text-xs font-bold tabular-nums outline-none"
                        />
                        <button
                          type="button"
                          onClick={() =>
                            setPComboItems((prev) => prev.filter((_, i) => i !== idx))
                          }
                          className="rounded-lg p-1.5 text-rose-500 hover:bg-rose-50"
                        >
                          <Trash2 className="h-3.5 w-3.5" />
                        </button>
                      </div>
                    ))
                  )}
                </div>
              )}

              <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
                <div>
                  <label className="mb-1 block text-xs font-semibold text-espresso-700">
                    Bắt đầu (tùy chọn)
                  </label>
                  <input
                    type="datetime-local"
                    value={pStartAt}
                    onChange={(e) => setPStartAt(e.target.value)}
                    className="w-full rounded-xl border border-cream-300 px-2.5 py-2 text-xs outline-none"
                  />
                </div>
                <div>
                  <label className="mb-1 block text-xs font-semibold text-espresso-700">
                    Kết thúc (tùy chọn)
                  </label>
                  <input
                    type="datetime-local"
                    value={pEndAt}
                    onChange={(e) => setPEndAt(e.target.value)}
                    className="w-full rounded-xl border border-cream-300 px-2.5 py-2 text-xs outline-none"
                  />
                </div>
                <div>
                  <label className="mb-1 block text-xs font-semibold text-espresso-700">
                    Giới hạn lượt dùng
                  </label>
                  <input
                    type="number"
                    min={1}
                    value={pUsageLimit}
                    onChange={(e) => setPUsageLimit(e.target.value)}
                    placeholder="Không giới hạn"
                    className="w-full rounded-xl border border-cream-300 px-3 py-2 text-xs tabular-nums outline-none"
                  />
                </div>
              </div>

              <label className="flex items-center gap-2 text-xs font-semibold text-espresso-800">
                <input
                  type="checkbox"
                  checked={pActive}
                  onChange={(e) => setPActive(e.target.checked)}
                  className="h-4 w-4 rounded accent-roast-600"
                />
                Kích hoạt ngay sau khi lưu
              </label>
            </div>

            <div className="flex justify-end gap-2 border-t border-cream-200 bg-cream-50 px-6 py-3.5">
              <button
                type="button"
                onClick={() => setPromoModalOpen(false)}
                className="rounded-xl border border-cream-300 bg-white px-4 py-2 text-xs font-semibold text-espresso-700 hover:bg-cream-100"
              >
                Hủy
              </button>
              <button
                type="submit"
                disabled={savePromoMut.isPending}
                className="inline-flex items-center gap-1.5 rounded-xl bg-roast-600 px-5 py-2 text-xs font-bold text-white hover:bg-roast-700 disabled:opacity-60"
              >
                {savePromoMut.isPending && <Loader2 className="h-3.5 w-3.5 animate-spin" />}
                Lưu khuyến mãi
              </button>
            </div>
          </form>
        </div>
      )}
    </div>
  );
}
