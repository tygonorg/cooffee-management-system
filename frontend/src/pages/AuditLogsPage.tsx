import { useState } from 'react';
import { useQuery } from '@tanstack/react-query';
import {
  Search,
  ChevronLeft,
  ChevronRight,
  Eye,
  X,
  Loader2,
  AlertCircle,
  RefreshCw,
} from 'lucide-react';
import { api } from '../api/client';
import type { AuditLogEntry } from '../types';
import {
  AUDIT_ACTION_LABELS,
  ENTITY_TYPE_LABELS,
  formatDateTimeVN,
} from '../utils/format';

export function AuditLogsPage() {
  const [page, setPage] = useState(1);
  const [action, setAction] = useState('');
  const [entityType, setEntityType] = useState('');
  const [search, setSearch] = useState('');
  const [selected, setSelected] = useState<AuditLogEntry | null>(null);

  const pageSize = 15;

  const { data, isLoading, isError, error, refetch, isFetching } = useQuery({
    queryKey: ['audit-logs', { page, pageSize, action, entityType, search }],
    queryFn: () =>
      api.listAuditLogs({
        page,
        page_size: pageSize,
        action: action || undefined,
        entity_type: entityType || undefined,
        search: search || undefined,
      }),
  });

  const formatDetailsPretty = (raw: string) => {
    try {
      return JSON.stringify(JSON.parse(raw), null, 2);
    } catch {
      return raw;
    }
  };

  return (
    <div className="space-y-5">
      {/* Filters */}
      <section className="flex flex-col gap-3 rounded-2xl border border-cream-200 bg-white p-4 shadow-xs lg:flex-row lg:items-center lg:justify-between">
        <div className="flex flex-1 flex-col gap-2.5 sm:flex-row sm:flex-wrap sm:items-center">
          <div className="relative flex-1 sm:max-w-xs">
            <Search className="pointer-events-none absolute top-1/2 left-3 h-4 w-4 -translate-y-1/2 text-espresso-400" />
            <input
              type="text"
              value={search}
              onChange={(e) => {
                setSearch(e.target.value);
                setPage(1);
              }}
              placeholder="Tìm người thao tác hoặc chi tiết…"
              className="w-full rounded-xl border border-cream-300 bg-cream-50/50 py-2 pr-3 pl-9 text-sm outline-none focus:border-roast-500 focus:bg-white focus:ring-2 focus:ring-roast-500/20"
            />
          </div>

          <select
            value={action}
            onChange={(e) => {
              setAction(e.target.value);
              setPage(1);
            }}
            className="rounded-xl border border-cream-300 bg-cream-50/50 px-3 py-2 text-sm text-espresso-900 outline-none focus:border-roast-500 focus:bg-white"
          >
            <option value="">Tất cả hành động</option>
            {Object.entries(AUDIT_ACTION_LABELS).map(([key, meta]) => (
              <option key={key} value={key}>
                {meta.label}
              </option>
            ))}
          </select>

          <select
            value={entityType}
            onChange={(e) => {
              setEntityType(e.target.value);
              setPage(1);
            }}
            className="rounded-xl border border-cream-300 bg-cream-50/50 px-3 py-2 text-sm text-espresso-900 outline-none focus:border-roast-500 focus:bg-white"
          >
            <option value="">Tất cả đối tượng</option>
            {Object.entries(ENTITY_TYPE_LABELS).map(([key, label]) => (
              <option key={key} value={key}>
                {label}
              </option>
            ))}
          </select>
        </div>

        <button
          type="button"
          onClick={() => void refetch()}
          className="inline-flex items-center justify-center gap-2 rounded-xl border border-cream-300 bg-white px-3.5 py-2 text-sm font-semibold text-espresso-800 transition hover:bg-cream-50"
        >
          <RefreshCw className={`h-4 w-4 ${isFetching ? 'animate-spin' : ''}`} />
          Làm mới
        </button>
      </section>

      {/* Table */}
      <section className="overflow-hidden rounded-2xl border border-cream-200 bg-white shadow-xs">
        {isLoading ? (
          <div className="flex items-center justify-center py-16 text-sm text-espresso-500">
            <Loader2 className="mr-2 h-5 w-5 animate-spin text-roast-600" />
            Đang tải nhật ký thao tác…
          </div>
        ) : isError ? (
          <div className="flex items-center gap-2 p-6 text-sm text-rose-700">
            <AlertCircle className="h-5 w-5 shrink-0" />
            {error instanceof Error ? error.message : 'Không thể tải nhật ký.'}
          </div>
        ) : !data || data.items.length === 0 ? (
          <div className="py-16 text-center text-sm text-espresso-500">
            Chưa có bản ghi nhật ký phù hợp.
          </div>
        ) : (
          <>
            <div className="overflow-x-auto">
              <table className="w-full min-w-[760px] border-collapse text-left text-sm">
                <thead>
                  <tr className="border-b border-cream-200 bg-cream-50/80 text-[11px] font-semibold tracking-wider text-espresso-500 uppercase">
                    <th className="px-5 py-3.5">Thời gian</th>
                    <th className="px-4 py-3.5">Người thực hiện</th>
                    <th className="px-4 py-3.5">Hành động</th>
                    <th className="px-4 py-3.5">Đối tượng</th>
                    <th className="px-4 py-3.5">Tóm tắt</th>
                    <th className="px-5 py-3.5 text-right">Chi tiết</th>
                  </tr>
                </thead>
                <tbody className="divide-y divide-cream-100">
                  {data.items.map((log) => {
                    const actionMeta = AUDIT_ACTION_LABELS[log.action] ?? {
                      label: log.action,
                      color: 'bg-slate-100 text-slate-700 ring-slate-200',
                    };
                    return (
                      <tr key={log.id} className="transition hover:bg-cream-50/50">
                        <td className="px-5 py-3.5 text-xs text-espresso-600 tabular-nums whitespace-nowrap">
                          {formatDateTimeVN(log.created_at)}
                        </td>
                        <td className="px-4 py-3.5">
                          {log.user_full_name || log.username ? (
                            <div>
                              <p className="font-semibold text-espresso-900">
                                {log.user_full_name ?? log.username}
                              </p>
                              <p className="text-xs text-espresso-500">
                                @{log.username ?? '—'}
                              </p>
                            </div>
                          ) : (
                            <span className="text-xs font-medium text-espresso-400">
                              Hệ thống
                            </span>
                          )}
                        </td>
                        <td className="px-4 py-3.5">
                          <span
                            className={`inline-flex rounded-full px-2.5 py-1 text-xs font-semibold ring-1 ${actionMeta.color}`}
                          >
                            {actionMeta.label}
                          </span>
                        </td>
                        <td className="px-4 py-3.5 text-xs font-medium text-espresso-700">
                          {ENTITY_TYPE_LABELS[log.entity_type] ?? log.entity_type}
                        </td>
                        <td className="max-w-xs truncate px-4 py-3.5 font-mono text-[11px] text-espresso-500">
                          {log.details_json}
                        </td>
                        <td className="px-5 py-3.5 text-right">
                          <button
                            type="button"
                            onClick={() => setSelected(log)}
                            className="inline-flex items-center gap-1 rounded-lg px-2.5 py-1.5 text-xs font-semibold text-roast-700 transition hover:bg-roast-50"
                          >
                            <Eye className="h-3.5 w-3.5" />
                            Xem
                          </button>
                        </td>
                      </tr>
                    );
                  })}
                </tbody>
              </table>
            </div>

            {/* Pagination */}
            <div className="flex flex-col items-center justify-between gap-3 border-t border-cream-200 px-5 py-3.5 text-xs text-espresso-600 sm:flex-row">
              <p className="tabular-nums">
                Tổng cộng <strong className="text-espresso-950">{data.total}</strong> bản
                ghi · Trang <strong className="text-espresso-950">{data.page}</strong> /{' '}
                {data.total_pages}
              </p>
              <div className="flex items-center gap-2">
                <button
                  type="button"
                  disabled={data.page <= 1}
                  onClick={() => setPage((p) => Math.max(1, p - 1))}
                  className="inline-flex items-center gap-1 rounded-lg border border-cream-300 bg-white px-3 py-1.5 font-semibold transition hover:bg-cream-50 disabled:opacity-40"
                >
                  <ChevronLeft className="h-3.5 w-3.5" />
                  Trước
                </button>
                <button
                  type="button"
                  disabled={data.page >= data.total_pages}
                  onClick={() => setPage((p) => Math.min(data.total_pages, p + 1))}
                  className="inline-flex items-center gap-1 rounded-lg border border-cream-300 bg-white px-3 py-1.5 font-semibold transition hover:bg-cream-50 disabled:opacity-40"
                >
                  Sau
                  <ChevronRight className="h-3.5 w-3.5" />
                </button>
              </div>
            </div>
          </>
        )}
      </section>

      {/* Details Modal */}
      {selected && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-4 backdrop-blur-xs">
          <div className="w-full max-w-lg rounded-3xl border border-cream-200 bg-white p-6 shadow-2xl">
            <div className="mb-4 flex items-start justify-between">
              <div>
                <h3 className="text-lg font-bold text-espresso-950">
                  Chi tiết nhật ký thao tác
                </h3>
                <p className="mt-0.5 text-xs text-espresso-500 tabular-nums">
                  {formatDateTimeVN(selected.created_at)}
                </p>
              </div>
              <button
                type="button"
                onClick={() => setSelected(null)}
                className="rounded-lg p-1.5 text-espresso-400 hover:bg-cream-100 hover:text-espresso-700"
              >
                <X className="h-5 w-5" />
              </button>
            </div>
            <dl className="mb-4 grid grid-cols-2 gap-3 rounded-2xl bg-cream-50 p-4 text-xs">
              <div>
                <dt className="text-espresso-500">Hành động</dt>
                <dd className="mt-0.5 font-semibold text-espresso-900">
                  {AUDIT_ACTION_LABELS[selected.action]?.label ?? selected.action}
                </dd>
              </div>
              <div>
                <dt className="text-espresso-500">Người thực hiện</dt>
                <dd className="mt-0.5 font-semibold text-espresso-900">
                  {selected.user_full_name
                    ? `${selected.user_full_name} (@${selected.username})`
                    : 'Hệ thống'}
                </dd>
              </div>
              <div>
                <dt className="text-espresso-500">Đối tượng</dt>
                <dd className="mt-0.5 font-semibold text-espresso-900">
                  {ENTITY_TYPE_LABELS[selected.entity_type] ?? selected.entity_type}
                </dd>
              </div>
              <div>
                <dt className="text-espresso-500">Mã đối tượng</dt>
                <dd className="mt-0.5 truncate font-mono text-espresso-800">
                  {selected.entity_id ?? '—'}
                </dd>
              </div>
            </dl>
            <p className="mb-1.5 text-xs font-semibold text-espresso-700">
              Dữ liệu JSON
            </p>
            <pre className="max-h-64 overflow-auto rounded-2xl bg-espresso-950 p-4 font-mono text-xs text-roast-200">
              {formatDetailsPretty(selected.details_json)}
            </pre>
          </div>
        </div>
      )}
    </div>
  );
}
