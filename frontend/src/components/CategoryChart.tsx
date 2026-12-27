import type { CategoryBreakdown } from '../types/dashboard';

interface CategoryChartProps {
  categories: CategoryBreakdown[];
  totalValue: number;
}

const currency = new Intl.NumberFormat('en-US', {
  style: 'currency',
  currency: 'USD',
  maximumFractionDigits: 0,
});

export function CategoryChart({ categories, totalValue }: CategoryChartProps) {
  if (categories.length === 0) {
    return (
      <div className="card">
        <div className="card-header">
          <h2>Value by Category</h2>
        </div>
        <p className="empty-text">No data yet. Create an item to see breakdown.</p>
      </div>
    );
  }

  const maxVal = Math.max(...categories.map((c) => c.total_value), 1);

  return (
    <div className="card">
      <div className="card-header">
        <h2>Value by Category</h2>
        <span className="muted">{categories.length} categories</span>
      </div>
      <div className="category-list">
        {categories.map((cat) => {
          const widthPct = Math.max(4, Math.round((cat.total_value / maxVal) * 100));
          const sharePct = totalValue > 0 ? Math.round((cat.total_value / totalValue) * 100) : 0;

          return (
            <div key={cat.category} className="category-row">
              <div className="category-meta">
                <span className="category-name">
                  {cat.category} <span className="muted">({cat.count})</span>
                </span>
                <span className="category-val">
                  {currency.format(cat.total_value)}{' '}
                  <span className="muted">· {sharePct}%</span>
                </span>
              </div>
              <div className="bar-track">
                <div className="bar-fill" style={{ width: `${widthPct}%` }} />
              </div>
            </div>
          );
        })}
      </div>
    </div>
  );
}
