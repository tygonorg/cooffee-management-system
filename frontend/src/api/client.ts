import type {
  AuditLogListResponse,
  AuditLogParams,
  AuthResponse,
  CreateUserPayload,
  HealthResponse,
  ListUsersParams,
  OverviewResponse,
  StoreSettings,
  UpdateStoreSettingsPayload,
  UpdateUserPayload,
  User,
} from '../types';

const API_BASE = import.meta.env.VITE_API_BASE_URL || '/api';
const TOKEN_KEY = 'cafe_auth_token';

export class ApiError extends Error {
  status: number;

  constructor(status: number, message: string) {
    super(message);
    this.name = 'ApiError';
    this.status = status;
  }
}

export function getStoredToken(): string | null {
  try {
    return localStorage.getItem(TOKEN_KEY);
  } catch {
    return null;
  }
}

export function setStoredToken(token: string | null): void {
  try {
    if (token) {
      localStorage.setItem(TOKEN_KEY, token);
    } else {
      localStorage.removeItem(TOKEN_KEY);
    }
  } catch {
    // ignore storage errors in restricted environments
  }
}

type UnauthorizedHandler = () => void;
let unauthorizedHandler: UnauthorizedHandler | null = null;

export function setUnauthorizedHandler(handler: UnauthorizedHandler | null): void {
  unauthorizedHandler = handler;
}

async function request<T>(
  path: string,
  init?: RequestInit,
  options?: { skipAuthHandler?: boolean },
): Promise<T> {
  const token = getStoredToken();
  const headers: Record<string, string> = {
    'Content-Type': 'application/json',
    ...((init?.headers as Record<string, string> | undefined) ?? {}),
  };

  if (token) {
    headers.Authorization = `Bearer ${token}`;
  }

  let res: Response;
  try {
    res = await fetch(`${API_BASE}${path}`, {
      ...init,
      headers,
    });
  } catch {
    throw new ApiError(
      0,
      'Không thể kết nối đến máy chủ API. Vui lòng kiểm tra backend đang chạy.',
    );
  }

  if (!res.ok) {
    let message = `Yêu cầu thất bại (mã lỗi ${res.status})`;
    try {
      const body = (await res.json()) as { error?: string };
      if (body.error) message = body.error;
    } catch {
      // ignore non-JSON body
    }

    if (res.status === 401 && !options?.skipAuthHandler && unauthorizedHandler) {
      unauthorizedHandler();
    }

    throw new ApiError(res.status, message);
  }

  if (res.status === 204) {
    return undefined as T;
  }

  return (await res.json()) as T;
}

export const api = {
  health: () => request<HealthResponse>('/health', undefined, { skipAuthHandler: true }),

  login: (username: string, password: string) =>
    request<AuthResponse>(
      '/auth/login',
      {
        method: 'POST',
        body: JSON.stringify({ username, password }),
      },
      { skipAuthHandler: true },
    ),

  pinLogin: (pin: string) =>
    request<AuthResponse>(
      '/auth/pin-login',
      {
        method: 'POST',
        body: JSON.stringify({ pin }),
      },
      { skipAuthHandler: true },
    ),

  me: () => request<User>('/auth/me'),

  overview: () => request<OverviewResponse>('/dashboard/overview'),

  getSettings: () => request<StoreSettings>('/settings'),

  updateSettings: (payload: UpdateStoreSettingsPayload) =>
    request<StoreSettings>('/settings', {
      method: 'PUT',
      body: JSON.stringify(payload),
    }),

  listUsers: (params?: ListUsersParams) => {
    const qs = new URLSearchParams();
    if (params?.search?.trim()) qs.set('search', params.search.trim());
    if (params?.role) qs.set('role', params.role);
    if (params?.is_active) qs.set('is_active', params.is_active);
    const suffix = qs.toString() ? `?${qs.toString()}` : '';
    return request<User[]>(`/users${suffix}`);
  },

  createUser: (payload: CreateUserPayload) =>
    request<User>('/users', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),

  updateUser: (id: string, payload: UpdateUserPayload) =>
    request<User>(`/users/${encodeURIComponent(id)}`, {
      method: 'PUT',
      body: JSON.stringify(payload),
    }),

  updateUserStatus: (id: string, is_active: boolean) =>
    request<User>(`/users/${encodeURIComponent(id)}/status`, {
      method: 'PATCH',
      body: JSON.stringify({ is_active }),
    }),

  resetUserPassword: (id: string, password: string) =>
    request<User>(`/users/${encodeURIComponent(id)}/password`, {
      method: 'POST',
      body: JSON.stringify({ password }),
    }),

  resetUserPin: (id: string, pin: string | null) =>
    request<User>(`/users/${encodeURIComponent(id)}/pin`, {
      method: 'POST',
      body: JSON.stringify({ pin }),
    }),

  listAuditLogs: (params?: AuditLogParams) => {
    const qs = new URLSearchParams();
    if (params?.page) qs.set('page', String(params.page));
    if (params?.page_size) qs.set('page_size', String(params.page_size));
    if (params?.action?.trim()) qs.set('action', params.action.trim());
    if (params?.entity_type?.trim()) qs.set('entity_type', params.entity_type.trim());
    if (params?.search?.trim()) qs.set('search', params.search.trim());
    const suffix = qs.toString() ? `?${qs.toString()}` : '';
    return request<AuditLogListResponse>(`/audit-logs${suffix}`);
  },
};
