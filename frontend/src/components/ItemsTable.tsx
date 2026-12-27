import { Search, Trash2 } from 'lucide-react';
import type { Item, ItemStatus } from '../types/dashboard';

interface ItemsTableProps {
  items: Item[];
  loading: boolean;
  search: string;
  statusFilter: string;
  onSearchChange: (val: string) => void;
  onStatusFilterChange: (val: string) => void;
  onStatusUpdate: (id: string, status: ItemStatus) => void;
  onDelete: (id: string) => void;
}

const currency = new Intl.NumberFormat('en-US', {
  style: 'currency',
  currency: 'USD',
  maximumFractionDigits: 0,
});

const STATUS_OPTIONS: ItemStatus[] = ['active', 'pending', 'completed', 'archived'];

export function ItemsTable({
  items,
  loading,
  search,
  statusFilter,
  onSearchChange,
  onStatusFilterChange,
  onStatusUpdate,
  onDelete,
}: ItemsTableProps) {
  return (
    <div className="card">
      <div className="table-toolbar">
        <h2>Items</h2>
        <div className="toolbar-controls">
          <div className="search-box">
            <Search size={15} />
            <input
              type="text"
              placeholder="Search title or notes..."
              value={search}
              onChange={(e) => onSearchChange(e.target.value)}
            />
          </div>
          <select
            aria-label="Filter by status"
            value={statusFilter}
            onChange={(e) => onStatusFilterChange(e.target.value)}
          >
            <option value="">All statuses</option>
            {STATUS_OPTIONS.map((st) => (
              <option key={st} value={st}>
                {st.charAt(0).toUpperCase() + st.slice(1)}
              </option>
            ))}
          </select>
        </div>
      </div>

      <div className="table-wrap">
        <table>
          <thead>
            <tr>
              <th>Title</th>
              <th>Category</th>
              <th>Status</th>
              <th className="num">Value</th>
              <th>Updated</th>
              <th className="actions-col">Actions</th>
            </tr>
          </thead>
          <tbody>
            {loading ? (
              <tr>
                <td colSpan={6} className="empty-cell">
                  Loading...
                </td>
              </tr>
            ) : items.length === 0 ? (
              <tr>
                <td colSpan={6} className="empty-cell">
                  No items found.
                </td>
              </tr>
            ) : (
              items.map((item) => (
                <tr key={item.id}>
                  <td>
                    <div className="item-title">{item.title}</div>
                    {item.notes && <div className="item-notes">{item.notes}</div>}
                  </td>
                  <td>
                    <span className="pill">{item.category}</span>
                  </td>
                  <td>
                    <select
                      aria-label={`Change status for ${item.title}`}
                      className={`status-select status-${item.status}`}
                      value={item.status}
                      onChange={(e) => onStatusUpdate(item.id, e.target.value as ItemStatus)}
                    >
                      {STATUS_OPTIONS.map((st) => (
                        <option key={st} value={st}>
                          {st}
                        </option>
                      ))}
                    </select>
                  </td>
                  <td className="num">{currency.format(item.value)}</td>
                  <td className="muted">
                    {new Date(item.updated_at).toLocaleDateString()}
                  </td>
                  <td className="actions-col">
                    <button
                      type="button"
                      className="icon-btn danger"
                      title="Delete item"
                      onClick={() => onDelete(item.id)}
                    >
                      <Trash2 size={15} />
                    </button>
                  </td>
                </tr>
              ))
            )}
          </tbody>
        </table>
      </div>
    </div>
  );
}
