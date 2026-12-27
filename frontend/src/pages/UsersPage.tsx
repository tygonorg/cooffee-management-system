import { useState, type FormEvent } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import {
  Search,
  UserPlus,
  Pencil,
  KeyRound,
  Lock,
  Unlock,
  ShieldCheck,
  X,
  Loader2,
  AlertCircle,
  CheckCircle2,
  Trash2,
} from 'lucide-react';
import { api } from '../api/client';
import { useAuth } from '../contexts/AuthContext';
import type {
  CreateUserPayload,
  UpdateUserPayload,
  User,
  UserRole,
} from '../types';
import {
  ROLE_META,
  formatDateVN,
  getInitials,
  roleLabel,
} from '../utils/format';

type ModalMode =
  | { type: 'none' }
  | { type: 'create' }
  | { type: 'edit'; user: User }
  | { type: 'password'; user: User }
  | { type: 'pin'; user: User };

export function UsersPage() {
  const { user: currentUser } = useAuth();
  const queryClient = useQueryClient();

  const [search, setSearch] = useState('');
  const [roleFilter, setRoleFilter] = useState<UserRole | ''>('');
  const [statusFilter, setStatusFilter] = useState<'true' | 'false' | ''>('');
  const [modal, setModal] = useState<ModalMode>({ type: 'none' });
  const [toast, setToast] = useState<{ kind: 'success' | 'error'; text: string } | null>(null);

  const showToast = (kind: 'success' | 'error', text: string) => {
    setToast({ kind, text });
    window.setTimeout(() => {
      setToast((prev) => (prev?.text === text ? null : prev));
    }, 4000);
  };

  const { data: users = [], isLoading, isError, error } = useQuery({
    queryKey: ['users', { search, role: roleFilter, is_active: statusFilter }],
    queryFn: () =>
      api.listUsers({
        search: search || undefined,
        role: roleFilter || undefined,
        is_active: statusFilter || undefined,
      }),
  });

  const refreshUsers = () => {
    void queryClient.invalidateQueries({ queryKey: ['users'] });
    void queryClient.invalidateQueries({ queryKey: ['overview'] });
    void queryClient.invalidateQueries({ queryKey: ['audit-logs'] });
  };

  const toggleStatusMutation = useMutation({
    mutationFn: ({ id, is_active }: { id: string; is_active: boolean }) =>
      api.updateUserStatus(id, is_active),
    onSuccess: (updated) => {
      refreshUsers();
      showToast(
        'success',
        updated.is_active
          ? `Đã mở khóa tài khoản @${updated.username}.`
          : `Đã khóa tài khoản @${updated.username}.`,
      );
    },
    onError: (err) => {
      showToast('error', err instanceof Error ? err.message : 'Không thể đổi trạng thái.');
    },
  });

  const canManageTarget = (target: User) => {
    if (!currentUser) return false;
    if (currentUser.role === 'admin') return true;
    return target.role !== 'admin';
  };

  const allowedRolesForForm: UserRole[] =
    currentUser?.role === 'admin'
      ? ['admin', 'manager', 'cashier', 'barista']
      : ['manager', 'cashier', 'barista'];

  return (
    <div className="space-y-5">
      {toast && (
        <div
          className={`flex items-center gap-2.5 rounded-2xl border px-4 py-3 text-sm font-medium ${
            toast.kind === 'success'
              ? 'border-emerald-200 bg-emerald-50 text-emerald-800'
              : 'border-rose-200 bg-rose-50 text-rose-800'
          }`}
        >
          {toast.kind === 'success' ? (
            <CheckCircle2 className="h-4 w-4 shrink-0 text-emerald-600" />
          ) : (
            <AlertCircle className="h-4 w-4 shrink-0 text-rose-600" />
          )}
          <span>{toast.text}</span>
        </div>
      )}

      {/* Toolbar */}
      <section className="flex flex-col gap-3 rounded-2xl border border-cream-200 bg-white p-4 shadow-xs sm:flex-row sm:items-center sm:justify-between">
        <div className="flex flex-1 flex-col gap-2.5 sm:flex-row sm:items-center">
          <div className="relative flex-1 sm:max-w-xs">
            <Search className="pointer-events-none absolute top-1/2 left-3 h-4 w-4 -translate-y-1/2 text-espresso-400" />
            <input
              type="text"
              value={search}
              onChange={(e) => setSearch(e.target.value)}
              placeholder="Tìm tên hoặc tài khoản…"
              className="w-full rounded-xl border border-cream-300 bg-cream-50/50 py-2 pr-3 pl-9 text-sm text-espresso-950 outline-none focus:border-roast-500 focus:bg-white focus:ring-2 focus:ring-roast-500/20"
            />
          </div>

          <select
            value={roleFilter}
            onChange={(e) => setRoleFilter(e.target.value as UserRole | '')}
            className="rounded-xl border border-cream-300 bg-cream-50/50 px-3 py-2 text-sm text-espresso-900 outline-none focus:border-roast-500 focus:bg-white"
          >
            <option value="">Tất cả vai trò</option>
            <option value="admin">Chủ quán (Admin)</option>
            <option value="manager">Quản lý ca</option>
            <option value="cashier">Thu ngân / Phục vụ</option>
            <option value="barista">Pha chế (Barista)</option>
          </select>

          <select
            value={statusFilter}
            onChange={(e) => setStatusFilter(e.target.value as 'true' | 'false' | '')}
            className="rounded-xl border border-cream-300 bg-cream-50/50 px-3 py-2 text-sm text-espresso-900 outline-none focus:border-roast-500 focus:bg-white"
          >
            <option value="">Tất cả trạng thái</option>
            <option value="true">Đang hoạt động</option>
            <option value="false">Đã khóa</option>
          </select>
        </div>

        <button
          type="button"
          onClick={() => setModal({ type: 'create' })}
          className="inline-flex items-center justify-center gap-2 rounded-xl bg-espresso-900 px-4 py-2.5 text-sm font-semibold text-cream-50 shadow-sm transition hover:bg-espresso-800"
        >
          <UserPlus className="h-4 w-4" />
          Thêm nhân viên
        </button>
      </section>

      {/* Table */}
      <section className="overflow-hidden rounded-2xl border border-cream-200 bg-white shadow-xs">
        {isLoading ? (
          <div className="flex items-center justify-center py-16 text-sm text-espresso-500">
            <Loader2 className="mr-2 h-5 w-5 animate-spin text-roast-600" />
            Đang tải danh sách nhân sự…
          </div>
        ) : isError ? (
          <div className="flex items-center gap-2 p-6 text-sm text-rose-700">
            <AlertCircle className="h-5 w-5 shrink-0" />
            {error instanceof Error ? error.message : 'Không thể tải danh sách.'}
          </div>
        ) : users.length === 0 ? (
          <div className="py-16 text-center text-sm text-espresso-500">
            Không tìm thấy nhân viên nào khớp bộ lọc.
          </div>
        ) : (
          <div className="overflow-x-auto">
            <table className="w-full min-w-[780px] border-collapse text-left text-sm">
              <thead>
                <tr className="border-b border-cream-200 bg-cream-50/80 text-[11px] font-semibold tracking-wider text-espresso-500 uppercase">
                  <th className="px-5 py-3.5">Nhân viên</th>
                  <th className="px-4 py-3.5">Vai trò</th>
                  <th className="px-4 py-3.5">Mã PIN</th>
                  <th className="px-4 py-3.5">Trạng thái</th>
                  <th className="px-4 py-3.5">Ngày tạo</th>
                  <th className="px-5 py-3.5 text-right">Thao tác</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-cream-100">
                {users.map((u) => {
                  const meta = ROLE_META[u.role];
                  const manageable = canManageTarget(u);
                  const isSelf = currentUser?.id === u.id;
                  return (
                    <tr key={u.id} className="transition hover:bg-cream-50/50">
                      <td className="px-5 py-3.5">
                        <div className="flex items-center gap-3">
                          <div
                            className={`flex h-9 w-9 shrink-0 items-center justify-center rounded-xl text-xs font-bold ${meta.avatarClass}`}
                          >
                            {getInitials(u.full_name)}
                          </div>
                          <div>
                            <p className="font-semibold text-espresso-950">
                              {u.full_name}
                              {isSelf && (
                                <span className="ml-2 rounded-md bg-cream-200 px-1.5 py-0.5 text-[10px] font-semibold text-espresso-700">
                                  Bạn
                                </span>
                              )}
                            </p>
                            <p className="text-xs text-espresso-500">@{u.username}</p>
                          </div>
                        </div>
                      </td>
                      <td className="px-4 py-3.5">
                        <span
                          className={`inline-flex rounded-full px-2.5 py-1 text-xs font-semibold ${meta.badgeClass}`}
                        >
                          {roleLabel(u.role)}
                        </span>
                      </td>
                      <td className="px-4 py-3.5">
                        {u.has_pin ? (
                          <span className="inline-flex items-center gap-1 rounded-full bg-emerald-50 px-2.5 py-1 text-xs font-semibold text-emerald-700 ring-1 ring-emerald-200">
                            <ShieldCheck className="h-3.5 w-3.5" />
                            Đã đặt PIN
                          </span>
                        ) : (
                          <span className="inline-flex rounded-full bg-slate-100 px-2.5 py-1 text-xs font-medium text-slate-600">
                            Chưa có
                          </span>
                        )}
                      </td>
                      <td className="px-4 py-3.5">
                        {u.is_active ? (
                          <span className="inline-flex items-center gap-1.5 text-xs font-semibold text-emerald-700">
                            <span className="h-2 w-2 rounded-full bg-emerald-500" />
                            Hoạt động
                          </span>
                        ) : (
                          <span className="inline-flex items-center gap-1.5 text-xs font-semibold text-rose-600">
                            <span className="h-2 w-2 rounded-full bg-rose-500" />
                            Đã khóa
                          </span>
                        )}
                      </td>
                      <td className="px-4 py-3.5 text-xs text-espresso-500 tabular-nums">
                        {formatDateVN(u.created_at)}
                      </td>
                      <td className="px-5 py-3.5">
                        <div className="flex items-center justify-end gap-1">
                          <button
                            type="button"
                            disabled={!manageable}
                            title="Sửa thông tin & vai trò"
                            onClick={() => setModal({ type: 'edit', user: u })}
                            className="rounded-lg p-2 text-espresso-600 transition hover:bg-cream-100 hover:text-espresso-950 disabled:opacity-35"
                          >
                            <Pencil className="h-4 w-4" />
                          </button>
                          <button
                            type="button"
                            disabled={!manageable}
                            title="Đặt / xóa mã PIN"
                            onClick={() => setModal({ type: 'pin', user: u })}
                            className="rounded-lg p-2 text-roast-700 transition hover:bg-roast-50 disabled:opacity-35"
                          >
                            <KeyRound className="h-4 w-4" />
                          </button>
                          <button
                            type="button"
                            disabled={!manageable}
                            title="Đặt lại mật khẩu"
                            onClick={() => setModal({ type: 'password', user: u })}
                            className="rounded-lg p-2 text-sky-700 transition hover:bg-sky-50 disabled:opacity-35"
                          >
                            <ShieldCheck className="h-4 w-4" />
                          </button>
                          <button
                            type="button"
                            disabled={
                              !manageable || isSelf || toggleStatusMutation.isPending
                            }
                            title={u.is_active ? 'Khóa tài khoản' : 'Mở khóa tài khoản'}
                            onClick={() =>
                              toggleStatusMutation.mutate({
                                id: u.id,
                                is_active: !u.is_active,
                              })
                            }
                            className={`rounded-lg p-2 transition disabled:opacity-35 ${
                              u.is_active
                                ? 'text-rose-600 hover:bg-rose-50'
                                : 'text-emerald-700 hover:bg-emerald-50'
                            }`}
                          >
                            {u.is_active ? (
                              <Lock className="h-4 w-4" />
                            ) : (
                              <Unlock className="h-4 w-4" />
                            )}
                          </button>
                        </div>
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>
        )}
      </section>

      {/* Modals */}
      {modal.type === 'create' && (
        <CreateUserModal
          allowedRoles={allowedRolesForForm}
          onClose={() => setModal({ type: 'none' })}
          onSuccess={(u) => {
            setModal({ type: 'none' });
            refreshUsers();
            showToast('success', `Đã tạo tài khoản @${u.username}.`);
          }}
        />
      )}

      {modal.type === 'edit' && (
        <EditUserModal
          target={modal.user}
          allowedRoles={allowedRolesForForm}
          onClose={() => setModal({ type: 'none' })}
          onSuccess={(u) => {
            setModal({ type: 'none' });
            refreshUsers();
            showToast('success', `Đã cập nhật tài khoản @${u.username}.`);
          }}
        />
      )}

      {modal.type === 'password' && (
        <ResetPasswordModal
          target={modal.user}
          onClose={() => setModal({ type: 'none' })}
          onSuccess={(u) => {
            setModal({ type: 'none' });
            refreshUsers();
            showToast('success', `Đã đặt lại mật khẩu cho @${u.username}.`);
          }}
        />
      )}

      {modal.type === 'pin' && (
        <ResetPinModal
          target={modal.user}
          onClose={() => setModal({ type: 'none' })}
          onSuccess={(u) => {
            setModal({ type: 'none' });
            refreshUsers();
            showToast(
              'success',
              u.has_pin
                ? `Đã cập nhật mã PIN cho @${u.username}.`
                : `Đã gỡ mã PIN của @${u.username}.`,
            );
          }}
        />
      )}
    </div>
  );
}

function ModalShell({
  title,
  subtitle,
  onClose,
  children,
}: {
  title: string;
  subtitle?: string;
  onClose: () => void;
  children: React.ReactNode;
}) {
  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-4 backdrop-blur-xs">
      <div className="w-full max-w-md rounded-3xl border border-cream-200 bg-white p-6 shadow-2xl">
        <div className="mb-5 flex items-start justify-between gap-4">
          <div>
            <h3 className="text-lg font-bold text-espresso-950">{title}</h3>
            {subtitle && (
              <p className="mt-0.5 text-xs text-espresso-500">{subtitle}</p>
            )}
          </div>
          <button
            type="button"
            onClick={onClose}
            className="rounded-lg p-1.5 text-espresso-400 hover:bg-cream-100 hover:text-espresso-700"
          >
            <X className="h-5 w-5" />
          </button>
        </div>
        {children}
      </div>
    </div>
  );
}

function CreateUserModal({
  allowedRoles,
  onClose,
  onSuccess,
}: {
  allowedRoles: UserRole[];
  onClose: () => void;
  onSuccess: (user: User) => void;
}) {
  const [username, setUsername] = useState('');
  const [fullName, setFullName] = useState('');
  const [role, setRole] = useState<UserRole>('cashier');
  const [password, setPassword] = useState('');
  const [pin, setPin] = useState('');
  const [error, setError] = useState<string | null>(null);

  const mutation = useMutation({
    mutationFn: (payload: CreateUserPayload) => api.createUser(payload),
    onSuccess,
    onError: (err) => setError(err instanceof Error ? err.message : 'Tạo thất bại.'),
  });

  const handleSubmit = (e: FormEvent) => {
    e.preventDefault();
    setError(null);
    mutation.mutate({
      username: username.trim().toLowerCase(),
      full_name: fullName.trim(),
      role,
      password,
      pin: pin.trim() || undefined,
      is_active: true,
    });
  };

  return (
    <ModalShell
      title="Thêm nhân viên mới"
      subtitle="Mã PIN là tùy chọn, dùng để đăng nhập nhanh & xác nhận bàn giao ca."
      onClose={onClose}
    >
      <form onSubmit={handleSubmit} className="space-y-4">
        {error && (
          <div className="rounded-xl border border-rose-200 bg-rose-50 px-3 py-2 text-xs text-rose-700">
            {error}
          </div>
        )}
        <div>
          <label className="mb-1 block text-xs font-semibold text-espresso-700">
            Tên đăng nhập
          </label>
          <input
            type="text"
            required
            value={username}
            onChange={(e) => setUsername(e.target.value)}
            placeholder="VD: thungan02"
            className="w-full rounded-xl border border-cream-300 px-3.5 py-2 text-sm outline-none focus:border-roast-500 focus:ring-2 focus:ring-roast-500/20"
          />
        </div>
        <div>
          <label className="mb-1 block text-xs font-semibold text-espresso-700">
            Họ và tên
          </label>
          <input
            type="text"
            required
            value={fullName}
            onChange={(e) => setFullName(e.target.value)}
            placeholder="VD: Nguyễn Thị B"
            className="w-full rounded-xl border border-cream-300 px-3.5 py-2 text-sm outline-none focus:border-roast-500 focus:ring-2 focus:ring-roast-500/20"
          />
        </div>
        <div>
          <label className="mb-1 block text-xs font-semibold text-espresso-700">
            Vai trò
          </label>
          <select
            value={role}
            onChange={(e) => setRole(e.target.value as UserRole)}
            className="w-full rounded-xl border border-cream-300 bg-white px-3.5 py-2 text-sm outline-none focus:border-roast-500 focus:ring-2 focus:ring-roast-500/20"
          >
            {allowedRoles.map((r) => (
              <option key={r} value={r}>
                {roleLabel(r)}
              </option>
            ))}
          </select>
        </div>
        <div className="grid grid-cols-2 gap-3">
          <div>
            <label className="mb-1 block text-xs font-semibold text-espresso-700">
              Mật khẩu (≥ 6 ký tự)
            </label>
            <input
              type="password"
              required
              minLength={6}
              value={password}
              onChange={(e) => setPassword(e.target.value)}
              placeholder="••••••"
              className="w-full rounded-xl border border-cream-300 px-3.5 py-2 text-sm outline-none focus:border-roast-500 focus:ring-2 focus:ring-roast-500/20"
            />
          </div>
          <div>
            <label className="mb-1 block text-xs font-semibold text-espresso-700">
              Mã PIN (4–6 số)
            </label>
            <input
              type="text"
              inputMode="numeric"
              maxLength={6}
              value={pin}
              onChange={(e) => setPin(e.target.value.replace(/\D/g, ''))}
              placeholder="Tùy chọn"
              className="w-full rounded-xl border border-cream-300 px-3.5 py-2 text-sm tabular-nums outline-none focus:border-roast-500 focus:ring-2 focus:ring-roast-500/20"
            />
          </div>
        </div>
        <div className="flex justify-end gap-2 pt-2">
          <button
            type="button"
            onClick={onClose}
            className="rounded-xl border border-cream-300 px-4 py-2 text-sm font-semibold text-espresso-700 hover:bg-cream-50"
          >
            Hủy
          </button>
          <button
            type="submit"
            disabled={mutation.isPending}
            className="inline-flex items-center gap-2 rounded-xl bg-espresso-900 px-4 py-2 text-sm font-semibold text-cream-50 hover:bg-espresso-800 disabled:opacity-60"
          >
            {mutation.isPending && <Loader2 className="h-4 w-4 animate-spin" />}
            Tạo tài khoản
          </button>
        </div>
      </form>
    </ModalShell>
  );
}

function EditUserModal({
  target,
  allowedRoles,
  onClose,
  onSuccess,
}: {
  target: User;
  allowedRoles: UserRole[];
  onClose: () => void;
  onSuccess: (user: User) => void;
}) {
  const [fullName, setFullName] = useState(target.full_name);
  const [role, setRole] = useState<UserRole>(target.role);
  const [error, setError] = useState<string | null>(null);

  const mutation = useMutation({
    mutationFn: (payload: UpdateUserPayload) => api.updateUser(target.id, payload),
    onSuccess,
    onError: (err) => setError(err instanceof Error ? err.message : 'Cập nhật thất bại.'),
  });

  const handleSubmit = (e: FormEvent) => {
    e.preventDefault();
    setError(null);
    mutation.mutate({ full_name: fullName.trim(), role });
  };

  return (
    <ModalShell
      title="Chỉnh sửa nhân viên"
      subtitle={`Tài khoản: @${target.username}`}
      onClose={onClose}
    >
      <form onSubmit={handleSubmit} className="space-y-4">
        {error && (
          <div className="rounded-xl border border-rose-200 bg-rose-50 px-3 py-2 text-xs text-rose-700">
            {error}
          </div>
        )}
        <div>
          <label className="mb-1 block text-xs font-semibold text-espresso-700">
            Họ và tên
          </label>
          <input
            type="text"
            required
            value={fullName}
            onChange={(e) => setFullName(e.target.value)}
            className="w-full rounded-xl border border-cream-300 px-3.5 py-2 text-sm outline-none focus:border-roast-500 focus:ring-2 focus:ring-roast-500/20"
          />
        </div>
        <div>
          <label className="mb-1 block text-xs font-semibold text-espresso-700">
            Vai trò
          </label>
          <select
            value={role}
            onChange={(e) => setRole(e.target.value as UserRole)}
            className="w-full rounded-xl border border-cream-300 bg-white px-3.5 py-2 text-sm outline-none focus:border-roast-500 focus:ring-2 focus:ring-roast-500/20"
          >
            {allowedRoles.map((r) => (
              <option key={r} value={r}>
                {roleLabel(r)}
              </option>
            ))}
          </select>
        </div>
        <div className="flex justify-end gap-2 pt-2">
          <button
            type="button"
            onClick={onClose}
            className="rounded-xl border border-cream-300 px-4 py-2 text-sm font-semibold text-espresso-700 hover:bg-cream-50"
          >
            Hủy
          </button>
          <button
            type="submit"
            disabled={mutation.isPending}
            className="inline-flex items-center gap-2 rounded-xl bg-espresso-900 px-4 py-2 text-sm font-semibold text-cream-50 hover:bg-espresso-800 disabled:opacity-60"
          >
            {mutation.isPending && <Loader2 className="h-4 w-4 animate-spin" />}
            Lưu thay đổi
          </button>
        </div>
      </form>
    </ModalShell>
  );
}

function ResetPasswordModal({
  target,
  onClose,
  onSuccess,
}: {
  target: User;
  onClose: () => void;
  onSuccess: (user: User) => void;
}) {
  const [password, setPassword] = useState('');
  const [confirm, setConfirm] = useState('');
  const [error, setError] = useState<string | null>(null);

  const mutation = useMutation({
    mutationFn: () => api.resetUserPassword(target.id, password),
    onSuccess,
    onError: (err) => setError(err instanceof Error ? err.message : 'Đặt lại thất bại.'),
  });

  const handleSubmit = (e: FormEvent) => {
    e.preventDefault();
    setError(null);
    if (password.length < 6) {
      setError('Mật khẩu phải có ít nhất 6 ký tự.');
      return;
    }
    if (password !== confirm) {
      setError('Mật khẩu xác nhận không khớp.');
      return;
    }
    mutation.mutate();
  };

  return (
    <ModalShell
      title="Đặt lại mật khẩu"
      subtitle={`${target.full_name} (@${target.username})`}
      onClose={onClose}
    >
      <form onSubmit={handleSubmit} className="space-y-4">
        {error && (
          <div className="rounded-xl border border-rose-200 bg-rose-50 px-3 py-2 text-xs text-rose-700">
            {error}
          </div>
        )}
        <div>
          <label className="mb-1 block text-xs font-semibold text-espresso-700">
            Mật khẩu mới
          </label>
          <input
            type="password"
            required
            value={password}
            onChange={(e) => setPassword(e.target.value)}
            placeholder="Tối thiểu 6 ký tự"
            className="w-full rounded-xl border border-cream-300 px-3.5 py-2 text-sm outline-none focus:border-roast-500 focus:ring-2 focus:ring-roast-500/20"
          />
        </div>
        <div>
          <label className="mb-1 block text-xs font-semibold text-espresso-700">
            Xác nhận mật khẩu mới
          </label>
          <input
            type="password"
            required
            value={confirm}
            onChange={(e) => setConfirm(e.target.value)}
            placeholder="Nhập lại mật khẩu"
            className="w-full rounded-xl border border-cream-300 px-3.5 py-2 text-sm outline-none focus:border-roast-500 focus:ring-2 focus:ring-roast-500/20"
          />
        </div>
        <div className="flex justify-end gap-2 pt-2">
          <button
            type="button"
            onClick={onClose}
            className="rounded-xl border border-cream-300 px-4 py-2 text-sm font-semibold text-espresso-700 hover:bg-cream-50"
          >
            Hủy
          </button>
          <button
            type="submit"
            disabled={mutation.isPending}
            className="inline-flex items-center gap-2 rounded-xl bg-espresso-900 px-4 py-2 text-sm font-semibold text-cream-50 hover:bg-espresso-800 disabled:opacity-60"
          >
            {mutation.isPending && <Loader2 className="h-4 w-4 animate-spin" />}
            Cập nhật mật khẩu
          </button>
        </div>
      </form>
    </ModalShell>
  );
}

function ResetPinModal({
  target,
  onClose,
  onSuccess,
}: {
  target: User;
  onClose: () => void;
  onSuccess: (user: User) => void;
}) {
  const [pin, setPin] = useState('');
  const [error, setError] = useState<string | null>(null);

  const mutation = useMutation({
    mutationFn: (value: string | null) => api.resetUserPin(target.id, value),
    onSuccess,
    onError: (err) => setError(err instanceof Error ? err.message : 'Cập nhật PIN thất bại.'),
  });

  const handleSubmit = (e: FormEvent) => {
    e.preventDefault();
    setError(null);
    if (pin.length < 4 || pin.length > 6) {
      setError('Mã PIN phải gồm từ 4 đến 6 chữ số.');
      return;
    }
    mutation.mutate(pin);
  };

  return (
    <ModalShell
      title="Thiết lập mã PIN nhanh"
      subtitle={`${target.full_name} (@${target.username})`}
      onClose={onClose}
    >
      <form onSubmit={handleSubmit} className="space-y-4">
        {error && (
          <div className="rounded-xl border border-rose-200 bg-rose-50 px-3 py-2 text-xs text-rose-700">
            {error}
          </div>
        )}
        <div>
          <label className="mb-1 block text-xs font-semibold text-espresso-700">
            Mã PIN mới (4–6 chữ số, không trùng nhân viên khác)
          </label>
          <input
            type="text"
            inputMode="numeric"
            maxLength={6}
            value={pin}
            onChange={(e) => setPin(e.target.value.replace(/\D/g, ''))}
            placeholder="VD: 5678"
            className="w-full rounded-xl border border-cream-300 px-3.5 py-2.5 text-center text-lg font-bold tracking-[0.35em] tabular-nums outline-none focus:border-roast-500 focus:ring-2 focus:ring-roast-500/20"
          />
        </div>
        <div className="flex items-center justify-between gap-2 pt-2">
          {target.has_pin ? (
            <button
              type="button"
              disabled={mutation.isPending}
              onClick={() => mutation.mutate(null)}
              className="inline-flex items-center gap-1.5 rounded-xl border border-rose-200 bg-rose-50 px-3 py-2 text-xs font-semibold text-rose-700 hover:bg-rose-100"
            >
              <Trash2 className="h-3.5 w-3.5" />
              Gỡ mã PIN
            </button>
          ) : (
            <span />
          )}
          <div className="flex gap-2">
            <button
              type="button"
              onClick={onClose}
              className="rounded-xl border border-cream-300 px-4 py-2 text-sm font-semibold text-espresso-700 hover:bg-cream-50"
            >
              Hủy
            </button>
            <button
              type="submit"
              disabled={mutation.isPending || pin.length < 4}
              className="inline-flex items-center gap-2 rounded-xl bg-roast-600 px-4 py-2 text-sm font-semibold text-white hover:bg-roast-700 disabled:opacity-60"
            >
              {mutation.isPending && <Loader2 className="h-4 w-4 animate-spin" />}
              Lưu mã PIN
            </button>
          </div>
        </div>
      </form>
    </ModalShell>
  );
}
