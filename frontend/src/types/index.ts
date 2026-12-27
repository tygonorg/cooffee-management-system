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
  // Phase 1 additions
  today_revenue?: number | null;
  paid_orders_today?: number | null;
  average_order_value?: number | null;
  open_tables_count?: number | null;
  active_products_count?: number | null;
  current_cash_balance?: number | null;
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

// =====================================================================
// Phase 1: Menu, Modifiers, Zones, Tables, Orders, Payments, Cash Ledger
// =====================================================================

export type ProductStatus = 'available' | 'out_of_stock' | 'inactive';
export type SelectionType = 'single' | 'multiple';
export type TableStatus = 'available' | 'occupied' | 'reserved' | 'waiting_payment';
export type OrderChannel = 'dine_in' | 'take_away' | 'delivery';
export type OrderStatus = 'open' | 'paid' | 'cancelled' | 'refunded';
export type DiscountType = 'none' | 'percent' | 'fixed';
export type PaymentMethod = 'cash' | 'bank_transfer' | 'card' | 'ewallet';
export type CashLedgerEntryType = 'sale_cash' | 'refund_cash' | 'adjustment';

export interface Category {
  id: string;
  name: string;
  description: string;
  sort_order: number;
  is_active: boolean;
  created_at: string;
  updated_at: string;
}

export interface ProductVariant {
  id: string;
  product_id: string;
  name: string;
  price_adjustment: number;
  is_default: boolean;
  sort_order: number;
}

export interface ProductVariantInput {
  id?: string;
  name: string;
  price_adjustment: number;
  is_default: boolean;
  sort_order: number;
}

export interface Product {
  id: string;
  category_id: string;
  category_name: string;
  sku: string;
  name: string;
  description: string;
  image_url: string;
  base_price: number;
  status: ProductStatus;
  sort_order: number;
  variants: ProductVariant[];
  modifier_group_ids: string[];
  created_at: string;
  updated_at: string;
}

export interface ModifierOption {
  id: string;
  group_id: string;
  name: string;
  price_adjustment: number;
  is_available: boolean;
  sort_order: number;
}

export interface ModifierOptionInput {
  id?: string;
  name: string;
  price_adjustment: number;
  is_available: boolean;
  sort_order: number;
}

export interface ModifierGroup {
  id: string;
  name: string;
  selection_type: SelectionType;
  is_required: boolean;
  sort_order: number;
  options: ModifierOption[];
}

export interface PosMenuResponse {
  categories: Category[];
  products: Product[];
  modifier_groups: ModifierGroup[];
}

export interface SaveProductPayload {
  category_id: string;
  sku: string;
  name: string;
  description: string;
  image_url?: string;
  base_price: number;
  status: ProductStatus;
  sort_order: number;
  variants: ProductVariantInput[];
  modifier_group_ids: string[];
}

export interface SaveModifierGroupPayload {
  name: string;
  selection_type: SelectionType;
  is_required: boolean;
  sort_order: number;
  options: ModifierOptionInput[];
}

export interface Zone {
  id: string;
  name: string;
  sort_order: number;
  is_active: boolean;
  created_at: string;
  updated_at: string;
}

export interface CafeTable {
  id: string;
  zone_id: string;
  zone_name: string;
  name: string;
  capacity: number;
  status: TableStatus;
  sort_order: number;
  is_active: boolean;
  active_order_id: string | null;
  active_invoice_number: string | null;
  active_order_count: number;
  opened_at: string | null;
  current_total: number | null;
  created_at: string;
  updated_at: string;
}

export interface OrderItemModifier {
  id: string;
  order_item_id: string;
  modifier_option_id: string | null;
  group_name_snapshot: string;
  option_name_snapshot: string;
  price_adjustment: number;
}

export interface OrderItem {
  id: string;
  order_id: string;
  product_id: string | null;
  variant_id: string | null;
  product_name_snapshot: string;
  variant_name_snapshot: string;
  unit_price: number;
  unit_cost_snapshot: number;
  quantity: number;
  line_total: number;
  notes: string;
  kitchen_status: string;
  modifiers: OrderItemModifier[];
  created_at: string;
}

export interface PaymentRecord {
  id: string;
  order_id: string;
  method: PaymentMethod;
  amount: number;
  cash_received: number | null;
  change_given: number | null;
  reference_code: string | null;
  shift_id: string | null;
  cashier_id: string | null;
  cashier_name: string | null;
  paid_at: string;
}

export interface CashLedgerEntry {
  id: string;
  order_id: string;
  invoice_number: string;
  payment_id: string | null;
  shift_id: string | null;
  entry_type: CashLedgerEntryType;
  cash_due: number;
  cash_received: number;
  change_given: number;
  net_cash_delta: number;
  running_balance: number;
  cashier_id: string | null;
  cashier_name: string | null;
  note: string;
  created_at: string;
}

export interface OrderHeader {
  id: string;
  invoice_number: string;
  channel: OrderChannel;
  delivery_source: string | null;
  table_id: string | null;
  table_name: string | null;
  zone_name: string | null;
  status: OrderStatus;
  subtotal: number;
  discount_type: DiscountType;
  discount_value: number;
  discount_amount: number;
  vat_percent: number;
  vat_amount: number;
  total_amount: number;
  notes: string;
  created_by: string | null;
  created_by_name: string | null;
  paid_at: string | null;
  cancelled_at: string | null;
  cancelled_by: string | null;
  cancelled_by_name: string | null;
  cancelled_reason: string | null;
  created_at: string;
  updated_at: string;
}

export interface OrderDetail extends OrderHeader {
  items: OrderItem[];
  payments: PaymentRecord[];
  cash_ledger_entries: CashLedgerEntry[];
}

export interface OrderListItem extends OrderHeader {
  item_count: number;
  payment_methods: PaymentMethod[];
}

export interface OrderListResponse {
  items: OrderListItem[];
  total: number;
  page: number;
  page_size: number;
  total_pages: number;
}

export interface OrderItemInput {
  product_id: string;
  variant_id?: string | null;
  quantity: number;
  modifier_option_ids: string[];
  notes: string;
}

export interface PaymentInput {
  method: PaymentMethod;
  amount: number;
  cash_received?: number;
  reference_code?: string;
}

export interface CreateOrderPayload {
  channel: OrderChannel;
  delivery_source?: string | null;
  table_id?: string | null;
  discount_type: DiscountType;
  discount_value: number;
  notes: string;
  items: OrderItemInput[];
  payments: PaymentInput[];
}

export interface ListOrdersParams {
  date?: string;
  from_date?: string;
  to_date?: string;
  status?: OrderStatus | '';
  channel?: OrderChannel | '';
  table_id?: string;
  search?: string;
  page?: number;
  page_size?: number;
}

export interface CashLedgerParams {
  date?: string;
  from_date?: string;
  to_date?: string;
  invoice_number?: string;
  entry_type?: CashLedgerEntryType | '';
  search?: string;
  page?: number;
  page_size?: number;
}

export interface CashLedgerResponse {
  items: CashLedgerEntry[];
  total: number;
  page: number;
  page_size: number;
  total_pages: number;
  total_cash_in: number;
  total_cash_refund: number;
  total_adjustment: number;
  period_net_delta: number;
  current_balance: number;
}

export interface SalesSummaryResponse {
  date: string;
  today_revenue: number;
  paid_orders_count: number;
  open_orders_count: number;
  average_order_value: number;
  open_tables_count: number;
  total_tables_count: number;
  current_cash_balance: number;
  payment_breakdown: {
    method: PaymentMethod;
    total_amount: number;
    transaction_count: number;
  }[];
  top_products: {
    product_id: string | null;
    product_name: string;
    quantity_sold: number;
    revenue: number;
  }[];
  revenue_last_7_days: {
    date: string;
    revenue: number;
    order_count: number;
  }[];
}

// =====================================================================
// Phase 2: Realtime Barista KDS & Shifts / Denominations / Handover
// =====================================================================

export type KitchenStatus = 'pending' | 'preparing' | 'ready' | 'served';
export type ShiftStatus = 'open' | 'closed';
export type CashMovementType = 'cash_in' | 'cash_out' | 'cash_drop';

export interface RealtimeEventPayload<T = Record<string, unknown>> {
  event: string;
  timestamp: string;
  data: T;
}

export interface KdsOrderItem {
  id: string;
  order_id: string;
  product_id: string | null;
  product_name_snapshot: string;
  variant_name_snapshot: string;
  quantity: number;
  notes: string;
  kitchen_status: KitchenStatus;
  kitchen_updated_at: string | null;
  modifiers: OrderItemModifier[];
  created_at: string;
}

export interface KdsOrderCard {
  id: string;
  invoice_number: string;
  channel: OrderChannel;
  delivery_source: string | null;
  table_id: string | null;
  table_name: string | null;
  zone_name: string | null;
  status: OrderStatus;
  overall_status: KitchenStatus;
  notes: string;
  elapsed_seconds: number;
  items: KdsOrderItem[];
  created_at: string;
  updated_at: string;
}

export interface ShiftRow {
  id: string;
  shift_code: string;
  status: ShiftStatus;
  opened_by: string;
  opened_by_name: string | null;
  opened_at: string;
  opening_float: number;
  previous_shift_id: string | null;
  opening_note: string;
  closed_by: string | null;
  closed_by_name: string | null;
  closed_at: string | null;
  expected_cash: number;
  actual_cash: number | null;
  cash_variance: number | null;
  variance_reason: string;
  cash_denominations_json: string;
  cash_dropped_to_safe: number;
  next_shift_float: number;
  handover_to_user_id: string | null;
  handover_to_user_name: string | null;
  handover_verified_at: string | null;
  total_orders_count: number;
  total_cash_sales: number;
  total_cash_refunds: number;
  total_bank_transfer: number;
  total_card_sales: number;
  total_ewallet_sales: number;
  total_cash_in: number;
  total_cash_out: number;
  total_cash_drop: number;
  closing_note: string;
}

export interface CashMovementEntry {
  id: string;
  shift_id: string;
  movement_type: CashMovementType;
  amount: number;
  reason: string;
  created_by: string;
  created_by_name: string | null;
  approved_by: string | null;
  approved_by_name: string | null;
  created_at: string;
}

export interface ShiftDetail extends ShiftRow {
  denominations: Record<string, number>;
  cash_ledger_entries: CashLedgerEntry[];
  cash_movements: CashMovementEntry[];
}

export interface CurrentShiftResponse {
  active_shift: ShiftDetail | null;
  last_closed_shift: ShiftRow | null;
  suggested_opening_float: number;
}

export interface ShiftListResponse {
  items: ShiftRow[];
  total: number;
  page: number;
  page_size: number;
  total_pages: number;
}

export interface OpenShiftPayload {
  opening_float: number;
  opening_note?: string;
}

export interface CreateCashMovementPayload {
  movement_type: CashMovementType;
  amount: number;
  reason: string;
  approved_by_pin?: string;
}

export interface CloseShiftPayload {
  denominations?: Record<string, number>;
  actual_cash?: number;
  variance_reason?: string;
  cash_dropped_to_safe: number;
  next_shift_float: number;
  handover_to_pin?: string;
  closing_note?: string;
}

export interface ListShiftsParams {
  date?: string;
  from_date?: string;
  to_date?: string;
  opened_by?: string;
  status?: ShiftStatus | '';
  page?: number;
  page_size?: number;
}
