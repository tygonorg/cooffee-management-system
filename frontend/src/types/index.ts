export type UserRole = 'admin' | 'manager' | 'cashier' | 'barista';

export interface User {
  id: string;
  username: string;
  full_name: string;
  role: UserRole;
  has_pin: boolean;
  is_active: boolean;
  created_at: string;
  updated_at: string;
}

export interface AuthResponse {
  token: string;
  expires_in_hours: number;
  user: User;
}

export interface HealthResponse {
  status: string;
  app_name: string;
  version: string;
  db_driver: 'sqlite' | 'postgres' | string;
  timezone: string;
}

export interface StoreSettings {
  id: number;
  store_name: string;
  address: string;
  phone: string;
  bank_bin: string;
  bank_account_no: string;
  bank_account_name: string;
  vat_percent: number;
  receipt_paper_width: '80mm' | '58mm';
  receipt_footer: string;
  timezone: string;
  updated_at: string;
}

export interface UpdateStoreSettingsPayload {
  store_name: string;
  address: string;
  phone: string;
  bank_bin: string;
  bank_account_no: string;
  bank_account_name: string;
  vat_percent: number;
  receipt_paper_width: '80mm' | '58mm';
  receipt_footer: string;
  timezone: string;
}

export interface OverviewResponse {
  current_user: User;
  store: StoreSettings;
  db_driver: string;
  version: string;
  total_users: number | null;
  active_users: number | null;
  pin_enabled_users: number | null;
  recent_audit_count: number | null;
  vietqr_configured: boolean;
}

export interface CreateUserPayload {
  username: string;
  full_name: string;
  role: UserRole;
  password: string;
  pin?: string;
  is_active?: boolean;
}

export interface UpdateUserPayload {
  full_name?: string;
  role?: UserRole;
  is_active?: boolean;
  password?: string;
  pin?: string;
  clear_pin?: boolean;
}

export interface AuditLogEntry {
  id: string;
  user_id: string | null;
  username: string | null;
  user_full_name: string | null;
  action: string;
  entity_type: string;
  entity_id: string | null;
  details_json: string;
  created_at: string;
}

export interface AuditLogListResponse {
  items: AuditLogEntry[];
  total: number;
  page: number;
  page_size: number;
  total_pages: number;
}

export interface ListUsersParams {
  search?: string;
  role?: UserRole | '';
  is_active?: 'true' | 'false' | '';
}

export interface AuditLogParams {
  page?: number;
  page_size?: number;
  action?: string;
  entity_type?: string;
  search?: string;
}
