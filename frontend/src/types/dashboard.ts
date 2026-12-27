export type ItemStatus = 'active' | 'pending' | 'completed' | 'archived';

export interface Item {
  id: string;
  title: string;
  category: string;
  status: ItemStatus;
  value: number;
  notes: string;
  created_at: string;
  updated_at: string;
}

export interface CreateItemPayload {
  title: string;
  category: string;
  status: ItemStatus;
  value: number;
  notes: string;
}

export interface UpdateItemPayload {
  title?: string;
  category?: string;
  status?: ItemStatus;
  value?: number;
  notes?: string;
}

export interface CategoryBreakdown {
  category: string;
  count: number;
  total_value: number;
}

export interface DashboardSummary {
  total_items: number;
  active_items: number;
  pending_items: number;
  completed_items: number;
  total_value: number;
  by_category: CategoryBreakdown[];
}

export interface HealthResponse {
  status: string;
  db_driver: 'sqlite' | 'postgres' | string;
  version: string;
}
