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
  loyalty_earn_vnd_per_point: number;
  loyalty_redeem_vnd_per_point: number;
  loyalty_silver_threshold: number;
  loyalty_gold_threshold: number;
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
  loyalty_earn_vnd_per_point?: number;
  loyalty_redeem_vnd_per_point?: number;
  loyalty_silver_threshold?: number;
  loyalty_gold_threshold?: number;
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
  // Phase 3 additions (admin/manager)
  low_stock_count?: number | null;
  expiring_batches_count?: number | null;
  unpaid_payables_total?: number | null;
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
  qr_token?: string | null;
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
  customer_id: string | null;
  customer_name: string | null;
  customer_phone: string | null;
  customer_tier: CustomerTier | null;
  promotion_id: string | null;
  promotion_code_snapshot: string | null;
  promotion_name: string | null;
  promotion_discount_amount: number;
  points_redeemed: number;
  points_discount_amount: number;
  points_earned: number;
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
  customer_id?: string | null;
  promotion_id?: string | null;
  promotion_code?: string | null;
  points_to_redeem?: number;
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

// =====================================================================
// Phase 3: Inventory, WAC/BOM Cost Engine, Suppliers & Payables
// =====================================================================

export type PoStatus = 'draft' | 'received' | 'cancelled';
export type PoPaymentStatus = 'unpaid' | 'partial' | 'paid';
export type FundSource = 'cash_drawer' | 'main_cash' | 'bank_account';
export type InventoryTxType =
  | 'purchase_in'
  | 'sale_deduct'
  | 'refund_restore'
  | 'waste_out'
  | 'stocktake_adjust'
  | 'manual_adjust';

export interface Supplier {
  id: string;
  code: string;
  name: string;
  contact_name: string;
  phone: string;
  email: string;
  address: string;
  bank_bin: string;
  bank_account_no: string;
  bank_account_name: string;
  payment_term_days: number;
  notes: string;
  is_active: boolean;
  created_at: string;
  updated_at: string;
}

export interface SupplierIngredient {
  supplier_id: string;
  ingredient_id: string;
  ingredient_sku: string;
  ingredient_name: string;
  purchase_unit: string;
  base_unit: string;
  conversion_factor: number;
  last_unit_price: number;
  lead_time_days: number;
  notes: string;
  updated_at: string;
}

export interface SupplierDetail extends Supplier {
  ingredients: SupplierIngredient[];
  total_orders_count: number;
  unpaid_po_count: number;
  overdue_po_count: number;
  total_purchased_amount: number;
  total_paid_amount: number;
  outstanding_balance: number;
}

export interface SaveSupplierPayload {
  code: string;
  name: string;
  contact_name?: string;
  phone?: string;
  email?: string;
  address?: string;
  bank_bin?: string;
  bank_account_no?: string;
  bank_account_name?: string;
  payment_term_days?: number;
  notes?: string;
  is_active?: boolean;
}

export interface SupplierPayableItem {
  supplier_id: string;
  supplier_code: string;
  supplier_name: string;
  bank_bin: string;
  bank_account_no: string;
  bank_account_name: string;
  payment_term_days: number;
  total_po_count: number;
  unpaid_po_count: number;
  overdue_po_count: number;
  total_amount: number;
  paid_amount: number;
  outstanding_balance: number;
  overdue_amount: number;
  earliest_due_date: string | null;
}

export interface PayablesSummaryResponse {
  today: string;
  total_outstanding: number;
  total_overdue: number;
  total_unpaid_po_count: number;
  total_overdue_po_count: number;
  suppliers: SupplierPayableItem[];
}

export interface Ingredient {
  id: string;
  sku: string;
  name: string;
  category: string;
  base_unit: string;
  purchase_unit: string;
  conversion_factor: number;
  current_stock: number;
  min_stock: number;
  weighted_avg_cost: number;
  last_purchase_price: number;
  is_active: boolean;
  is_low_stock: boolean;
  is_negative_stock: boolean;
  stock_in_purchase_unit: number;
  stock_value: number;
  created_at: string;
  updated_at: string;
}

export interface SaveIngredientPayload {
  sku: string;
  name: string;
  category?: string;
  base_unit: string;
  purchase_unit: string;
  conversion_factor: number;
  current_stock?: number;
  min_stock?: number;
  weighted_avg_cost?: number;
  last_purchase_price?: number;
  is_active?: boolean;
}

export interface PurchaseOrderRow {
  id: string;
  po_number: string;
  supplier_id: string;
  supplier_code: string;
  supplier_name: string;
  supplier_bank_bin: string;
  supplier_bank_account_no: string;
  supplier_bank_account_name: string;
  status: PoStatus;
  payment_status: PoPaymentStatus;
  subtotal: number;
  discount_amount: number;
  vat_amount: number;
  total_amount: number;
  paid_amount: number;
  remaining_amount: number;
  is_overdue: boolean;
  due_date: string | null;
  received_at: string | null;
  notes: string;
  created_by: string | null;
  created_by_name: string | null;
  received_by: string | null;
  received_by_name: string | null;
  created_at: string;
  updated_at: string;
}

export interface PurchaseOrderListItem extends PurchaseOrderRow {
  item_count: number;
}

export interface PurchaseOrderListResponse {
  items: PurchaseOrderListItem[];
  total: number;
  page: number;
  page_size: number;
  total_pages: number;
}

export interface PurchaseOrderItem {
  id: string;
  purchase_order_id: string;
  ingredient_id: string;
  ingredient_sku: string;
  ingredient_name: string;
  purchase_unit: string;
  base_unit: string;
  quantity_in_purchase_unit: number;
  conversion_factor_snapshot: number;
  base_quantity: number;
  unit_price: number;
  line_total: number;
  batch_number: string;
  expiry_date: string | null;
}

export interface SupplierPayment {
  id: string;
  purchase_order_id: string;
  supplier_id: string;
  amount: number;
  payment_method: PaymentMethod;
  fund_source: FundSource;
  reference_code: string;
  note: string;
  paid_by: string | null;
  paid_by_name: string | null;
  paid_at: string;
}

export interface PurchaseOrderDetail extends PurchaseOrderRow {
  items: PurchaseOrderItem[];
  payments: SupplierPayment[];
}

export interface CreatePurchaseOrderPayload {
  supplier_id: string;
  discount_amount?: number;
  vat_amount?: number;
  due_date?: string | null;
  notes?: string;
  items: {
    ingredient_id: string;
    quantity_in_purchase_unit: number;
    unit_price: number;
    batch_number?: string;
    expiry_date?: string | null;
  }[];
}

export interface InventoryTransaction {
  id: string;
  ingredient_id: string;
  ingredient_sku: string;
  ingredient_name: string;
  base_unit: string;
  tx_type: InventoryTxType;
  quantity_delta: number;
  stock_after: number;
  unit_cost_at_tx: number;
  total_cost: number;
  reference_type: string;
  reference_id: string | null;
  note: string;
  created_by: string | null;
  created_by_name: string | null;
  created_at: string;
}

export interface InventoryTransactionListResponse {
  items: InventoryTransaction[];
  total: number;
  page: number;
  page_size: number;
  total_pages: number;
}

export interface ExpiringBatchItem {
  po_item_id: string;
  purchase_order_id: string;
  po_number: string;
  ingredient_id: string;
  ingredient_sku: string;
  ingredient_name: string;
  batch_number: string;
  expiry_date: string;
  base_quantity: number;
  base_unit: string;
  days_remaining: number;
}

export interface InventoryAlertsResponse {
  today: string;
  low_stock_count: number;
  negative_stock_count: number;
  expiring_count: number;
  low_stock_items: Ingredient[];
  expiring_batches: ExpiringBatchItem[];
}

export interface StocktakeRow {
  id: string;
  stocktake_code: string;
  status: string;
  note: string;
  total_variance_value: number;
  created_by: string | null;
  created_by_name: string | null;
  created_at: string;
}

export interface StocktakeItem {
  id: string;
  stocktake_id: string;
  ingredient_id: string;
  ingredient_sku: string;
  ingredient_name: string;
  base_unit: string;
  theoretical_stock: number;
  actual_stock: number;
  variance_qty: number;
  unit_cost_snapshot: number;
  variance_value: number;
  note: string;
}

export interface StocktakeDetail extends StocktakeRow {
  items: StocktakeItem[];
}

export interface RecipeLineView {
  id: string;
  ingredient_id: string;
  ingredient_sku: string;
  ingredient_name: string;
  base_unit: string;
  weighted_avg_cost: number;
  current_stock: number;
  quantity_required: number;
  line_cost: number;
  notes: string;
}

export interface RecipeGroupView {
  variant_id: string | null;
  variant_name: string;
  uses_fallback: boolean;
  selling_price: number;
  estimated_cogs: number;
  gross_profit: number;
  food_cost_percent: number;
  high_cost_warning: boolean;
  lines: RecipeLineView[];
}

export interface ProductRecipesResponse {
  product_id: string;
  product_sku: string;
  product_name: string;
  category_name: string;
  base_price: number;
  threshold_percent: number;
  default_recipe: RecipeGroupView;
  variant_recipes: RecipeGroupView[];
}

export interface MenuCostAnalysisItem {
  product_id: string;
  product_sku: string;
  product_name: string;
  category_name: string;
  status: ProductStatus;
  has_recipe: boolean;
  selling_price: number;
  estimated_cogs: number;
  gross_profit: number;
  food_cost_percent: number;
  high_cost_warning: boolean;
  ingredient_count: number;
}

export interface TheoreticalVsActualSummary {
  total_sales_revenue: number;
  total_snapshot_cogs: number;
  total_waste_cost: number;
  total_stocktake_variance_cost: number;
  actual_total_cost: number;
  variance_amount: number;
  gross_profit_snapshot: number;
  actual_gross_profit: number;
  snapshot_food_cost_percent: number;
  actual_food_cost_percent: number;
}

export interface RecipesCostAnalysisResponse {
  threshold_percent: number;
  total_products: number;
  products_with_recipe: number;
  high_cost_count: number;
  average_food_cost_percent: number;
  items: MenuCostAnalysisItem[];
  theoretical_vs_actual: TheoreticalVsActualSummary;
}

// =====================================================================
// Phase 4: CRM, Loyalty & Promotions
// =====================================================================

export type CustomerTier = 'member' | 'silver' | 'gold';
export type LoyaltyTxType =
  | 'earn'
  | 'redeem'
  | 'refund_clawback'
  | 'refund_restore'
  | 'manual_adjust';
export type PromoType = 'voucher' | 'happy_hour' | 'combo';
export type PromoDiscountType = 'percent' | 'fixed';

export interface Customer {
  id: string;
  phone: string;
  full_name: string;
  birthday: string | null;
  notes: string;
  tier: CustomerTier;
  points_balance: number;
  lifetime_points: number;
  total_spent: number;
  visit_count: number;
  last_visit_at: string | null;
  is_active: boolean;
  created_at: string;
  updated_at: string;
}

export interface CustomerSummaryStats {
  total_customers: number;
  member_count: number;
  silver_count: number;
  gold_count: number;
}

export interface CustomerListResponse {
  items: Customer[];
  total: number;
  page: number;
  page_size: number;
  total_pages: number;
  summary: CustomerSummaryStats;
}

export interface CustomerLookupResponse {
  customer: Customer | null;
}

export interface CustomerRecentOrder {
  id: string;
  invoice_number: string;
  channel: OrderChannel;
  status: OrderStatus;
  total_amount: number;
  promotion_code_snapshot: string | null;
  promotion_discount_amount: number;
  points_redeemed: number;
  points_earned: number;
  paid_at: string | null;
  created_at: string;
}

export interface FavoriteProductItem {
  product_id: string | null;
  product_name: string;
  total_quantity: number;
  total_spent: number;
}

export interface LoyaltyTransactionEntry {
  id: string;
  customer_id: string;
  order_id: string | null;
  invoice_number: string | null;
  tx_type: LoyaltyTxType;
  points_delta: number;
  balance_after: number;
  note: string;
  created_by: string | null;
  created_by_name: string | null;
  created_at: string;
}

export interface CustomerDetail extends Customer {
  recent_orders: CustomerRecentOrder[];
  favorite_products: FavoriteProductItem[];
  loyalty_transactions: LoyaltyTransactionEntry[];
}

export interface SaveCustomerPayload {
  phone: string;
  full_name: string;
  birthday?: string | null;
  clear_birthday?: boolean;
  notes?: string;
  is_active?: boolean;
}

export interface ComboItemRequirement {
  product_id: string;
  min_quantity: number;
}

export interface ComboItemView {
  product_id: string;
  product_sku: string | null;
  product_name: string | null;
  min_quantity: number;
}

export interface Promotion {
  id: string;
  code: string | null;
  name: string;
  description: string;
  promo_type: PromoType;
  discount_type: PromoDiscountType;
  discount_value: number;
  max_discount_amount: number | null;
  min_order_amount: number;
  happy_hour_start: string | null;
  happy_hour_end: string | null;
  combo_items_json: string;
  combo_items: ComboItemView[];
  start_at: string | null;
  end_at: string | null;
  usage_limit: number | null;
  usage_count: number;
  is_active: boolean;
  created_at: string;
  updated_at: string;
}

export interface SavePromotionPayload {
  code?: string | null;
  name: string;
  description?: string;
  promo_type: PromoType;
  discount_type: PromoDiscountType;
  discount_value: number;
  max_discount_amount?: number | null;
  clear_max_discount?: boolean;
  min_order_amount?: number;
  happy_hour_start?: string | null;
  happy_hour_end?: string | null;
  combo_items?: ComboItemRequirement[];
  start_at?: string | null;
  clear_start_at?: boolean;
  end_at?: string | null;
  clear_end_at?: boolean;
  usage_limit?: number | null;
  clear_usage_limit?: boolean;
  is_active?: boolean;
}

export interface EvaluatedPromotion {
  promotion: Promotion;
  discount_amount: number;
}

export interface EvaluatePromotionsResponse {
  evaluated_hhmm: string;
  eligible: EvaluatedPromotion[];
  code_error: string | null;
}

export interface DeletePromotionResponse {
  deleted: boolean;
  deactivated: boolean;
  promotion: Promotion | null;
}

// ---------------------------------------------------------------------
// Phase 5: Finance (Fund Accounts, Ledger, Expenses, P&L & Break-even)
// ---------------------------------------------------------------------
export type FundAccountType = 'cash_drawer' | 'main_cash' | 'bank_account' | 'ewallet';
export type FundTxType = 'inflow' | 'outflow' | 'transfer_in' | 'transfer_out';
export type FundTxCategory =
  | 'pos_bank_sale'
  | 'pos_card_sale'
  | 'pos_ewallet_sale'
  | 'pos_refund'
  | 'shift_cash_drop'
  | 'supplier_payment'
  | 'operating_expense'
  | 'manual_in'
  | 'manual_out'
  | 'fund_transfer';
export type CostType = 'fixed' | 'variable';

export interface FundAccount {
  id: string;
  code: string;
  name: string;
  account_type: FundAccountType;
  opening_balance: number;
  current_balance: number;
  is_active: boolean;
  notes: string;
  created_at: string;
  updated_at: string;
}

export interface FinancialTransaction {
  id: string;
  fund_account_id: string;
  fund_account_code: string;
  fund_account_name: string;
  tx_type: FundTxType;
  category: FundTxCategory;
  amount: number;
  balance_after: number;
  reference_type: string | null;
  reference_id: string | null;
  note: string;
  tx_date: string;
  created_by: string | null;
  created_by_name: string | null;
  created_at: string;
}

export interface FinancialTransactionListResponse {
  items: FinancialTransaction[];
  total: number;
  page: number;
  page_size: number;
  total_inflow: number;
  total_outflow: number;
}

export interface ExpenseCategory {
  id: string;
  code: string;
  name: string;
  cost_type: CostType;
  is_active: boolean;
  sort_order: number;
  created_at: string;
}

export interface ExpenseRow {
  id: string;
  expense_code: string;
  category_id: string;
  category_code: string;
  category_name: string;
  fund_account_id: string | null;
  fund_account_name: string | null;
  title: string;
  amount: number;
  cost_type: CostType;
  expense_date: string;
  is_recurring: boolean;
  recurrence_day: number | null;
  amortize_months: number;
  note: string;
  created_by: string | null;
  created_by_name: string | null;
  created_at: string;
  updated_at: string;
}

export interface ExpenseListResponse {
  items: ExpenseRow[];
  total: number;
  page: number;
  page_size: number;
  total_amount: number;
  fixed_total: number;
  variable_total: number;
}

export interface SaveExpensePayload {
  category_id: string;
  fund_account_id?: string | null;
  clear_fund_account?: boolean;
  title: string;
  amount: number;
  cost_type?: CostType;
  expense_date: string;
  is_recurring?: boolean;
  recurrence_day?: number | null;
  clear_recurrence_day?: boolean;
  amortize_months?: number;
  note?: string;
}

export interface PnlExpenseBreakdownItem {
  category_id: string;
  category_code: string;
  category_name: string;
  cost_type: CostType;
  amount: number;
  expense_count: number;
}

export interface PnlDailyPoint {
  date: string;
  net_revenue: number;
  total_cogs: number;
  opex: number;
  net_profit: number;
}

export interface PnlStatementResponse {
  from: string;
  to: string;
  days_count: number;
  paid_orders_count: number;
  refunded_orders_count: number;
  gross_sales: number;
  manual_discounts: number;
  promotion_discounts: number;
  points_discounts: number;
  total_discounts: number;
  refunded_amount: number;
  vat_collected: number;
  net_revenue: number;
  cogs_from_sales: number;
  inventory_waste_cost: number;
  total_cogs: number;
  gross_profit: number;
  gross_margin_percent: number;
  fixed_expenses: number;
  variable_expenses: number;
  total_opex: number;
  expense_breakdown: PnlExpenseBreakdownItem[];
  net_profit: number;
  net_margin_percent: number;
  estimated_payroll: number;
  contribution_margin: number;
  contribution_margin_ratio: number;
  break_even_revenue: number;
  daily_break_even_revenue: number;
  daily_series: PnlDailyPoint[];
}

// ---------------------------------------------------------------------
// Phase 5: Advanced Reports & CSV Export
// ---------------------------------------------------------------------
export type MenuQuadrant = 'star' | 'plowhorse' | 'puzzle' | 'dog';
export type ExportCsvReportType =
  | 'pnl'
  | 'orders'
  | 'cash_ledger'
  | 'menu_engineering'
  | 'payables'
  | 'payroll';

export interface MenuEngineeringItem {
  product_id: string | null;
  product_name: string;
  category_name: string;
  quantity_sold: number;
  revenue: number;
  total_cogs: number;
  gross_profit: number;
  avg_unit_price: number;
  avg_unit_cost: number;
  unit_margin: number;
  margin_percent: number;
  quadrant: MenuQuadrant;
}

export interface MenuEngineeringResponse {
  from: string;
  to: string;
  total_quantity_sold: number;
  total_revenue: number;
  total_gross_profit: number;
  avg_quantity_threshold: number;
  avg_unit_margin_threshold: number;
  stars_count: number;
  plowhorses_count: number;
  puzzles_count: number;
  dogs_count: number;
  items: MenuEngineeringItem[];
}

export interface HourlySalesPoint {
  hour: number;
  label: string;
  order_count: number;
  revenue: number;
}

export interface HourlySalesResponse {
  from: string;
  to: string;
  total_orders: number;
  total_revenue: number;
  peak_hour: number | null;
  hours: HourlySalesPoint[];
}

export interface StaffPerformanceItem {
  user_id: string | null;
  full_name: string;
  role: string;
  paid_orders_count: number;
  total_revenue: number;
  avg_order_value: number;
  cancelled_orders_count: number;
  refunded_orders_count: number;
  refunded_amount: number;
}

export interface StaffPerformanceResponse {
  from: string;
  to: string;
  items: StaffPerformanceItem[];
}

// ---------------------------------------------------------------------
// Phase 5: HR, Schedules, Attendance & Payroll
// ---------------------------------------------------------------------
export type EmploymentType = 'full_time' | 'part_time';
export type WorkShiftName = 'morning' | 'afternoon' | 'evening' | 'full';

export interface StaffProfileView {
  user_id: string;
  username: string;
  full_name: string;
  role: UserRole;
  is_active: boolean;
  has_pin: boolean;
  employment_type: EmploymentType;
  hourly_rate: number;
  monthly_salary: number;
  monthly_allowance: number;
  standard_hours_per_month: number;
  bank_info: string;
  notes: string;
  updated_at: string | null;
}

export interface WorkScheduleRow {
  id: string;
  user_id: string;
  user_full_name: string;
  user_role: UserRole;
  work_date: string;
  shift_name: WorkShiftName;
  start_time: string;
  end_time: string;
  note: string;
  created_by: string | null;
  created_at: string;
}

export interface AttendanceRow {
  id: string;
  user_id: string;
  user_full_name: string;
  user_role: UserRole;
  work_date: string;
  clock_in_at: string;
  clock_out_at: string | null;
  worked_minutes: number;
  clock_in_method: 'pin' | 'web';
  note: string;
  created_at: string;
  updated_at: string;
}

export interface PayrollSummaryItem {
  user_id: string;
  username: string;
  full_name: string;
  role: UserRole;
  employment_type: EmploymentType;
  hourly_rate: number;
  monthly_salary: number;
  monthly_allowance: number;
  standard_hours_per_month: number;
  session_count: number;
  open_sessions_count: number;
  attendance_days: number;
  worked_minutes: number;
  worked_hours: number;
  base_pay: number;
  allowance_pay: number;
  estimated_wage: number;
}

export interface PayrollSummaryResponse {
  from: string;
  to: string;
  total_worked_minutes: number;
  total_worked_hours: number;
  total_estimated_payroll: number;
  items: PayrollSummaryItem[];
}

// Phase 6: QR Order & Production Hardening
export interface PublicStoreInfo {
  store_name: string;
  address: string;
  phone: string;
}

export interface PublicTableInfo {
  id: string;
  name: string;
  zone_name: string;
  capacity: number;
}

export interface PublicCategoryInfo {
  id: string;
  name: string;
  description: string;
  sort_order: number;
}

export interface PublicVariantInfo {
  id: string;
  name: string;
  price_adjustment: number;
  is_default: boolean;
  sort_order: number;
}

export interface PublicModifierOptionInfo {
  id: string;
  name: string;
  price_adjustment: number;
  sort_order: number;
}

export interface PublicModifierGroupInfo {
  id: string;
  name: string;
  selection_type: 'single' | 'multiple' | string;
  is_required: boolean;
  sort_order: number;
  options: PublicModifierOptionInfo[];
}

export interface PublicProductInfo {
  id: string;
  category_id: string;
  category_name: string;
  name: string;
  description: string;
  base_price: number;
  image_url: string;
  sort_order: number;
  variants: PublicVariantInfo[];
  modifier_group_ids: string[];
}

export interface PublicQrMenuResponse {
  store: PublicStoreInfo;
  table: PublicTableInfo;
  categories: PublicCategoryInfo[];
  products: PublicProductInfo[];
  modifier_groups: PublicModifierGroupInfo[];
}

export interface QrOrderModifierSnapshot {
  modifier_option_id: string;
  group_name: string;
  option_name: string;
  price_adjustment: number;
}

export interface QrOrderItemSnapshot {
  product_id: string;
  variant_id: string | null;
  product_name: string;
  variant_name: string;
  modifier_option_ids: string[];
  modifiers: QrOrderModifierSnapshot[];
  unit_price: number;
  quantity: number;
  line_total: number;
  notes: string;
}

export type QrOrderStatus = 'pending' | 'approved' | 'rejected';

export interface QrOrderRequestView {
  id: string;
  request_code: string;
  table_id: string;
  table_name: string;
  zone_name: string;
  customer_name: string;
  customer_phone: string;
  notes: string;
  status: QrOrderStatus;
  items: QrOrderItemSnapshot[];
  estimated_total: number;
  approved_order_id: string | null;
  approved_invoice_number: string | null;
  approved_order_status: string | null;
  reviewed_by: string | null;
  reviewed_by_name: string | null;
  reviewed_at: string | null;
  reject_reason: string;
  created_at: string;
}

export interface PublicQrOrderStatusResponse {
  id: string;
  request_code: string;
  table_name: string;
  zone_name: string;
  status: QrOrderStatus;
  customer_name: string;
  customer_phone: string;
  notes: string;
  items: QrOrderItemSnapshot[];
  estimated_total: number;
  invoice_number: string | null;
  approved_order_status: string | null;
  reject_reason: string;
  reviewed_at: string | null;
  created_at: string;
}

export interface ApproveQrOrderResponse {
  request: QrOrderRequestView;
  order: OrderDetail;
  created_new_order: boolean;
}

export interface SystemInfoResponse {
  app_name: string;
  version: string;
  db_driver: string;
  timezone: string;
  auth_rate_limit_per_min: number;
  backup_dir: string;
  total_backups: number;
  security_headers_enabled: boolean;
}

export interface BackupRecordView {
  id: string;
  filename: string;
  driver: string;
  size_bytes: number;
  created_by: string | null;
  created_by_name: string | null;
  note: string;
  file_exists: boolean;
  created_at: string;
}

export interface BackupVerifyResponse {
  id: string;
  filename: string;
  driver: string;
  ok: boolean;
  file_exists: boolean;
  size_bytes: number;
  table_count: number;
  integrity_message: string;
  checked_at: string;
}
