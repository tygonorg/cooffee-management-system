import { Suspense, lazy } from 'react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { BrowserRouter, Navigate, Route, Routes } from 'react-router-dom';
import { Loader2 } from 'lucide-react';
import { AuthProvider } from './contexts/AuthContext';
import { ProtectedRoute } from './components/ProtectedRoute';
import { AdminLayout } from './layouts/AdminLayout';

const LoginPage = lazy(() => import('./pages/LoginPage').then((m) => ({ default: m.LoginPage })));
const QrOrderPage = lazy(() =>
  import('./pages/QrOrderPage').then((m) => ({ default: m.QrOrderPage })),
);
const OverviewPage = lazy(() =>
  import('./pages/OverviewPage').then((m) => ({ default: m.OverviewPage })),
);
const PosPage = lazy(() => import('./pages/PosPage').then((m) => ({ default: m.PosPage })));
const TablesPage = lazy(() => import('./pages/TablesPage').then((m) => ({ default: m.TablesPage })));
const MenuPage = lazy(() => import('./pages/MenuPage').then((m) => ({ default: m.MenuPage })));
const OrdersPage = lazy(() => import('./pages/OrdersPage').then((m) => ({ default: m.OrdersPage })));
const KdsPage = lazy(() => import('./pages/KdsPage').then((m) => ({ default: m.KdsPage })));
const ShiftsPage = lazy(() => import('./pages/ShiftsPage').then((m) => ({ default: m.ShiftsPage })));
const InventoryPage = lazy(() =>
  import('./pages/InventoryPage').then((m) => ({ default: m.InventoryPage })),
);
const SuppliersPage = lazy(() =>
  import('./pages/SuppliersPage').then((m) => ({ default: m.SuppliersPage })),
);
const CustomersPage = lazy(() =>
  import('./pages/CustomersPage').then((m) => ({ default: m.CustomersPage })),
);
const FinancePage = lazy(() =>
  import('./pages/FinancePage').then((m) => ({ default: m.FinancePage })),
);
const HrPage = lazy(() => import('./pages/HrPage').then((m) => ({ default: m.HrPage })));
const UsersPage = lazy(() => import('./pages/UsersPage').then((m) => ({ default: m.UsersPage })));
const SettingsPage = lazy(() =>
  import('./pages/SettingsPage').then((m) => ({ default: m.SettingsPage })),
);
const AuditLogsPage = lazy(() =>
  import('./pages/AuditLogsPage').then((m) => ({ default: m.AuditLogsPage })),
);
const ManualPage = lazy(() =>
  import('./pages/ManualPage').then((m) => ({ default: m.ManualPage })),
);

function PageFallback() {
  return (
    <div className="flex min-h-[60vh] items-center justify-center gap-2.5 text-sm font-medium text-espresso-600">
      <Loader2 className="h-5 w-5 animate-spin text-roast-600" />
      Đang tải giao diện…
    </div>
  );
}

const queryClient = new QueryClient({
  defaultOptions: {
    queries: {
      staleTime: 15_000,
      refetchOnWindowFocus: false,
      retry: 1,
    },
  },
});

export function App() {
  return (
    <QueryClientProvider client={queryClient}>
      <BrowserRouter>
        <AuthProvider>
          <Suspense fallback={<PageFallback />}>
            <Routes>
              {/* Public routes (outside ProtectedRoute) */}
              <Route path="/login" element={<LoginPage />} />
              <Route path="/order/:qrToken" element={<QrOrderPage />} />

              <Route
                path="/"
                element={
                  <ProtectedRoute>
                    <AdminLayout>
                      <OverviewPage />
                    </AdminLayout>
                  </ProtectedRoute>
                }
              />

              <Route
                path="/pos"
                element={
                  <ProtectedRoute allowedRoles={['admin', 'manager', 'cashier']}>
                    <AdminLayout>
                      <PosPage />
                    </AdminLayout>
                  </ProtectedRoute>
                }
              />

              <Route
                path="/tables"
                element={
                  <ProtectedRoute allowedRoles={['admin', 'manager', 'cashier']}>
                    <AdminLayout>
                      <TablesPage />
                    </AdminLayout>
                  </ProtectedRoute>
                }
              />

              <Route
                path="/menu"
                element={
                  <ProtectedRoute allowedRoles={['admin', 'manager', 'cashier', 'barista']}>
                    <AdminLayout>
                      <MenuPage />
                    </AdminLayout>
                  </ProtectedRoute>
                }
              />

              <Route
                path="/orders"
                element={
                  <ProtectedRoute allowedRoles={['admin', 'manager', 'cashier']}>
                    <AdminLayout>
                      <OrdersPage />
                    </AdminLayout>
                  </ProtectedRoute>
                }
              />

              <Route
                path="/kds"
                element={
                  <ProtectedRoute allowedRoles={['admin', 'manager', 'barista', 'cashier']}>
                    <AdminLayout>
                      <KdsPage />
                    </AdminLayout>
                  </ProtectedRoute>
                }
              />

              <Route
                path="/shifts"
                element={
                  <ProtectedRoute allowedRoles={['admin', 'manager', 'cashier']}>
                    <AdminLayout>
                      <ShiftsPage />
                    </AdminLayout>
                  </ProtectedRoute>
                }
              />

              <Route
                path="/inventory"
                element={
                  <ProtectedRoute allowedRoles={['admin', 'manager', 'barista', 'cashier']}>
                    <AdminLayout>
                      <InventoryPage />
                    </AdminLayout>
                  </ProtectedRoute>
                }
              />

              <Route
                path="/suppliers"
                element={
                  <ProtectedRoute allowedRoles={['admin', 'manager']}>
                    <AdminLayout>
                      <SuppliersPage />
                    </AdminLayout>
                  </ProtectedRoute>
                }
              />

              <Route
                path="/crm"
                element={
                  <ProtectedRoute allowedRoles={['admin', 'manager', 'cashier']}>
                    <AdminLayout>
                      <CustomersPage />
                    </AdminLayout>
                  </ProtectedRoute>
                }
              />

              <Route
                path="/finance"
                element={
                  <ProtectedRoute allowedRoles={['admin', 'manager']}>
                    <AdminLayout>
                      <FinancePage />
                    </AdminLayout>
                  </ProtectedRoute>
                }
              />

              <Route
                path="/hr"
                element={
                  <ProtectedRoute allowedRoles={['admin', 'manager', 'cashier', 'barista']}>
                    <AdminLayout>
                      <HrPage />
                    </AdminLayout>
                  </ProtectedRoute>
                }
              />

              <Route
                path="/users"
                element={
                  <ProtectedRoute allowedRoles={['admin', 'manager']}>
                    <AdminLayout>
                      <UsersPage />
                    </AdminLayout>
                  </ProtectedRoute>
                }
              />

              <Route
                path="/audit-logs"
                element={
                  <ProtectedRoute allowedRoles={['admin', 'manager']}>
                    <AdminLayout>
                      <AuditLogsPage />
                    </AdminLayout>
                  </ProtectedRoute>
                }
              />

              <Route
                path="/settings"
                element={
                  <ProtectedRoute allowedRoles={['admin']}>
                    <AdminLayout>
                      <SettingsPage />
                    </AdminLayout>
                  </ProtectedRoute>
                }
              />

              <Route
                path="/manual"
                element={
                  <ProtectedRoute>
                    <AdminLayout>
                      <ManualPage />
                    </AdminLayout>
                  </ProtectedRoute>
                }
              />

              <Route path="*" element={<Navigate to="/" replace />} />
            </Routes>
          </Suspense>
        </AuthProvider>
      </BrowserRouter>
    </QueryClientProvider>
  );
}

export default App;
