import type { ReactNode } from 'react';

interface StatCardProps {
  label: string;
  value: string | number;
  hint?: string;
  icon: ReactNode;
  accent?: 'indigo' | 'emerald' | 'amber' | 'slate';
}

export function StatCard({ label, value, hint, icon, accent = 'indigo' }: StatCardProps) {
  return (
    <div className="card stat-card">
      <div className="stat-header">
        <span className="stat-label">{label}</span>
        <span className={`stat-icon accent-${accent}`}>{icon}</span>
      </div>
      <div className="stat-value">{value}</div>
      {hint && <div className="stat-hint">{hint}</div>}
    </div>
  );
}
