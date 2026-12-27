import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { BrowserRouter, Navigate, Route, Routes } from 'react-router-dom';
import { AuthProvider } from './contexts/AuthContext';
import { ProtectedRoute } from './components/ProtectedRoute';
import { AdminLayout } from './layouts/AdminLayout';
import { LoginPage } from './pages/LoginPage';
import { OverviewPage } from './pages/OverviewPage';
import { PosPage } from './pages/PosPage';
import { TablesPage } from './pages/TablesPage';
import { MenuPage } from './pages/MenuPage';
import { OrdersPage } from './pages/OrdersPage';
import { KdsPage } from './pages/KdsPage';
import { ShiftsPage } from './pages/ShiftsPage';
import { InventoryPage } from './pages/InventoryPage';
import { SuppliersPage } from './pages/SuppliersPage';
import { CustomersPage } from './pages/CustomersPage';
import { FinancePage } from './pages/FinancePage';
import { HrPage } from './pages/HrPage';
import { UsersPage } from './pages/UsersPage';
import { SettingsPage } from './pages/SettingsPage';
import { AuditLogsPage } from './pages/AuditLogsPage';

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
          <Routes>
            <Route path="/login" element={<LoginPage />} />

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

            <Route path="*" element={<Navigate to="/" replace />} />
          </Routes>
        </AuthProvider>
      </BrowserRouter>
    </QueryClientProvider>
  );
}

export default App;
