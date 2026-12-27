import type { ReactNode } from 'react';
import { Navigate, useLocation, Link } from 'react-router-dom';
import { Loader2, ShieldAlert, ArrowLeft } from 'lucide-react';
import { useAuth } from '../contexts/AuthContext';
import type { UserRole } from '../types';
import { roleLabel } from '../utils/format';

interface ProtectedRouteProps {
  children: ReactNode;
  allowedRoles?: UserRole[];
}

export function ProtectedRoute({ children, allowedRoles }: ProtectedRouteProps) {
  const { user, loading } = useAuth();
  const location = useLocation();

  if (loading) {
    return (
      <div className="flex min-h-screen items-center justify-center bg-cream-50">
        <div className="flex flex-col items-center gap-3 text-espresso-700">
          <Loader2 className="h-8 w-8 animate-spin text-roast-600" />
          <p className="text-sm font-medium">Đang kiểm tra phiên đăng nhập…</p>
        </div>
      </div>
    );
  }

  if (!user) {
    return <Navigate to="/login" state={{ from: location.pathname }} replace />;
  }

  if (allowedRoles && !allowedRoles.includes(user.role)) {
    return (
      <div className="mx-auto flex max-w-lg flex-col items-center justify-center px-6 py-20 text-center">
        <div className="mb-4 flex h-16 w-16 items-center justify-center rounded-2xl bg-rose-50 text-rose-600 ring-1 ring-rose-200">
          <ShieldAlert className="h-8 w-8" />
        </div>
        <h2 className="text-xl font-bold text-espresso-950">
          Không có quyền truy cập (403)
        </h2>
        <p className="mt-2 text-sm leading-relaxed text-espresso-600">
          Vai trò hiện tại của bạn là{' '}
          <span className="font-semibold text-espresso-900">
            {roleLabel(user.role)}
          </span>
          , không được phép truy cập khu vực này. Vui lòng liên hệ Chủ quán hoặc
          Quản lý ca nếu cần cấp quyền.
        </p>
        <Link
          to="/"
          className="mt-6 inline-flex items-center gap-2 rounded-xl bg-espresso-900 px-4 py-2.5 text-sm font-semibold text-cream-50 transition hover:bg-espresso-800"
        >
          <ArrowLeft className="h-4 w-4" />
          Quay về Tổng quan
        </Link>
      </div>
    );
  }

  return <>{children}</>;
}
