import { useState, type FormEvent } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import {
  AlertTriangle,
  Building2,
  CreditCard,
  Edit2,
  Loader2,
  Plus,
  QrCode,
  Search,
  Truck,
  X,
} from 'lucide-react';
import { api } from '../api/client';
import type {
  FundSource,
  PaymentMethod,
  PurchaseOrderListItem,
  SaveSupplierPayload,
  Supplier,
  SupplierDetail,
} from '../types';
import {
  FUND_SOURCE_LABELS,
  PO_PAYMENT_STATUS_META,
  VIETQR_BANKS,
  buildVietQrPreviewUrl,
  findBankName,
  formatVnd,
} from '../utils/format';

type TabId = 'suppliers' | 'payables';

export function SuppliersPage() {
  const queryClient = useQueryClient();
  const [tab, setTab] = useState<TabId>('payables');
  const [search, setSearch] = useState('');
  const [overdueOnly, setOverdueOnly] = useState(false);
  const [supplierFilter, setSupplierFilter] = useState('');
  const [feedback, setFeedback] = useState<{ kind: 'success' | 'error'; text: string } | null>(
    null,
  );

  // Create / Edit Supplier modal
  const [supModal, setSupModal] = useState<{ open: boolean; editing: Supplier | null }>({
    open: false,
    editing: null,
  });
  const [supForm, setSupForm] = useState<SaveSupplierPayload>({
    code: '',
    name: '',
    contact_name: '',
    phone: '',
    email: '',
    address: '',
    bank_bin: '970422',
    bank_account_no: '',
    bank_account_name: '',
    payment_term_days: 15,
    notes: '',
    is_active: true,
  });

  // Payment modal
  const [payModal, setPayModal] = useState<PurchaseOrderListItem | null>(null);
  const [payAmount, setPayAmount] = useState('');
  const [payMethod, setPayMethod] = useState<PaymentMethod>('bank_transfer');
  const [fundSource, setFundSource] = useState<FundSource>('bank_account');
  const [payRef, setPayRef] = useState('');
  const [payNote, setPayNote] = useState('');

  // Supplier ingredients price list modal
  const [priceModal, setPriceModal] = useState<SupplierDetail | null>(null);
  const [priceLines, setPriceLines] = useState<
    { ingredient_id: string; last_unit_price: string; lead_time_days: string; notes: string }[]
  >([]);

  const { data: suppliers = [], isLoading: loadingSuppliers } = useQuery({
    queryKey: ['suppliers', search],
    queryFn: () => api.listSuppliers({ search: search || undefined }),
  });

  const { data: payables } = useQuery({
    queryKey: ['payables-summary'],
    queryFn: api.getPayablesSummary,
  });

  const { data: allIngredients = [] } = useQuery({
    queryKey: ['ingredients', 'all'],
    queryFn: () => api.listIngredients({ include_inactive: true }),
    enabled: tab === 'suppliers' || Boolean(priceModal),
  });

  const { data: receivedPos, isLoading: loadingPos } = useQuery({
    queryKey: ['purchase-orders', 'payables', supplierFilter, overdueOnly],
    queryFn: () =>
      api.listPurchaseOrders({
        supplier_id: supplierFilter || undefined,
        status: 'received',
        overdue_only: overdueOnly || undefined,
        page: 1,
        page_size: 50,
      }),
    enabled: tab === 'payables',
  });

  const refreshAll = () => {
    void queryClient.invalidateQueries({ queryKey: ['suppliers'] });
    void queryClient.invalidateQueries({ queryKey: ['payables-summary'] });
    void queryClient.invalidateQueries({ queryKey: ['purchase-orders'] });
    void queryClient.invalidateQueries({ queryKey: ['overview'] });
  };

  const saveSupMut = useMutation({
    mutationFn: () => {
      if (supModal.editing) {
        return api.updateSupplier(supModal.editing.id, supForm);
      }
      return api.createSupplier(supForm);
    },
    onSuccess: (saved) => {
      setSupModal({ open: false, editing: null });
      setFeedback({ kind: 'success', text: `Đã lưu nhà cung cấp "${saved.name}".` });
      refreshAll();
    },
    onError: (err) => {
      setFeedback({
        kind: 'error',
        text: err instanceof Error ? err.message : 'Lưu nhà cung cấp thất bại.',
      });
    },
  });

  const payMut = useMutation({
    mutationFn: () => {
      if (!payModal) throw new Error('Thiếu phiếu nhập');
      return api.createSupplierPayment(payModal.id, {
        amount: Math.round(Number(payAmount)),
        payment_method: payMethod,
        fund_source: fundSource,
        reference_code: payRef.trim(),
        note: payNote.trim(),
      });
    },
    onSuccess: (updated) => {
      setPayModal(null);
      setFeedback({
        kind: 'success',
        text: `Đã thanh toán công nợ ${updated.po_number}. Trạng thái mới: ${PO_PAYMENT_STATUS_META[updated.payment_status].label}.`,
      });
      refreshAll();
    },
    onError: (err) => {
      setFeedback({
        kind: 'error',
        text: err instanceof Error ? err.message : 'Thanh toán công nợ thất bại.',
      });
    },
  });

  const savePriceListMut = useMutation({
    mutationFn: () => {
      if (!priceModal) throw new Error('Thiếu nhà cung cấp');
      return api.updateSupplierIngredients(
        priceModal.id,
        priceLines
          .filter((l) => l.ingredient_id)
          .map((l) => ({
            ingredient_id: l.ingredient_id,
            last_unit_price: Math.max(0, Math.round(Number(l.last_unit_price) || 0)),
            lead_time_days: Math.max(0, Math.round(Number(l.lead_time_days) || 0)),
            notes: l.notes.trim(),
          })),
      );
    },
    onSuccess: () => {
      setPriceModal(null);
      setFeedback({ kind: 'success', text: 'Đã cập nhật bảng giá nguyên liệu theo nhà cung cấp.' });
      refreshAll();
    },
    onError: (err) => {
      setFeedback({
        kind: 'error',
        text: err instanceof Error ? err.message : 'Lưu bảng giá thất bại.',
      });
    },
  });

  const openPriceModal = async (sup: Supplier) => {
    try {
      const detail = await api.getSupplier(sup.id);
      setPriceModal(detail);
      setPriceLines(
        detail.ingredients.map((i) => ({
          ingredient_id: i.ingredient_id,
          last_unit_price: String(i.last_unit_price),
          lead_time_days: String(i.lead_time_days),
          notes: i.notes,
        })),
      );
    } catch (err) {
      setFeedback({
        kind: 'error',
        text: err instanceof Error ? err.message : 'Không thể tải bảng giá nhà cung cấp.',
      });
    }
  };

  const openSupModal = (sup: Supplier | null) => {
    if (sup) {
      setSupForm({
        code: sup.code,
        name: sup.name,
        contact_name: sup.contact_name,
        phone: sup.phone,
        email: sup.email,
        address: sup.address,
        bank_bin: sup.bank_bin,
        bank_account_no: sup.bank_account_no,
        bank_account_name: sup.bank_account_name,
        payment_term_days: sup.payment_term_days,
        notes: sup.notes,
        is_active: sup.is_active,
      });
    } else {
      setSupForm({
        code: '',
        name: '',
        contact_name: '',
        phone: '',
        email: '',
        address: '',
        bank_bin: '970422',
        bank_account_no: '',
        bank_account_name: '',
        payment_term_days: 15,
        notes: '',
        is_active: true,
      });
    }
    setSupModal({ open: true, editing: sup });
  };

  const openPayModal = (po: PurchaseOrderListItem) => {
    setPayModal(po);
    setPayAmount(String(po.remaining_amount));
    setPayMethod(po.supplier_bank_bin && po.supplier_bank_account_no ? 'bank_transfer' : 'cash');
    setFundSource(po.supplier_bank_bin && po.supplier_bank_account_no ? 'bank_account' : 'main_cash');
    setPayRef('');
    setPayNote(`Thanh toán công nợ ${po.po_number}`);
  };

  const vietQrUrl =
    payModal &&
    payMethod === 'bank_transfer' &&
    payModal.supplier_bank_bin &&
    payModal.supplier_bank_account_no
      ? buildVietQrPreviewUrl({
          bankBin: payModal.supplier_bank_bin,
          accountNo: payModal.supplier_bank_account_no,
          accountName: payModal.supplier_bank_account_name,
          amount: Number(payAmount) || payModal.remaining_amount,
          addInfo: `TT ${payModal.po_number}`,
        })
      : null;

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

      {/* KPIs */}
      <section className="grid grid-cols-1 gap-4 sm:grid-cols-3">
        <div className="rounded-2xl border border-roast-300 bg-roast-50/70 p-5 shadow-xs">
          <div className="flex items-center justify-between">
            <span className="text-xs font-bold text-roast-900">Tổng công nợ phải trả</span>
            <CreditCard className="h-4 w-4 text-roast-700" />
          </div>
          <p className="mt-2 text-2xl font-extrabold text-roast-950 tabular-nums">
            {formatVnd(payables?.total_outstanding ?? 0)}
          </p>
          <p className="mt-1 text-xs text-roast-800">
            {payables?.total_unpaid_po_count ?? 0} phiếu nhập chưa thanh toán đủ
          </p>
        </div>

        <div
          className={`rounded-2xl border p-5 shadow-xs ${
            (payables?.total_overdue ?? 0) > 0
              ? 'border-rose-300 bg-rose-50'
              : 'border-cream-200 bg-white'
          }`}
        >
          <div className="flex items-center justify-between">
            <span className="text-xs font-semibold text-rose-800">Công nợ quá hạn</span>
            <AlertTriangle className="h-4 w-4 text-rose-600" />
          </div>
          <p className="mt-2 text-2xl font-extrabold text-rose-800 tabular-nums">
            {formatVnd(payables?.total_overdue ?? 0)}
          </p>
          <p className="mt-1 text-xs text-rose-700/80">
            {payables?.total_overdue_po_count ?? 0} phiếu quá hạn thanh toán
          </p>
        </div>

        <div className="rounded-2xl border border-cream-200 bg-white p-5 shadow-xs">
          <div className="flex items-center justify-between">
            <span className="text-xs font-semibold text-espresso-500">Nhà cung cấp đang hợp tác</span>
            <Truck className="h-4 w-4 text-sky-600" />
          </div>
          <p className="mt-2 text-2xl font-extrabold text-espresso-950 tabular-nums">
            {suppliers.filter((s) => s.is_active).length}
          </p>
          <p className="mt-1 text-xs text-espresso-500">
            Hỗ trợ sinh mã VietQR động trả nợ NCC
          </p>
        </div>
      </section>

      {/* Tabs + Action */}
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="inline-flex rounded-2xl border border-cream-200 bg-white p-1 shadow-xs">
          <button
            type="button"
            onClick={() => setTab('payables')}
            className={`rounded-xl px-4 py-2 text-xs font-bold transition ${
              tab === 'payables' ? 'bg-espresso-900 text-cream-50' : 'text-espresso-600 hover:text-espresso-950'
            }`}
          >
            Công nợ &amp; Thanh toán NCC
          </button>
          <button
            type="button"
            onClick={() => setTab('suppliers')}
            className={`rounded-xl px-4 py-2 text-xs font-bold transition ${
              tab === 'suppliers' ? 'bg-espresso-900 text-cream-50' : 'text-espresso-600 hover:text-espresso-950'
            }`}
          >
            Danh sách Nhà cung cấp ({suppliers.length})
          </button>
        </div>

        <button
          type="button"
          onClick={() => openSupModal(null)}
          className="inline-flex items-center gap-1.5 rounded-xl bg-roast-600 px-4 py-2.5 text-xs font-bold text-white hover:bg-roast-700"
        >
          <Plus className="h-4 w-4" />
          Thêm nhà cung cấp
        </button>
      </div>

      {/* TAB 1: PAYABLES */}
      {tab === 'payables' && (
        <div className="space-y-4">
          {payables && payables.suppliers.length > 0 && (
            <div className="grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-3">
              {payables.suppliers.map((s) => (
                <button
                  key={s.supplier_id}
                  type="button"
                  onClick={() =>
                    setSupplierFilter((cur) => (cur === s.supplier_id ? '' : s.supplier_id))
                  }
                  className={`rounded-2xl border p-4 text-left transition ${
                    supplierFilter === s.supplier_id
                      ? 'border-roast-500 bg-roast-50/70'
                      : 'border-cream-200 bg-white hover:border-cream-300'
                  }`}
                >
                  <div className="flex items-start justify-between gap-2">
                    <div>
                      <p className="font-mono text-[11px] font-bold text-espresso-500">
                        {s.supplier_code}
                      </p>
                      <p className="text-sm font-bold text-espresso-950">{s.supplier_name}</p>
                    </div>
                    {s.bank_bin && s.bank_account_no && (
                      <span title="Có VietQR">
                        <QrCode className="h-4 w-4 shrink-0 text-sky-600" />
                      </span>
                    )}
                  </div>
                  <div className="mt-3 flex items-end justify-between">
                    <div>
                      <p className="text-[10px] text-espresso-500">Công nợ còn lại</p>
                      <p className="text-base font-extrabold text-rose-700 tabular-nums">
                        {formatVnd(s.outstanding_balance)}
                      </p>
                    </div>
                    <div className="text-right text-[11px] text-espresso-500">
                      <p>{s.unpaid_po_count} phiếu nợ</p>
                      {s.overdue_po_count > 0 && (
                        <p className="font-bold text-rose-700">{s.overdue_po_count} quá hạn</p>
                      )}
                    </div>
                  </div>
                </button>
              ))}
            </div>
          )}

          <div className="flex flex-wrap items-center justify-between gap-3 rounded-2xl border border-cream-200 bg-white p-4">
            <p className="text-xs font-bold text-espresso-800">
              Phiếu nhập đã xác nhận kho {supplierFilter ? '(đang lọc theo NCC)' : ''}
            </p>
            <div className="flex items-center gap-3">
              {supplierFilter && (
                <button
                  type="button"
                  onClick={() => setSupplierFilter('')}
                  className="text-xs font-semibold text-roast-700 hover:underline"
                >
                  Xóa lọc NCC
                </button>
              )}
              <label className="inline-flex cursor-pointer items-center gap-2 text-xs font-bold text-espresso-800">
                <input
                  type="checkbox"
                  checked={overdueOnly}
                  onChange={(e) => setOverdueOnly(e.target.checked)}
                  className="h-4 w-4 accent-rose-600"
                />
                Chỉ hiện quá hạn
              </label>
            </div>
          </div>

          <div className="overflow-hidden rounded-2xl border border-cream-200 bg-white shadow-xs">
            <div className="overflow-x-auto">
              <table className="w-full min-w-[780px] text-left text-sm">
                <thead className="border-b border-cream-200 bg-cream-50 text-[11px] font-bold tracking-wider text-espresso-600 uppercase">
                  <tr>
                    <th className="px-4 py-3">Mã PO</th>
                    <th className="px-4 py-3">Nhà cung cấp</th>
                    <th className="px-4 py-3">Trạng thái nợ</th>
                    <th className="px-4 py-3">Hạn thanh toán</th>
                    <th className="px-4 py-3 text-right">Tổng tiền</th>
                    <th className="px-4 py-3 text-right">Đã trả</th>
                    <th className="px-4 py-3 text-right">Còn nợ</th>
                    <th className="px-4 py-3 text-right">Thao tác</th>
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
                  ) : !receivedPos || receivedPos.items.length === 0 ? (
                    <tr>
                      <td colSpan={8} className="px-4 py-12 text-center text-espresso-400">
                        Chưa có phiếu nhập đã nhận kho nào khớp bộ lọc.
                      </td>
                    </tr>
                  ) : (
                    receivedPos.items.map((po) => (
                      <tr key={po.id} className="hover:bg-cream-50/60">
                        <td className="px-4 py-3 font-mono text-xs font-bold">{po.po_number}</td>
                        <td className="px-4 py-3">
                          <p className="font-semibold text-espresso-950">{po.supplier_name}</p>
                          <p className="text-[11px] text-espresso-400">{po.supplier_code}</p>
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
                        <td className={`px-4 py-3 text-xs ${po.is_overdue ? 'font-bold text-rose-700' : 'text-espresso-600'}`}>
                          {po.due_date ?? '—'}
                        </td>
                        <td className="px-4 py-3 text-right font-semibold tabular-nums">
                          {formatVnd(po.total_amount)}
                        </td>
                        <td className="px-4 py-3 text-right font-semibold text-emerald-700 tabular-nums">
                          {formatVnd(po.paid_amount)}
                        </td>
                        <td className="px-4 py-3 text-right font-extrabold text-rose-700 tabular-nums">
                          {formatVnd(po.remaining_amount)}
                        </td>
                        <td className="px-4 py-3 text-right">
                          {po.remaining_amount > 0 ? (
                            <button
                              type="button"
                              onClick={() => openPayModal(po)}
                              className="inline-flex items-center gap-1 rounded-xl bg-roast-600 px-3 py-1.5 text-xs font-bold text-white hover:bg-roast-700"
                            >
                              <QrCode className="h-3.5 w-3.5" />
                              Thanh toán
                            </button>
                          ) : (
                            <span className="text-xs font-semibold text-emerald-700">Đã tất toán</span>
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

      {/* TAB 2: SUPPLIERS DIRECTORY */}
      {tab === 'suppliers' && (
        <div className="space-y-4">
          <div className="relative rounded-2xl border border-cream-200 bg-white p-4">
            <Search className="pointer-events-none absolute top-1/2 left-7 h-4 w-4 -translate-y-1/2 text-espresso-400" />
            <input
              value={search}
              onChange={(e) => setSearch(e.target.value)}
              placeholder="Tìm theo mã, tên, người liên hệ, SĐT…"
              className="w-full rounded-xl border border-cream-200 bg-cream-50/60 py-2.5 pr-4 pl-10 text-sm outline-none focus:border-roast-500 focus:bg-white"
            />
          </div>

          <div className="grid grid-cols-1 gap-4 md:grid-cols-2 lg:grid-cols-3">
            {loadingSuppliers ? (
              <Loader2 className="h-5 w-5 animate-spin text-roast-600" />
            ) : (
              suppliers.map((s) => (
                <div
                  key={s.id}
                  className="flex flex-col justify-between rounded-2xl border border-cream-200 bg-white p-5 shadow-xs"
                >
                  <div>
                    <div className="flex items-start justify-between gap-2">
                      <div>
                        <span className="font-mono text-[11px] font-bold text-roast-700">
                          {s.code}
                        </span>
                        <h3 className="mt-0.5 text-base font-bold text-espresso-950">{s.name}</h3>
                      </div>
                      <div className="flex items-center gap-1.5">
                        <button
                          type="button"
                          onClick={() => void openPriceModal(s)}
                          className="rounded-lg bg-cream-100 px-2.5 py-1.5 text-[11px] font-bold text-espresso-800 hover:bg-cream-200"
                          title="Quản lý bảng giá nguyên liệu"
                        >
                          Bảng giá
                        </button>
                        <button
                          type="button"
                          onClick={() => openSupModal(s)}
                          className="rounded-lg border border-cream-300 p-1.5 text-espresso-700 hover:bg-cream-100"
                          title="Sửa NCC"
                        >
                          <Edit2 className="h-3.5 w-3.5" />
                        </button>
                      </div>
                    </div>
                    <div className="mt-3 space-y-1 text-xs text-espresso-600">
                      <p>Liên hệ: <strong>{s.contact_name || '—'}</strong> · {s.phone || '—'}</p>
                      <p>Công nợ mặc định: <strong>{s.payment_term_days} ngày</strong></p>
                      {s.bank_bin && s.bank_account_no && (
                        <div className="mt-2 flex items-center gap-2 rounded-xl bg-sky-50 px-3 py-2 text-[11px] text-sky-900 ring-1 ring-sky-200">
                          <Building2 className="h-3.5 w-3.5 shrink-0 text-sky-600" />
                          <span className="truncate">
                            {findBankName(s.bank_bin)} · {s.bank_account_no}
                          </span>
                        </div>
                      )}
                    </div>
                  </div>
                </div>
              ))
            )}
          </div>
        </div>
      )}

      {/* SUPPLIER CREATE/EDIT MODAL */}
      {supModal.open && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-4">
          <form
            onSubmit={(e: FormEvent) => {
              e.preventDefault();
              saveSupMut.mutate();
            }}
            className="w-full max-w-2xl rounded-3xl bg-white shadow-2xl"
          >
            <div className="flex items-center justify-between border-b border-cream-200 px-6 py-4">
              <h3 className="text-lg font-bold text-espresso-950">
                {supModal.editing ? 'Cập nhật nhà cung cấp' : 'Thêm nhà cung cấp mới'}
              </h3>
              <button type="button" onClick={() => setSupModal({ open: false, editing: null })}>
                <X className="h-5 w-5" />
              </button>
            </div>
            <div className="grid grid-cols-1 gap-3 p-6 sm:grid-cols-2">
              <label className="text-xs font-bold text-espresso-700">
                Mã NCC *
                <input
                  required
                  value={supForm.code}
                  onChange={(e) => setSupForm((f) => ({ ...f, code: e.target.value }))}
                  placeholder="NCC-004"
                  className="mt-1 w-full rounded-xl border border-cream-300 px-3 py-2 text-sm font-mono uppercase"
                />
              </label>
              <label className="text-xs font-bold text-espresso-700">
                Hạn công nợ (ngày)
                <input
                  type="number"
                  min="0"
                  value={supForm.payment_term_days ?? 0}
                  onChange={(e) =>
                    setSupForm((f) => ({ ...f, payment_term_days: Number(e.target.value) }))
                  }
                  className="mt-1 w-full rounded-xl border border-cream-300 px-3 py-2 text-sm tabular-nums"
                />
              </label>
              <label className="text-xs font-bold text-espresso-700 sm:col-span-2">
                Tên nhà cung cấp *
                <input
                  required
                  value={supForm.name}
                  onChange={(e) => setSupForm((f) => ({ ...f, name: e.target.value }))}
                  className="mt-1 w-full rounded-xl border border-cream-300 px-3 py-2 text-sm"
                />
              </label>
              <label className="text-xs font-bold text-espresso-700">
                Người liên hệ
                <input
                  value={supForm.contact_name ?? ''}
                  onChange={(e) => setSupForm((f) => ({ ...f, contact_name: e.target.value }))}
                  className="mt-1 w-full rounded-xl border border-cream-300 px-3 py-2 text-sm"
                />
              </label>
              <label className="text-xs font-bold text-espresso-700">
                Số điện thoại
                <input
                  value={supForm.phone ?? ''}
                  onChange={(e) => setSupForm((f) => ({ ...f, phone: e.target.value }))}
                  className="mt-1 w-full rounded-xl border border-cream-300 px-3 py-2 text-sm"
                />
              </label>
              <label className="text-xs font-bold text-espresso-700 sm:col-span-2">
                Địa chỉ
                <input
                  value={supForm.address ?? ''}
                  onChange={(e) => setSupForm((f) => ({ ...f, address: e.target.value }))}
                  className="mt-1 w-full rounded-xl border border-cream-300 px-3 py-2 text-sm"
                />
              </label>
              <div className="sm:col-span-2 rounded-2xl bg-sky-50/70 p-3.5 ring-1 ring-sky-200">
                <p className="mb-2 text-[11px] font-bold text-sky-900">
                  Thông tin ngân hàng VietQR (tự sinh mã QR trả nợ NCC)
                </p>
                <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-3">
                  <select
                    value={supForm.bank_bin ?? ''}
                    onChange={(e) => setSupForm((f) => ({ ...f, bank_bin: e.target.value }))}
                    className="rounded-xl border border-sky-200 bg-white px-2.5 py-2 text-xs font-semibold"
                  >
                    <option value="">Chọn ngân hàng</option>
                    {VIETQR_BANKS.map((b) => (
                      <option key={b.bin} value={b.bin}>
                        {b.shortName}
                      </option>
                    ))}
                  </select>
                  <input
                    value={supForm.bank_account_no ?? ''}
                    onChange={(e) => setSupForm((f) => ({ ...f, bank_account_no: e.target.value }))}
                    placeholder="Số tài khoản"
                    className="rounded-xl border border-sky-200 bg-white px-2.5 py-2 text-xs font-mono"
                  />
                  <input
                    value={supForm.bank_account_name ?? ''}
                    onChange={(e) => setSupForm((f) => ({ ...f, bank_account_name: e.target.value }))}
                    placeholder="Tên chủ tài khoản"
                    className="rounded-xl border border-sky-200 bg-white px-2.5 py-2 text-xs uppercase"
                  />
                </div>
              </div>
              <label className="text-xs font-bold text-espresso-700 sm:col-span-2">
                Ghi chú
                <input
                  value={supForm.notes ?? ''}
                  onChange={(e) => setSupForm((f) => ({ ...f, notes: e.target.value }))}
                  className="mt-1 w-full rounded-xl border border-cream-300 px-3 py-2 text-sm"
                />
              </label>
            </div>
            <div className="flex justify-end gap-2 border-t border-cream-200 px-6 py-4">
              <button
                type="button"
                onClick={() => setSupModal({ open: false, editing: null })}
                className="rounded-xl border border-cream-300 px-4 py-2 text-xs font-bold"
              >
                Hủy
              </button>
              <button
                type="submit"
                disabled={saveSupMut.isPending}
                className="rounded-xl bg-roast-600 px-5 py-2 text-xs font-bold text-white"
              >
                Lưu NCC
              </button>
            </div>
          </form>
        </div>
      )}

      {/* SUPPLIER PAYMENT MODAL WITH VIETQR */}
      {payModal && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-4">
          <form
            onSubmit={(e: FormEvent) => {
              e.preventDefault();
              payMut.mutate();
            }}
            className="w-full max-w-lg rounded-3xl bg-white p-6 shadow-2xl"
          >
            <div className="flex items-start justify-between">
              <div>
                <h3 className="text-lg font-bold text-espresso-950">
                  Thanh toán công nợ {payModal.po_number}
                </h3>
                <p className="text-xs text-espresso-500">
                  {payModal.supplier_name} · Còn nợ:{' '}
                  <strong className="text-rose-700">{formatVnd(payModal.remaining_amount)}</strong>
                </p>
              </div>
              <button type="button" onClick={() => setPayModal(null)}>
                <X className="h-5 w-5" />
              </button>
            </div>

            <div className="mt-4 space-y-3">
              <label className="block text-xs font-bold text-espresso-700">
                Số tiền thanh toán đợt này (VNĐ) *
                <input
                  required
                  type="number"
                  min="1"
                  max={payModal.remaining_amount}
                  value={payAmount}
                  onChange={(e) => setPayAmount(e.target.value)}
                  className="mt-1 w-full rounded-xl border border-cream-300 px-3 py-2 text-base font-extrabold tabular-nums"
                />
              </label>
              <div className="grid grid-cols-2 gap-3">
                <label className="text-xs font-bold text-espresso-700">
                  Phương thức
                  <select
                    value={payMethod}
                    onChange={(e) => setPayMethod(e.target.value as PaymentMethod)}
                    className="mt-1 w-full rounded-xl border border-cream-300 px-3 py-2 text-xs"
                  >
                    <option value="bank_transfer">Chuyển khoản (VietQR)</option>
                    <option value="cash">Tiền mặt</option>
                    <option value="card">Thẻ</option>
                    <option value="ewallet">Ví điện tử</option>
                  </select>
                </label>
                <label className="text-xs font-bold text-espresso-700">
                  Nguồn quỹ chi
                  <select
                    value={fundSource}
                    onChange={(e) => setFundSource(e.target.value as FundSource)}
                    className="mt-1 w-full rounded-xl border border-cream-300 px-3 py-2 text-xs"
                  >
                    {Object.entries(FUND_SOURCE_LABELS).map(([k, v]) => (
                      <option key={k} value={k}>
                        {v}
                      </option>
                    ))}
                  </select>
                </label>
              </div>
              <label className="block text-xs font-bold text-espresso-700">
                Mã tham chiếu giao dịch
                <input
                  value={payRef}
                  onChange={(e) => setPayRef(e.target.value)}
                  placeholder="VD: FT26361..."
                  className="mt-1 w-full rounded-xl border border-cream-300 px-3 py-2 text-sm"
                />
              </label>
              <label className="block text-xs font-bold text-espresso-700">
                Ghi chú
                <input
                  value={payNote}
                  onChange={(e) => setPayNote(e.target.value)}
                  className="mt-1 w-full rounded-xl border border-cream-300 px-3 py-2 text-sm"
                />
              </label>

              {vietQrUrl && (
                <div className="flex flex-col items-center rounded-2xl border border-sky-200 bg-sky-50/70 p-3">
                  <p className="mb-2 text-xs font-bold text-sky-900">
                    Quét VietQR chuyển trả {payModal.supplier_name}
                  </p>
                  <img
                    src={vietQrUrl}
                    alt="VietQR thanh toán NCC"
                    className="h-52 rounded-xl border border-white bg-white p-1.5 shadow-sm"
                  />
                  <p className="mt-1.5 text-[11px] text-sky-800">
                    {findBankName(payModal.supplier_bank_bin)} · STK:{' '}
                    <strong>{payModal.supplier_bank_account_no}</strong>
                  </p>
                </div>
              )}
            </div>

            <div className="mt-5 flex justify-end gap-2">
              <button
                type="button"
                onClick={() => setPayModal(null)}
                className="rounded-xl border border-cream-300 px-4 py-2 text-xs font-bold"
              >
                Đóng
              </button>
              <button
                type="submit"
                disabled={payMut.isPending}
                className="rounded-xl bg-emerald-600 px-5 py-2 text-xs font-bold text-white hover:bg-emerald-700"
              >
                Xác nhận đã thanh toán
              </button>
            </div>
          </form>
        </div>
      )}

      {/* SUPPLIER PRICE LIST MODAL */}
      {priceModal && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-4">
          <form
            onSubmit={(e: FormEvent) => {
              e.preventDefault();
              savePriceListMut.mutate();
            }}
            className="flex max-h-[85vh] w-full max-w-3xl flex-col overflow-hidden rounded-3xl bg-white shadow-2xl"
          >
            <div className="flex items-center justify-between border-b border-cream-200 px-6 py-4">
              <div>
                <h3 className="text-lg font-bold text-espresso-950">
                  Bảng giá nguyên liệu: {priceModal.name}
                </h3>
                <p className="text-xs text-espresso-500">
                  {priceModal.code} · Công nợ hiện tại:{' '}
                  <strong className="text-rose-700">{formatVnd(priceModal.outstanding_balance)}</strong>
                </p>
              </div>
              <button type="button" onClick={() => setPriceModal(null)}>
                <X className="h-5 w-5" />
              </button>
            </div>
            <div className="flex-1 space-y-3 overflow-y-auto p-6">
              <div className="flex items-center justify-between">
                <span className="text-xs font-bold text-espresso-700 uppercase">
                  Mặt hàng cung cấp ({priceLines.length})
                </span>
                <button
                  type="button"
                  onClick={() => {
                    const used = new Set(priceLines.map((l) => l.ingredient_id));
                    const next = allIngredients.find((i) => !used.has(i.id)) ?? allIngredients[0];
                    if (!next) return;
                    setPriceLines((prev) => [
                      ...prev,
                      {
                        ingredient_id: next.id,
                        last_unit_price: String(next.last_purchase_price || 0),
                        lead_time_days: '1',
                        notes: '',
                      },
                    ]);
                  }}
                  className="inline-flex items-center gap-1 rounded-xl bg-cream-100 px-3 py-1.5 text-xs font-bold text-espresso-800 hover:bg-cream-200"
                >
                  <Plus className="h-3.5 w-3.5" /> Thêm nguyên liệu
                </button>
              </div>

              {priceLines.length === 0 ? (
                <p className="rounded-2xl border border-dashed border-cream-300 py-8 text-center text-xs text-espresso-500">
                  Chưa có nguyên liệu nào trong bảng giá của nhà cung cấp này.
                </p>
              ) : (
                priceLines.map((line, idx) => (
                  <div
                    key={`${line.ingredient_id}-${idx}`}
                    className="grid grid-cols-12 items-center gap-2 rounded-xl border border-cream-200 bg-cream-50/50 p-2.5"
                  >
                    <select
                      value={line.ingredient_id}
                      onChange={(e) =>
                        setPriceLines((prev) =>
                          prev.map((row, i) =>
                            i === idx ? { ...row, ingredient_id: e.target.value } : row,
                          ),
                        )
                      }
                      className="col-span-12 rounded-lg border border-cream-300 bg-white px-2 py-1.5 text-xs font-semibold sm:col-span-5"
                    >
                      {allIngredients.map((i) => (
                        <option key={i.id} value={i.id}>
                          {i.sku} — {i.name} ({i.purchase_unit})
                        </option>
                      ))}
                    </select>
                    <input
                      type="number"
                      min="0"
                      value={line.last_unit_price}
                      onChange={(e) =>
                        setPriceLines((prev) =>
                          prev.map((row, i) =>
                            i === idx ? { ...row, last_unit_price: e.target.value } : row,
                          ),
                        )
                      }
                      placeholder="Đơn giá VNĐ"
                      className="col-span-5 rounded-lg border border-cream-300 bg-white px-2 py-1.5 text-right text-xs font-bold tabular-nums sm:col-span-3"
                    />
                    <input
                      type="number"
                      min="0"
                      value={line.lead_time_days}
                      onChange={(e) =>
                        setPriceLines((prev) =>
                          prev.map((row, i) =>
                            i === idx ? { ...row, lead_time_days: e.target.value } : row,
                          ),
                        )
                      }
                      placeholder="Ngày giao"
                      className="col-span-4 rounded-lg border border-cream-300 bg-white px-2 py-1.5 text-right text-xs tabular-nums sm:col-span-2"
                    />
                    <button
                      type="button"
                      onClick={() => setPriceLines((prev) => prev.filter((_, i) => i !== idx))}
                      className="col-span-3 flex justify-end rounded-lg p-1.5 text-rose-500 hover:bg-rose-50 sm:col-span-2"
                    >
                      <X className="h-4 w-4" />
                    </button>
                  </div>
                ))
              )}
            </div>
            <div className="flex justify-end gap-2 border-t border-cream-200 px-6 py-4">
              <button
                type="button"
                onClick={() => setPriceModal(null)}
                className="rounded-xl border border-cream-300 px-4 py-2 text-xs font-bold"
              >
                Đóng
              </button>
              <button
                type="submit"
                disabled={savePriceListMut.isPending}
                className="rounded-xl bg-roast-600 px-5 py-2 text-xs font-bold text-white"
              >
                Lưu bảng giá
              </button>
            </div>
          </form>
        </div>
      )}
    </div>
  );
}
