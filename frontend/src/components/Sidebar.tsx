import { Activity, Database, Layers, LayoutDashboard } from 'lucide-react';
import type { HealthResponse } from '../types/dashboard';

interface SidebarProps {
  activeTab: 'overview' | 'items';
  onTabChange: (tab: 'overview' | 'items') => void;
  health: HealthResponse | null;
  error: boolean;
}

export function Sidebar({ activeTab, onTabChange, health, error }: SidebarProps) {
  return (
    <aside className="sidebar">
      <div className="brand">
        <div className="brand-icon">
          <LayoutDashboard size={18} />
        </div>
        <div>
          <div className="brand-title">Dashboard</div>
          <div className="brand-sub">Rust + React Base</div>
        </div>
      </div>

      <nav className="nav">
        <button
          type="button"
          className={`nav-item ${activeTab === 'overview' ? 'active' : ''}`}
          onClick={() => onTabChange('overview')}
        >
          <Activity size={16} />
          <span>Overview</span>
        </button>
        <button
          type="button"
          className={`nav-item ${activeTab === 'items' ? 'active' : ''}`}
          onClick={() => onTabChange('items')}
        >
          <Layers size={16} />
          <span>Items</span>
        </button>
      </nav>

      <div className="sidebar-footer">
        <div className="health-card">
          <div className="health-row">
            <span className={`dot ${error ? 'dot-err' : health ? 'dot-ok' : 'dot-idle'}`} />
            <span className="health-label">
              {error ? 'Backend offline' : health ? 'API Online' : 'Connecting...'}
            </span>
          </div>
          {health && (
            <div className="health-meta">
              <Database size={13} />
              <span>DB: {health.db_driver.toUpperCase()}</span>
              <span className="muted">v{health.version}</span>
            </div>
          )}
        </div>
      </div>
    </aside>
  );
}
