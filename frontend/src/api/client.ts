import type {
  CreateItemPayload,
  DashboardSummary,
  HealthResponse,
  Item,
  UpdateItemPayload,
} from '../types/dashboard';

const API_BASE = import.meta.env.VITE_API_BASE_URL || '/api';

async function request<T>(path: string, init?: RequestInit): Promise<T> {
  const res = await fetch(`${API_BASE}${path}`, {
    headers: {
      'Content-Type': 'application/json',
      ...(init?.headers ?? {}),
    },
    ...init,
  });

  if (!res.ok) {
    let message = `Request failed (${res.status})`;
    try {
      const body = (await res.json()) as { error?: string };
      if (body.error) message = body.error;
    } catch {
      // ignore non-JSON error body
    }
    throw new Error(message);
  }

  if (res.status === 204) {
    return undefined as T;
  }

  return (await res.json()) as T;
}

export const api = {
  health: () => request<HealthResponse>('/health'),

  summary: () => request<DashboardSummary>('/dashboard/summary'),

  listItems: (params?: { status?: string; category?: string; search?: string }) => {
    const qs = new URLSearchParams();
    if (params?.status) qs.set('status', params.status);
    if (params?.category) qs.set('category', params.category);
    if (params?.search) qs.set('search', params.search);
    const suffix = qs.toString() ? `?${qs.toString()}` : '';
    return request<Item[]>(`/items${suffix}`);
  },

  createItem: (payload: CreateItemPayload) =>
    request<Item>('/items', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),

  updateItem: (id: string, payload: UpdateItemPayload) =>
    request<Item>(`/items/${encodeURIComponent(id)}`, {
      method: 'PATCH',
      body: JSON.stringify(payload),
    }),

  deleteItem: (id: string) =>
    request<void>(`/items/${encodeURIComponent(id)}`, {
      method: 'DELETE',
    }),
};
