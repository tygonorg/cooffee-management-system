import { useCallback, useEffect, useState } from 'react';
import {
  CheckCircle2,
  Clock,
  DollarSign,
  Layers,
  Plus,
  RefreshCw,
} from 'lucide-react';
import { api } from './api/client';
import { CategoryChart } from './components/CategoryChart';
import { CreateItemModal } from './components/CreateItemModal';
import { ItemsTable } from './components/ItemsTable';
import { Sidebar } from './components/Sidebar';
import { StatCard } from './components/StatCard';
import type {
  CreateItemPayload,
  DashboardSummary,
  HealthResponse,
  Item,
  ItemStatus,
} from './types/dashboard';

const currency = new Intl.NumberFormat('en-US', {
  style: 'currency',
  currency: 'USD',
  maximumFractionDigits: 0,
});

export function App() {
  const [activeTab, setActiveTab] = useState<'overview' | 'items'>('overview');
  const [health, setHealth] = useState<HealthResponse | null>(null);
  const [summary, setSummary] = useState<DashboardSummary | null>(null);
  const [items, setItems] = useState<Item[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  const [search, setSearch] = useState('');
  const [statusFilter, setStatusFilter] = useState('');
  const [modalOpen, setModalOpen] = useState(false);

  const loadData = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const [healthRes, summaryRes, itemsRes] = await Promise.all([
        api.health(),
        api.summary(),
        api.listItems({
          search: search.trim() || undefined,
          status: statusFilter || undefined,
        }),
      ]);
      setHealth(healthRes);
      setSummary(summaryRes);
      setItems(itemsRes);
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Unable to reach backend API');
    } finally {
      setLoading(false);
    }
  }, [search, statusFilter]);

  useEffect(() => {
    const timer = setTimeout(() => {
      void loadData();
    }, 150);
    return () => clearTimeout(timer);
  }, [loadData]);

  const handleCreate = async (payload: CreateItemPayload) => {
    await api.createItem(payload);
    await loadData();
  };

  const handleStatusUpdate = async (id: string, status: ItemStatus) => {
    try {
      await api.updateItem(id, { status });
      await loadData();
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed to update status');
    }
  };

  const handleDelete = async (id: string) => {
    try {
      await api.deleteItem(id);
      await loadData();
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed to delete item');
    }
  };

  return (
    <div className="layout">
      <Sidebar
        activeTab={activeTab}
        onTabChange={setActiveTab}
        health={health}
        error={Boolean(error)}
      />

      <main className="main">
        <header className="topbar">
          <div>
            <h1>{activeTab === 'overview' ? 'Dashboard Overview' : 'Manage Items'}</h1>
            <p className="subtitle">
              Starter template — Rust (Axum + SQLx) &amp; React (Vite + TypeScript)
            </p>
          </div>
          <div className="topbar-actions">
            <button
              type="button"
              className="btn-secondary"
              onClick={() => void loadData()}
              disabled={loading}
            >
              <RefreshCw size={15} className={loading ? 'spin' : ''} />
              <span>Refresh</span>
            </button>
            <button
              type="button"
              className="btn-primary"
              onClick={() => setModalOpen(true)}
            >
              <Plus size={16} />
              <span>New Item</span>
            </button>
          </div>
        </header>

        {error && (
          <div className="alert-error">
            <strong>Connection error:</strong> {error}. Make sure the Rust backend is running on port 8080.
          </div>
        )}

        {activeTab === 'overview' && (
          <>
            <section className="stats-grid">
              <StatCard
                label="Total Items"
                value={summary?.total_items ?? 0}
                hint={`${summary?.active_items ?? 0} active`}
                icon={<Layers size={18} />}
                accent="indigo"
              />
              <StatCard
                label="Total Value"
                value={currency.format(summary?.total_value ?? 0)}
                hint="Across all categories"
                icon={<DollarSign size={18} />}
                accent="emerald"
              />
              <StatCard
                label="Pending"
                value={summary?.pending_items ?? 0}
                hint="Awaiting action"
                icon={<Clock size={18} />}
                accent="amber"
              />
              <StatCard
                label="Completed"
                value={summary?.completed_items ?? 0}
                hint="Finished items"
                icon={<CheckCircle2 size={18} />}
                accent="slate"
              />
            </section>

            <section className="content-stack">
              <CategoryChart
                categories={summary?.by_category ?? []}
                totalValue={summary?.total_value ?? 0}
              />
              <ItemsTable
                items={items}
                loading={loading}
                search={search}
                statusFilter={statusFilter}
                onSearchChange={setSearch}
                onStatusFilterChange={setStatusFilter}
                onStatusUpdate={(id, st) => void handleStatusUpdate(id, st)}
                onDelete={(id) => void handleDelete(id)}
              />
            </section>
          </>
        )}

        {activeTab === 'items' && (
          <ItemsTable
            items={items}
            loading={loading}
            search={search}
            statusFilter={statusFilter}
            onSearchChange={setSearch}
            onStatusFilterChange={setStatusFilter}
            onStatusUpdate={(id, st) => void handleStatusUpdate(id, st)}
            onDelete={(id) => void handleDelete(id)}
          />
        )}
      </main>

      <CreateItemModal
        open={modalOpen}
        onClose={() => setModalOpen(false)}
        onSubmit={handleCreate}
      />
    </div>
  );
}

export default App;
