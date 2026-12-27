import { useState, type FormEvent } from 'react';
import { useNavigate } from 'react-router-dom';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import QRCode from 'qrcode';
import {
  ArrowRightLeft,
  Check,
  Clock,
  Copy,
  ExternalLink,
  GitMerge,
  Loader2,
  Plus,
  Printer,
  QrCode,
  RefreshCw,
  Scissors,
  ShoppingCart,
  Trash2,
  Users,
  X,
} from 'lucide-react';
import { api } from '../api/client';
import { useAuth } from '../contexts/AuthContext';
import type { CafeTable, OrderDetail, Zone } from '../types';
import {
  TABLE_STATUS_META,
  formatElapsedMinutes,
  formatVnd,
  isManagementRole,
} from '../utils/format';

export function TablesPage() {
  const { user } = useAuth();
  const canManage = user ? isManagementRole(user.role) : false;
  const navigate = useNavigate();
  const queryClient = useQueryClient();

  const [zoneFilter, setZoneFilter] = useState<string>('all');
  const [feedback, setFeedback] = useState<{ kind: 'success' | 'error'; text: string } | null>(null);

  // Action modals
  const [transferSource, setTransferSource] = useState<CafeTable | null>(null);
  const [mergeSource, setMergeSource] = useState<CafeTable | null>(null);
  const [targetTableId, setTargetTableId] = useState<string>('');

  // Split order modal
  const [splitOrderData, setSplitOrderData] = useState<OrderDetail | null>(null);
  const [splitTargetTableId, setSplitTargetTableId] = useState<string>('');
  const [splitQtyMap, setSplitQtyMap] = useState<Record<string, number>>({});

  // Phase 6: QR modal state
  const [qrModalTable, setQrModalTable] = useState<CafeTable | null>(null);
  const [qrSvgMarkup, setQrSvgMarkup] = useState<string>('');
  const [qrCopied, setQrCopied] = useState(false);

  // Admin CRUD modals
  const [zoneModal, setZoneModal] = useState<{ open: boolean; editing: Zone | null }>({
    open: false,
    editing: null,
  });
  const [zoneName, setZoneName] = useState('');
  const [zoneOrder, setZoneOrder] = useState(0);

  const [tableModal, setTableModal] = useState<{ open: boolean; editing: CafeTable | null }>({
    open: false,
    editing: null,
  });
  const [tblZoneId, setTblZoneId] = useState('');
  const [tblName, setTblName] = useState('');
  const [tblCapacity, setTblCapacity] = useState(4);
  const [tblOrder, setTblOrder] = useState(0);

  const { data: zones = [], isLoading: zonesLoading } = useQuery({
    queryKey: ['zones'],
    queryFn: () => api.listZones(false),
  });

  const { data: tables = [], isLoading: tablesLoading } = useQuery({
    queryKey: ['tables'],
    queryFn: () => api.listTables({ include_inactive: false }),
    refetchInterval: 15_000,
  });

  const { data: storeSettings } = useQuery({
    queryKey: ['settings-public-hint'],
    queryFn: api.getSettings,
    staleTime: 60_000,
  });

  const buildTableQrUrl = (token: string) =>
    `${window.location.origin}/order/${encodeURIComponent(token)}`;

  const openQrModal = async (t: CafeTable) => {
    setQrModalTable(t);
    setQrCopied(false);
    setQrSvgMarkup('');
    if (!t.qr_token) return;
    try {
      const svg = await QRCode.toString(buildTableQrUrl(t.qr_token), {
        type: 'svg',
        margin: 2,
        width: 240,
        color: { dark: '#1e1612', light: '#ffffff' },
      });
      setQrSvgMarkup(svg);
    } catch {
      setQrSvgMarkup('');
    }
  };

  const rotateQrMut = useMutation({
    mutationFn: (tableId: string) => api.rotateTableQrToken(tableId),
    onSuccess: async (updated) => {
      setQrModalTable(updated);
      if (updated.qr_token) {
        const svg = await QRCode.toString(buildTableQrUrl(updated.qr_token), {
          type: 'svg',
          margin: 2,
          width: 240,
          color: { dark: '#1e1612', light: '#ffffff' },
        });
        setQrSvgMarkup(svg);
      }
      setFeedback({
        kind: 'success',
        text: `Đã tạo mã QR mới cho ${updated.name}. Mã QR cũ đã bị vô hiệu hóa.`,
      });
      refresh();
    },
    onError: (err) => {
      setFeedback({
        kind: 'error',
        text: err instanceof Error ? err.message : 'Đổi mã QR thất bại.',
      });
    },
  });

  const copyQrLink = async (token: string) => {
    try {
      await navigator.clipboard.writeText(buildTableQrUrl(token));
      setQrCopied(true);
      window.setTimeout(() => setQrCopied(false), 2000);
    } catch {
      setFeedback({ kind: 'error', text: 'Không thể sao chép liên kết vào bộ nhớ tạm.' });
    }
  };

  const printQrCard = (t: CafeTable) => {
    if (!t.qr_token || !qrSvgMarkup) return;
    const win = window.open('', '_blank', 'width=420,height=600');
    if (!win) return;
    const storeName = storeSettings?.store_name ?? 'Quán Cà Phê';
    const url = buildTableQrUrl(t.qr_token);
    win.document.write(`<!doctype html><html lang="vi"><head><meta charset="utf-8"><title>Thẻ QR ${t.name}</title>
      <style>
        body { font-family: system-ui, -apple-system, sans-serif; display:flex; align-items:center; justify-content:center; min-height:100vh; margin:0; background:#faf7f2; }
        .card { width: 320px; border: 2px solid #2b211a; border-radius: 24px; padding: 28px 24px; text-align:center; background:#fff; }
        h1 { font-size: 16px; margin: 0 0 4px; color:#2b211a; text-transform: uppercase; letter-spacing: 0.05em; }
        .zone { font-size: 12px; color: #7a5c46; font-weight: 600; margin: 0; }
        .table { font-size: 28px; font-weight: 800; color: #1e1612; margin: 4px 0 16px; }
        .qr { display:inline-block; padding: 10px; border: 1px solid #e5d8c8; border-radius: 16px; background:#fff; }
        .hint { font-size: 13px; font-weight: 700; color: #8c4a1d; margin: 14px 0 6px; }
        .sub { font-size: 11px; color: #6e5e54; margin: 0; }
        .url { font-size: 9px; color: #998a7f; word-break: break-all; margin-top: 10px; }
        @media print { body { background:#fff; } }
      </style></head><body>
      <div class="card">
        <h1>${storeName.replace(/</g, '&lt;')}</h1>
        <p class="zone">${t.zone_name.replace(/</g, '&lt;')}</p>
        <p class="table">${t.name.replace(/</g, '&lt;')}</p>
        <div class="qr">${qrSvgMarkup}</div>
        <p class="hint">Quét mã QR để gọi món tại bàn</p>
        <p class="sub">Yêu cầu sẽ được gửi trực tiếp tới quầy thu ngân</p>
        <p class="url">${url}</p>
      </div>
      <script>window.onload = () => { window.print(); };</script>
      </body></html>`);
    win.document.close();
  };

  const refresh = () => {
    void queryClient.invalidateQueries({ queryKey: ['zones'] });
    void queryClient.invalidateQueries({ queryKey: ['tables'] });
    void queryClient.invalidateQueries({ queryKey: ['overview'] });
  };

  const transferMut = useMutation({
    mutationFn: () => api.transferTable(transferSource!.id, targetTableId),
    onSuccess: () => {
      setFeedback({ kind: 'success', text: 'Đã chuyển bàn thành công.' });
      setTransferSource(null);
      setTargetTableId('');
      refresh();
    },
    onError: (err) => {
      setFeedback({
        kind: 'error',
        text: err instanceof Error ? err.message : 'Chuyển bàn thất bại.',
      });
    },
  });

  const mergeMut = useMutation({
    mutationFn: () => api.mergeTables(mergeSource!.id, targetTableId),
    onSuccess: (res) => {
      setFeedback({
        kind: 'success',
        text: `Đã ghép ${res.merged_item_count} dòng món sang ${res.order.table_name ?? 'bàn đích'}.`,
      });
      setMergeSource(null);
      setTargetTableId('');
      refresh();
    },
    onError: (err) => {
      setFeedback({
        kind: 'error',
        text: err instanceof Error ? err.message : 'Ghép bàn thất bại.',
      });
    },
  });

  const splitMut = useMutation({
    mutationFn: async () => {
      const items = Object.entries(splitQtyMap)
        .filter(([, q]) => q > 0)
        .map(([order_item_id, quantity]) => ({ order_item_id, quantity }));
      return api.splitOrder(splitOrderData!.id, {
        target_table_id: splitTargetTableId || null,
        items,
      });
    },
    onSuccess: (res) => {
      setFeedback({
        kind: 'success',
        text: `Đã tách thành đơn mới ${res.new_order.invoice_number}.`,
      });
      setSplitOrderData(null);
      setSplitQtyMap({});
      setSplitTargetTableId('');
      refresh();
    },
    onError: (err) => {
      setFeedback({
        kind: 'error',
        text: err instanceof Error ? err.message : 'Tách món thất bại.',
      });
    },
  });

  const statusMut = useMutation({
    mutationFn: ({ id, status }: { id: string; status: CafeTable['status'] }) =>
      api.updateTableStatus(id, status),
    onSuccess: refresh,
  });

  const saveZoneMut = useMutation({
    mutationFn: async () => {
      if (zoneModal.editing) {
        return api.updateZone(zoneModal.editing.id, {
          name: zoneName,
          sort_order: zoneOrder,
        });
      }
      return api.createZone({ name: zoneName, sort_order: zoneOrder, is_active: true });
    },
    onSuccess: () => {
      setZoneModal({ open: false, editing: null });
      setFeedback({ kind: 'success', text: 'Đã lưu khu vực thành công.' });
      refresh();
    },
    onError: (err) => {
      setFeedback({
        kind: 'error',
        text: err instanceof Error ? err.message : 'Lưu khu vực thất bại.',
      });
    },
  });

  const deleteZoneMut = useMutation({
    mutationFn: (id: string) => api.deleteZone(id),
    onSuccess: () => {
      setFeedback({ kind: 'success', text: 'Đã xóa khu vực.' });
      refresh();
    },
    onError: (err) => {
      setFeedback({
        kind: 'error',
        text: err instanceof Error ? err.message : 'Không thể xóa khu vực.',
      });
    },
  });

  const saveTableMut = useMutation({
    mutationFn: async () => {
      if (tableModal.editing) {
        return api.updateTable(tableModal.editing.id, {
          zone_id: tblZoneId,
          name: tblName,
          capacity: tblCapacity,
          sort_order: tblOrder,
        });
      }
      return api.createTable({
        zone_id: tblZoneId,
        name: tblName,
        capacity: tblCapacity,
        sort_order: tblOrder,
        is_active: true,
      });
    },
    onSuccess: () => {
      setTableModal({ open: false, editing: null });
      setFeedback({ kind: 'success', text: 'Đã lưu bàn thành công.' });
      refresh();
    },
    onError: (err) => {
      setFeedback({
        kind: 'error',
        text: err instanceof Error ? err.message : 'Lưu bàn thất bại.',
      });
    },
  });

  const openSplitModal = async (t: CafeTable) => {
    if (!t.active_order_id) return;
    try {
      const detail = await api.getOrder(t.active_order_id);
      setSplitOrderData(detail);
      setSplitQtyMap({});
      setSplitTargetTableId('');
    } catch (err) {
      setFeedback({
        kind: 'error',
        text: err instanceof Error ? err.message : 'Không tải được chi tiết đơn.',
      });
    }
  };

  const visibleTables =
    zoneFilter === 'all' ? tables : tables.filter((t) => t.zone_id === zoneFilter);

  const counts = {
    all: tables.length,
    available: tables.filter((t) => t.status === 'available').length,
    occupied: tables.filter((t) => t.status === 'occupied' || t.status === 'waiting_payment').length,
    reserved: tables.filter((t) => t.status === 'reserved').length,
  };

  if (zonesLoading || tablesLoading) {
    return (
      <div className="flex items-center justify-center py-20 text-sm text-espresso-500">
        <Loader2 className="mr-2 h-5 w-5 animate-spin text-roast-600" />
        Đang tải sơ đồ bàn…
      </div>
    );
  }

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

      {/* Summary & Controls */}
      <div className="flex flex-col gap-4 rounded-2xl border border-cream-200 bg-white p-4 shadow-xs sm:flex-row sm:items-center sm:justify-between">
        <div className="flex flex-wrap items-center gap-2">
          <span className="rounded-xl bg-cream-100 px-3 py-1.5 text-xs font-bold text-espresso-800 tabular-nums">
            Tổng: {counts.all} bàn
          </span>
          <span className="rounded-xl bg-emerald-50 px-3 py-1.5 text-xs font-bold text-emerald-700 ring-1 ring-emerald-200 tabular-nums">
            Trống: {counts.available}
          </span>
          <span className="rounded-xl bg-roast-50 px-3 py-1.5 text-xs font-bold text-roast-800 ring-1 ring-roast-200 tabular-nums">
            Đang phục vụ: {counts.occupied}
          </span>
          <span className="rounded-xl bg-violet-50 px-3 py-1.5 text-xs font-bold text-violet-700 ring-1 ring-violet-200 tabular-nums">
            Đặt trước: {counts.reserved}
          </span>
        </div>

        {canManage && (
          <div className="flex flex-wrap gap-2">
            <button
              type="button"
              onClick={() => {
                setZoneName('');
                setZoneOrder(zones.length + 1);
                setZoneModal({ open: true, editing: null });
              }}
              className="inline-flex items-center gap-1.5 rounded-xl border border-cream-300 bg-cream-50 px-3.5 py-2 text-xs font-bold text-espresso-800 hover:bg-cream-100"
            >
              <Plus className="h-3.5 w-3.5" />
              Thêm khu vực
            </button>
            <button
              type="button"
              onClick={() => {
                setTblZoneId(zones[0]?.id ?? '');
                setTblName('');
                setTblCapacity(4);
                setTblOrder(tables.length + 1);
                setTableModal({ open: true, editing: null });
              }}
              className="inline-flex items-center gap-1.5 rounded-xl bg-espresso-900 px-3.5 py-2 text-xs font-bold text-cream-50 hover:bg-espresso-800"
            >
              <Plus className="h-3.5 w-3.5" />
              Thêm bàn
            </button>
          </div>
        )}
      </div>

      {/* Zone Tabs */}
      <div className="flex flex-wrap items-center gap-2">
        <button
          type="button"
          onClick={() => setZoneFilter('all')}
          className={`rounded-xl px-4 py-2 text-xs font-bold transition ${
            zoneFilter === 'all'
              ? 'bg-espresso-900 text-cream-50'
              : 'bg-white text-espresso-700 ring-1 ring-cream-200 hover:bg-cream-100'
          }`}
        >
          Tất cả khu vực ({tables.length})
        </button>
        {zones.map((z) => {
          const zCount = tables.filter((t) => t.zone_id === z.id).length;
          return (
            <div key={z.id} className="inline-flex items-center gap-1">
              <button
                type="button"
                onClick={() => setZoneFilter(z.id)}
                className={`rounded-xl px-4 py-2 text-xs font-bold transition ${
                  zoneFilter === z.id
                    ? 'bg-roast-600 text-white'
                    : 'bg-white text-espresso-700 ring-1 ring-cream-200 hover:bg-cream-100'
                }`}
              >
                {z.name} ({zCount})
              </button>
              {canManage && zCount === 0 && (
                <button
                  type="button"
                  onClick={() => deleteZoneMut.mutate(z.id)}
                  className="rounded-lg p-1 text-rose-500 hover:bg-rose-50"
                  title="Xóa khu vực trống"
                >
                  <Trash2 className="h-3.5 w-3.5" />
                </button>
              )}
            </div>
          );
        })}
      </div>

      {/* Tables Grid */}
      <div className="grid grid-cols-1 gap-4 sm:grid-cols-2 lg:grid-cols-3 xl:grid-cols-4">
        {visibleTables.map((t) => {
          const meta = TABLE_STATUS_META[t.status];
          const hasOrder = Boolean(t.active_order_id);
          return (
            <div
              key={t.id}
              className={`flex flex-col justify-between rounded-2xl border p-4 shadow-xs transition ${meta.cardClass}`}
            >
              <div>
                <div className="flex items-start justify-between gap-2">
                  <div>
                    <p className="text-[11px] font-semibold text-espresso-500">{t.zone_name}</p>
                    <h3 className="text-lg font-extrabold text-espresso-950">{t.name}</h3>
                  </div>
                  <span
                    className={`inline-flex items-center gap-1.5 rounded-full px-2.5 py-1 text-[11px] font-bold ${meta.badgeClass}`}
                  >
                    <span className={`h-1.5 w-1.5 rounded-full ${meta.dotClass}`} />
                    {meta.label}
                  </span>
                </div>

                <div className="mt-2.5 flex items-center gap-3 text-xs text-espresso-600">
                  <span className="inline-flex items-center gap-1">
                    <Users className="h-3.5 w-3.5" />
                    {t.capacity} ghế
                  </span>
                  {t.opened_at && (
                    <span className="inline-flex items-center gap-1 font-semibold text-roast-700 tabular-nums">
                      <Clock className="h-3.5 w-3.5" />
                      {formatElapsedMinutes(t.opened_at)}
                    </span>
                  )}
                </div>

                {hasOrder && (
                  <div className="mt-3 rounded-xl bg-white/85 px-3 py-2 ring-1 ring-roast-200/70">
                    <div className="flex items-center justify-between text-xs">
                      <span className="font-mono font-semibold text-espresso-700">
                        {t.active_invoice_number}
                      </span>
                      <span className="font-extrabold text-roast-700 tabular-nums">
                        {formatVnd(t.current_total ?? 0)}
                      </span>
                    </div>
                  </div>
                )}
              </div>

              <div className="mt-4 space-y-2 border-t border-black/5 pt-3">
                <div className="flex gap-1.5">
                  <button
                    type="button"
                    onClick={() =>
                      navigate(
                        hasOrder
                          ? `/pos?orderId=${encodeURIComponent(t.active_order_id!)}`
                          : `/pos?tableId=${encodeURIComponent(t.id)}`,
                      )
                    }
                    className="flex flex-1 items-center justify-center gap-1.5 rounded-xl bg-espresso-900 py-2 text-xs font-bold text-cream-50 transition hover:bg-espresso-800"
                  >
                    <ShoppingCart className="h-3.5 w-3.5" />
                    {hasOrder ? 'Mở đơn trên POS' : 'Mở bàn & Gọi món'}
                  </button>
                  <button
                    type="button"
                    onClick={() => void openQrModal(t)}
                    title="Mã QR gọi món tại bàn"
                    className="flex items-center justify-center gap-1 rounded-xl border border-roast-300 bg-roast-50 px-3 py-2 text-xs font-bold text-roast-800 transition hover:bg-roast-100"
                  >
                    <QrCode className="h-3.5 w-3.5" />
                    QR
                  </button>
                </div>

                {hasOrder ? (
                  <div className="grid grid-cols-3 gap-1.5">
                    <button
                      type="button"
                      onClick={() => {
                        setTransferSource(t);
                        setTargetTableId('');
                      }}
                      className="flex items-center justify-center gap-1 rounded-lg bg-white py-1.5 text-[11px] font-semibold text-espresso-700 ring-1 ring-cream-300 hover:bg-cream-50"
                    >
                      <ArrowRightLeft className="h-3 w-3" />
                      Chuyển
                    </button>
                    <button
                      type="button"
                      onClick={() => {
                        setMergeSource(t);
                        setTargetTableId('');
                      }}
                      className="flex items-center justify-center gap-1 rounded-lg bg-white py-1.5 text-[11px] font-semibold text-espresso-700 ring-1 ring-cream-300 hover:bg-cream-50"
                    >
                      <GitMerge className="h-3 w-3" />
                      Ghép
                    </button>
                    <button
                      type="button"
                      onClick={() => void openSplitModal(t)}
                      className="flex items-center justify-center gap-1 rounded-lg bg-white py-1.5 text-[11px] font-semibold text-espresso-700 ring-1 ring-cream-300 hover:bg-cream-50"
                    >
                      <Scissors className="h-3 w-3" />
                      Tách
                    </button>
                  </div>
                ) : (
                  <div className="flex items-center justify-between gap-2">
                    <button
                      type="button"
                      onClick={() =>
                        statusMut.mutate({
                          id: t.id,
                          status: t.status === 'reserved' ? 'available' : 'reserved',
                        })
                      }
                      className="flex-1 rounded-lg bg-white py-1.5 text-[11px] font-semibold text-espresso-700 ring-1 ring-cream-300 hover:bg-cream-50"
                    >
                      {t.status === 'reserved' ? 'Hủy đặt trước' : 'Đánh dấu đặt trước'}
                    </button>
                    {canManage && (
                      <button
                        type="button"
                        onClick={() => {
                          setTblZoneId(t.zone_id);
                          setTblName(t.name);
                          setTblCapacity(t.capacity);
                          setTblOrder(t.sort_order);
                          setTableModal({ open: true, editing: t });
                        }}
                        className="rounded-lg bg-white px-2.5 py-1.5 text-[11px] font-semibold text-roast-700 ring-1 ring-cream-300 hover:bg-roast-50"
                      >
                        Sửa
                      </button>
                    )}
                  </div>
                )}
              </div>
            </div>
          );
        })}
      </div>

      {/* Transfer Modal */}
      {transferSource && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/55 p-4">
          <div className="w-full max-w-md rounded-3xl bg-white p-6 shadow-2xl">
            <h3 className="text-lg font-bold text-espresso-950">
              Chuyển bàn từ {transferSource.name}
            </h3>
            <p className="mt-1 text-xs text-espresso-500">
              Di chuyển toàn bộ đơn đang mở sang bàn mới.
            </p>
            <select
              value={targetTableId}
              onChange={(e) => setTargetTableId(e.target.value)}
              className="mt-4 w-full rounded-xl border border-cream-300 px-3 py-2.5 text-sm font-semibold outline-none focus:border-roast-500"
            >
              <option value="">-- Chọn bàn đích --</option>
              {tables
                .filter((t) => t.id !== transferSource.id)
                .map((t) => (
                  <option key={t.id} value={t.id}>
                    {t.zone_name} · {t.name} ({TABLE_STATUS_META[t.status].label})
                  </option>
                ))}
            </select>
            <div className="mt-5 flex justify-end gap-2">
              <button
                type="button"
                onClick={() => setTransferSource(null)}
                className="rounded-xl border border-cream-300 px-4 py-2 text-xs font-bold text-espresso-700"
              >
                Đóng
              </button>
              <button
                type="button"
                disabled={!targetTableId || transferMut.isPending}
                onClick={() => transferMut.mutate()}
                className="rounded-xl bg-roast-600 px-5 py-2 text-xs font-bold text-white disabled:opacity-50"
              >
                Xác nhận chuyển
              </button>
            </div>
          </div>
        </div>
      )}

      {/* Merge Modal */}
      {mergeSource && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/55 p-4">
          <div className="w-full max-w-md rounded-3xl bg-white p-6 shadow-2xl">
            <h3 className="text-lg font-bold text-espresso-950">
              Ghép bàn {mergeSource.name} vào bàn khác
            </h3>
            <p className="mt-1 text-xs text-espresso-500">
              Chọn một bàn khác đang phục vụ để gộp toàn bộ món vào đơn đích.
            </p>
            <select
              value={targetTableId}
              onChange={(e) => setTargetTableId(e.target.value)}
              className="mt-4 w-full rounded-xl border border-cream-300 px-3 py-2.5 text-sm font-semibold outline-none focus:border-roast-500"
            >
              <option value="">-- Chọn bàn đang mở để ghép --</option>
              {tables
                .filter((t) => t.id !== mergeSource.id && Boolean(t.active_order_id))
                .map((t) => (
                  <option key={t.id} value={t.id}>
                    {t.zone_name} · {t.name} ({t.active_invoice_number} — {formatVnd(t.current_total ?? 0)})
                  </option>
                ))}
            </select>
            <div className="mt-5 flex justify-end gap-2">
              <button
                type="button"
                onClick={() => setMergeSource(null)}
                className="rounded-xl border border-cream-300 px-4 py-2 text-xs font-bold text-espresso-700"
              >
                Đóng
              </button>
              <button
                type="button"
                disabled={!targetTableId || mergeMut.isPending}
                onClick={() => mergeMut.mutate()}
                className="rounded-xl bg-roast-600 px-5 py-2 text-xs font-bold text-white disabled:opacity-50"
              >
                Xác nhận ghép bàn
              </button>
            </div>
          </div>
        </div>
      )}

      {/* Split Order Modal */}
      {splitOrderData && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/55 p-4">
          <div className="flex max-h-[88vh] w-full max-w-lg flex-col overflow-hidden rounded-3xl bg-white shadow-2xl">
            <div className="flex items-center justify-between border-b border-cream-200 px-6 py-4">
              <div>
                <h3 className="text-lg font-bold text-espresso-950">
                  Tách món từ {splitOrderData.invoice_number}
                </h3>
                <p className="text-xs text-espresso-500">
                  Chọn số lượng món muốn tách sang hóa đơn / bàn mới.
                </p>
              </div>
              <button type="button" onClick={() => setSplitOrderData(null)}>
                <X className="h-5 w-5 text-espresso-500" />
              </button>
            </div>
            <div className="flex-1 space-y-4 overflow-y-auto p-6">
              <div>
                <label className="mb-1 block text-xs font-bold text-espresso-700">
                  Bàn nhận đơn mới (để trống nếu giữ cùng bàn)
                </label>
                <select
                  value={splitTargetTableId}
                  onChange={(e) => setSplitTargetTableId(e.target.value)}
                  className="w-full rounded-xl border border-cream-300 px-3 py-2 text-sm outline-none"
                >
                  <option value="">Giữ cùng bàn hiện tại</option>
                  {tables.map((t) => (
                    <option key={t.id} value={t.id}>
                      {t.zone_name} · {t.name}
                    </option>
                  ))}
                </select>
              </div>

              <div className="space-y-2">
                {splitOrderData.items.map((item) => (
                  <div
                    key={item.id}
                    className="flex items-center justify-between gap-3 rounded-xl border border-cream-200 bg-cream-50/50 px-3.5 py-2.5"
                  >
                    <div className="min-w-0">
                      <p className="text-xs font-bold text-espresso-950">
                        {item.product_name_snapshot}
                        {item.variant_name_snapshot ? ` (${item.variant_name_snapshot})` : ''}
                      </p>
                      <p className="text-[11px] text-espresso-500">
                        Hiện có: {item.quantity} · {formatVnd(item.unit_price)}/món
                      </p>
                    </div>
                    <input
                      type="number"
                      min={0}
                      max={item.quantity}
                      value={splitQtyMap[item.id] ?? 0}
                      onChange={(e) =>
                        setSplitQtyMap((prev) => ({
                          ...prev,
                          [item.id]: Math.min(
                            item.quantity,
                            Math.max(0, Number(e.target.value) || 0),
                          ),
                        }))
                      }
                      className="w-20 rounded-lg border border-cream-300 bg-white px-2.5 py-1.5 text-center text-sm font-bold tabular-nums"
                    />
                  </div>
                ))}
              </div>
            </div>
            <div className="flex justify-end gap-2 border-t border-cream-200 px-6 py-4">
              <button
                type="button"
                onClick={() => setSplitOrderData(null)}
                className="rounded-xl border border-cream-300 px-4 py-2 text-xs font-bold text-espresso-700"
              >
                Hủy
              </button>
              <button
                type="button"
                disabled={
                  splitMut.isPending ||
                  Object.values(splitQtyMap).every((q) => !q || q <= 0)
                }
                onClick={() => splitMut.mutate()}
                className="rounded-xl bg-roast-600 px-5 py-2 text-xs font-bold text-white disabled:opacity-50"
              >
                Xác nhận tách đơn
              </button>
            </div>
          </div>
        </div>
      )}

      {/* Zone Modal */}
      {zoneModal.open && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/55 p-4">
          <form
            onSubmit={(e: FormEvent) => {
              e.preventDefault();
              saveZoneMut.mutate();
            }}
            className="w-full max-w-sm space-y-4 rounded-3xl bg-white p-6 shadow-2xl"
          >
            <h3 className="text-lg font-bold text-espresso-950">
              {zoneModal.editing ? 'Cập nhật khu vực' : 'Thêm khu vực mới'}
            </h3>
            <div>
              <label className="mb-1 block text-xs font-bold text-espresso-700">Tên khu vực</label>
              <input
                required
                type="text"
                value={zoneName}
                onChange={(e) => setZoneName(e.target.value)}
                placeholder="VD: Phòng máy lạnh, Sân thượng…"
                className="w-full rounded-xl border border-cream-300 px-3 py-2 text-sm outline-none focus:border-roast-500"
              />
            </div>
            <div>
              <label className="mb-1 block text-xs font-bold text-espresso-700">Thứ tự hiển thị</label>
              <input
                type="number"
                value={zoneOrder}
                onChange={(e) => setZoneOrder(Number(e.target.value) || 0)}
                className="w-full rounded-xl border border-cream-300 px-3 py-2 text-sm outline-none focus:border-roast-500"
              />
            </div>
            <div className="flex justify-end gap-2 pt-2">
              <button
                type="button"
                onClick={() => setZoneModal({ open: false, editing: null })}
                className="rounded-xl border border-cream-300 px-4 py-2 text-xs font-bold text-espresso-700"
              >
                Hủy
              </button>
              <button
                type="submit"
                disabled={saveZoneMut.isPending}
                className="rounded-xl bg-espresso-900 px-5 py-2 text-xs font-bold text-cream-50"
              >
                Lưu khu vực
              </button>
            </div>
          </form>
        </div>
      )}

      {/* Table Modal */}
      {tableModal.open && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/55 p-4">
          <form
            onSubmit={(e: FormEvent) => {
              e.preventDefault();
              saveTableMut.mutate();
            }}
            className="w-full max-w-sm space-y-4 rounded-3xl bg-white p-6 shadow-2xl"
          >
            <h3 className="text-lg font-bold text-espresso-950">
              {tableModal.editing ? 'Chỉnh sửa bàn' : 'Thêm bàn mới'}
            </h3>
            <div>
              <label className="mb-1 block text-xs font-bold text-espresso-700">Khu vực</label>
              <select
                required
                value={tblZoneId}
                onChange={(e) => setTblZoneId(e.target.value)}
                className="w-full rounded-xl border border-cream-300 px-3 py-2 text-sm outline-none"
              >
                {zones.map((z) => (
                  <option key={z.id} value={z.id}>
                    {z.name}
                  </option>
                ))}
              </select>
            </div>
            <div>
              <label className="mb-1 block text-xs font-bold text-espresso-700">Tên bàn</label>
              <input
                required
                type="text"
                value={tblName}
                onChange={(e) => setTblName(e.target.value)}
                placeholder="VD: Bàn 105"
                className="w-full rounded-xl border border-cream-300 px-3 py-2 text-sm outline-none focus:border-roast-500"
              />
            </div>
            <div className="grid grid-cols-2 gap-3">
              <div>
                <label className="mb-1 block text-xs font-bold text-espresso-700">Số ghế</label>
                <input
                  type="number"
                  min={1}
                  value={tblCapacity}
                  onChange={(e) => setTblCapacity(Math.max(1, Number(e.target.value) || 1))}
                  className="w-full rounded-xl border border-cream-300 px-3 py-2 text-sm outline-none"
                />
              </div>
              <div>
                <label className="mb-1 block text-xs font-bold text-espresso-700">Thứ tự</label>
                <input
                  type="number"
                  value={tblOrder}
                  onChange={(e) => setTblOrder(Number(e.target.value) || 0)}
                  className="w-full rounded-xl border border-cream-300 px-3 py-2 text-sm outline-none"
                />
              </div>
            </div>
            <div className="flex justify-end gap-2 pt-2">
              <button
                type="button"
                onClick={() => setTableModal({ open: false, editing: null })}
                className="rounded-xl border border-cream-300 px-4 py-2 text-xs font-bold text-espresso-700"
              >
                Hủy
              </button>
              <button
                type="submit"
                disabled={saveTableMut.isPending}
                className="rounded-xl bg-espresso-900 px-5 py-2 text-xs font-bold text-cream-50"
              >
                Lưu bàn
              </button>
            </div>
          </form>
        </div>
      )}

      {/* Phase 6: Offline SVG QR Order Modal */}
      {qrModalTable && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/55 p-4">
          <div className="w-full max-w-md rounded-3xl bg-white p-6 shadow-2xl">
            <div className="flex items-start justify-between gap-2">
              <div>
                <p className="text-[11px] font-bold uppercase tracking-wide text-roast-600">
                  {qrModalTable.zone_name} · QR gọi món tại bàn (Offline LAN)
                </p>
                <h3 className="text-xl font-extrabold text-espresso-950">{qrModalTable.name}</h3>
              </div>
              <button
                type="button"
                onClick={() => setQrModalTable(null)}
                className="rounded-xl p-1 text-espresso-500 hover:bg-cream-100"
              >
                <X className="h-5 w-5" />
              </button>
            </div>

            {qrModalTable.qr_token ? (
              <div className="mt-4 space-y-4">
                <div className="flex flex-col items-center rounded-2xl border border-cream-200 bg-cream-50/70 p-4">
                  {qrSvgMarkup ? (
                    <div
                      className="rounded-xl bg-white p-2 shadow-xs"
                      dangerouslySetInnerHTML={{ __html: qrSvgMarkup }}
                    />
                  ) : (
                    <div className="flex h-60 w-60 items-center justify-center text-xs text-espresso-500">
                      <Loader2 className="mr-2 h-4 w-4 animate-spin" />
                      Đang tạo mã QR…
                    </div>
                  )}
                  <p className="mt-3 max-w-full break-all rounded-lg bg-white px-2.5 py-1.5 font-mono text-[10px] text-espresso-600 ring-1 ring-cream-200">
                    {buildTableQrUrl(qrModalTable.qr_token)}
                  </p>
                </div>

                <div className="grid grid-cols-2 gap-2">
                  <button
                    type="button"
                    onClick={() => void copyQrLink(qrModalTable.qr_token!)}
                    className="inline-flex items-center justify-center gap-1.5 rounded-xl border border-cream-300 bg-white py-2.5 text-xs font-bold text-espresso-800 hover:bg-cream-50"
                  >
                    {qrCopied ? (
                      <>
                        <Check className="h-3.5 w-3.5 text-emerald-600" />
                        Đã sao chép!
                      </>
                    ) : (
                      <>
                        <Copy className="h-3.5 w-3.5" />
                        Copy link
                      </>
                    )}
                  </button>
                  <a
                    href={buildTableQrUrl(qrModalTable.qr_token)}
                    target="_blank"
                    rel="noreferrer"
                    className="inline-flex items-center justify-center gap-1.5 rounded-xl bg-roast-600 py-2.5 text-xs font-bold text-white hover:bg-roast-700"
                  >
                    <ExternalLink className="h-3.5 w-3.5" />
                    Mở trang gọi món
                  </a>
                </div>

                <div className="flex flex-wrap items-center justify-between gap-2 border-t border-cream-200 pt-3">
                  <button
                    type="button"
                    onClick={() => printQrCard(qrModalTable)}
                    className="inline-flex items-center gap-1.5 rounded-xl bg-espresso-900 px-4 py-2 text-xs font-bold text-cream-50 hover:bg-espresso-800"
                  >
                    <Printer className="h-3.5 w-3.5" />
                    In thẻ QR để bàn
                  </button>
                  {canManage && (
                    <button
                      type="button"
                      disabled={rotateQrMut.isPending}
                      onClick={() => {
                        if (
                          window.confirm(
                            `Đổi mã QR mới cho ${qrModalTable.name}? Mã QR đang dán trên bàn sẽ bị vô hiệu hóa ngay lập tức.`,
                          )
                        ) {
                          rotateQrMut.mutate(qrModalTable.id);
                        }
                      }}
                      className="inline-flex items-center gap-1.5 rounded-xl border border-rose-200 bg-rose-50 px-3.5 py-2 text-xs font-bold text-rose-700 hover:bg-rose-100 disabled:opacity-50"
                    >
                      <RefreshCw
                        className={`h-3.5 w-3.5 ${rotateQrMut.isPending ? 'animate-spin' : ''}`}
                      />
                      Đổi mã QR mới
                    </button>
                  )}
                </div>
              </div>
            ) : (
              <p className="mt-4 text-sm text-espresso-600">
                Bàn chưa có mã QR. Vui lòng khởi động lại máy chủ hoặc bấm đổi mã mới.
              </p>
            )}
          </div>
        </div>
      )}
    </div>
  );
}
