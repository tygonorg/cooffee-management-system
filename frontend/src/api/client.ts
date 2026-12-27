import type {
  AuditLogListResponse,
  AuditLogParams,
  AuthResponse,
  CafeTable,
  CashLedgerParams,
  CashLedgerResponse,
  CashMovementEntry,
  Category,
  CloseShiftPayload,
  CreateCashMovementPayload,
  CreateOrderPayload,
  CreatePurchaseOrderPayload,
  CreateUserPayload,
  CurrentShiftResponse,
  Customer,
  CustomerDetail,
  CustomerListResponse,
  CustomerLookupResponse,
  CustomerTier,
  DeletePromotionResponse,
  DiscountType,
  EvaluatePromotionsResponse,
  FundSource,
  HealthResponse,
  Ingredient,
  InventoryAlertsResponse,
  InventoryTransactionListResponse,
  InventoryTxType,
  KdsOrderCard,
  KitchenStatus,
  ListOrdersParams,
  ListShiftsParams,
  ListUsersParams,
  ModifierGroup,
  OpenShiftPayload,
  OrderChannel,
  OrderDetail,
  OrderItemInput,
  OrderListResponse,
  OverviewResponse,
  PayablesSummaryResponse,
  PaymentInput,
  PaymentMethod,
  PoPaymentStatus,
  PoStatus,
  PosMenuResponse,
  Product,
  ProductRecipesResponse,
  ProductStatus,
  PromoType,
  PurchaseOrderDetail,
  PurchaseOrderListResponse,
  RecipesCostAnalysisResponse,
  SalesSummaryResponse,
  SaveCustomerPayload,
  SaveIngredientPayload,
  SaveModifierGroupPayload,
  SaveProductPayload,
  SavePromotionPayload,
  SaveSupplierPayload,
  Promotion,
  ShiftDetail,
  ShiftListResponse,
  StocktakeDetail,
  StocktakeRow,
  StoreSettings,
  Supplier,
  SupplierDetail,
  TableStatus,
  UpdateStoreSettingsPayload,
  UpdateUserPayload,
  User,
  Zone,
  AttendanceRow,
  CostType,
  EmploymentType,
  ExpenseCategory,
  ExpenseListResponse,
  ExpenseRow,
  ExportCsvReportType,
  FinancialTransaction,
  FinancialTransactionListResponse,
  FundAccount,
  FundTxCategory,
  FundTxType,
  HourlySalesResponse,
  MenuEngineeringResponse,
  PayrollSummaryResponse,
  PnlStatementResponse,
  SaveExpensePayload,
  StaffPerformanceResponse,
  StaffProfileView,
  WorkScheduleRow,
  WorkShiftName,
  ApproveQrOrderResponse,
  BackupRecordView,
  BackupVerifyResponse,
  PublicQrMenuResponse,
  PublicQrOrderStatusResponse,
  QrOrderRequestView,
  QrOrderStatus,
  SystemInfoResponse,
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

async function publicRequest<T>(path: string, init?: RequestInit): Promise<T> {
  let res: Response;
  try {
    res = await fetch(`${API_BASE}${path}`, {
      ...init,
      headers: {
        'Content-Type': 'application/json',
        ...((init?.headers as Record<string, string> | undefined) ?? {}),
      },
    });
  } catch {
    throw new ApiError(0, 'Không thể kết nối đến máy chủ. Vui lòng kiểm tra Wi-Fi quán.');
  }

  if (!res.ok) {
    let message = `Yêu cầu thất bại (${res.status})`;
    try {
      const body = (await res.json()) as { error?: string };
      if (body.error) message = body.error;
    } catch {
      // ignore non-JSON body
    }
    throw new ApiError(res.status, message);
  }

  return (await res.json()) as T;
}

export const api = {
  // Phase 0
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

  salesSummary: () => request<SalesSummaryResponse>('/dashboard/sales-summary'),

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

  // Phase 1: Menu & Modifiers
  getPosMenu: () => request<PosMenuResponse>('/menu/pos'),

  listCategories: (includeInactive = true) =>
    request<Category[]>(`/categories?include_inactive=${includeInactive}`),

  createCategory: (payload: { name: string; description: string; sort_order: number; is_active: boolean }) =>
    request<Category>('/categories', { method: 'POST', body: JSON.stringify(payload) }),

  updateCategory: (
    id: string,
    payload: { name?: string; description?: string; sort_order?: number; is_active?: boolean },
  ) => request<Category>(`/categories/${encodeURIComponent(id)}`, { method: 'PUT', body: JSON.stringify(payload) }),

  deleteCategory: (id: string) =>
    request<void>(`/categories/${encodeURIComponent(id)}`, { method: 'DELETE' }),

  listProducts: (params?: { category_id?: string; status?: string; search?: string }) => {
    const qs = new URLSearchParams();
    if (params?.category_id) qs.set('category_id', params.category_id);
    if (params?.status) qs.set('status', params.status);
    if (params?.search?.trim()) qs.set('search', params.search.trim());
    const suffix = qs.toString() ? `?${qs.toString()}` : '';
    return request<Product[]>(`/products${suffix}`);
  },

  createProduct: (payload: SaveProductPayload) =>
    request<Product>('/products', { method: 'POST', body: JSON.stringify(payload) }),

  updateProduct: (id: string, payload: Partial<SaveProductPayload>) =>
    request<Product>(`/products/${encodeURIComponent(id)}`, { method: 'PUT', body: JSON.stringify(payload) }),

  updateProductStatus: (id: string, status: ProductStatus) =>
    request<Product>(`/products/${encodeURIComponent(id)}/status`, {
      method: 'PATCH',
      body: JSON.stringify({ status }),
    }),

  listModifierGroups: () => request<ModifierGroup[]>('/modifier-groups'),

  createModifierGroup: (payload: SaveModifierGroupPayload) =>
    request<ModifierGroup>('/modifier-groups', { method: 'POST', body: JSON.stringify(payload) }),

  updateModifierGroup: (id: string, payload: Partial<SaveModifierGroupPayload>) =>
    request<ModifierGroup>(`/modifier-groups/${encodeURIComponent(id)}`, {
      method: 'PUT',
      body: JSON.stringify(payload),
    }),

  deleteModifierGroup: (id: string) =>
    request<void>(`/modifier-groups/${encodeURIComponent(id)}`, { method: 'DELETE' }),

  // Phase 1: Zones & Tables
  listZones: (includeInactive = true) =>
    request<Zone[]>(`/zones?include_inactive=${includeInactive}`),

  createZone: (payload: { name: string; sort_order: number; is_active: boolean }) =>
    request<Zone>('/zones', { method: 'POST', body: JSON.stringify(payload) }),

  updateZone: (id: string, payload: { name?: string; sort_order?: number; is_active?: boolean }) =>
    request<Zone>(`/zones/${encodeURIComponent(id)}`, { method: 'PUT', body: JSON.stringify(payload) }),

  deleteZone: (id: string) =>
    request<void>(`/zones/${encodeURIComponent(id)}`, { method: 'DELETE' }),

  listTables: (params?: { zone_id?: string; status?: string; include_inactive?: boolean }) => {
    const qs = new URLSearchParams();
    if (params?.zone_id) qs.set('zone_id', params.zone_id);
    if (params?.status) qs.set('status', params.status);
    if (params?.include_inactive !== undefined) qs.set('include_inactive', String(params.include_inactive));
    const suffix = qs.toString() ? `?${qs.toString()}` : '';
    return request<CafeTable[]>(`/tables${suffix}`);
  },

  createTable: (payload: { zone_id: string; name: string; capacity: number; sort_order: number; is_active: boolean }) =>
    request<CafeTable>('/tables', { method: 'POST', body: JSON.stringify(payload) }),

  updateTable: (
    id: string,
    payload: { zone_id?: string; name?: string; capacity?: number; status?: TableStatus; sort_order?: number; is_active?: boolean },
  ) => request<CafeTable>(`/tables/${encodeURIComponent(id)}`, { method: 'PUT', body: JSON.stringify(payload) }),

  updateTableStatus: (id: string, status: TableStatus) =>
    request<CafeTable>(`/tables/${encodeURIComponent(id)}/status`, {
      method: 'PATCH',
      body: JSON.stringify({ status }),
    }),

  transferTable: (sourceTableId: string, targetTableId: string, orderId?: string) =>
    request<{ source_table_id: string; target_table_id: string; moved_order_ids: string[] }>(
      `/tables/${encodeURIComponent(sourceTableId)}/transfer`,
      {
        method: 'POST',
        body: JSON.stringify({ target_table_id: targetTableId, order_id: orderId }),
      },
    ),

  mergeTables: (sourceTableId: string, targetTableId: string) =>
    request<{ source_order_id: string; target_order_id: string; merged_item_count: number; order: OrderDetail }>(
      `/tables/${encodeURIComponent(sourceTableId)}/merge`,
      {
        method: 'POST',
        body: JSON.stringify({ target_table_id: targetTableId }),
      },
    ),

  // Phase 1: Orders & Cash Ledger
  listOrders: (params?: ListOrdersParams) => {
    const qs = new URLSearchParams();
    if (params?.date) qs.set('date', params.date);
    if (params?.from_date) qs.set('from_date', params.from_date);
    if (params?.to_date) qs.set('to_date', params.to_date);
    if (params?.status) qs.set('status', params.status);
    if (params?.channel) qs.set('channel', params.channel);
    if (params?.table_id) qs.set('table_id', params.table_id);
    if (params?.search?.trim()) qs.set('search', params.search.trim());
    if (params?.page) qs.set('page', String(params.page));
    if (params?.page_size) qs.set('page_size', String(params.page_size));
    const suffix = qs.toString() ? `?${qs.toString()}` : '';
    return request<OrderListResponse>(`/orders${suffix}`);
  },

  getOrder: (id: string) => request<OrderDetail>(`/orders/${encodeURIComponent(id)}`),

  createOrder: (payload: CreateOrderPayload) =>
    request<OrderDetail>('/orders', { method: 'POST', body: JSON.stringify(payload) }),

  updateOrder: (
    id: string,
    payload: {
      channel?: OrderChannel;
      delivery_source?: string | null;
      table_id?: string | null;
      clear_table?: boolean;
      discount_type?: DiscountType;
      discount_value?: number;
      notes?: string;
      customer_id?: string | null;
      clear_customer?: boolean;
      promotion_id?: string | null;
      promotion_code?: string | null;
      clear_promotion?: boolean;
      points_to_redeem?: number;
    },
  ) => request<OrderDetail>(`/orders/${encodeURIComponent(id)}`, { method: 'PUT', body: JSON.stringify(payload) }),

  addOrderItems: (id: string, items: OrderItemInput[]) =>
    request<OrderDetail>(`/orders/${encodeURIComponent(id)}/items`, {
      method: 'POST',
      body: JSON.stringify({ items }),
    }),

  updateOrderItem: (orderId: string, itemId: string, payload: { quantity?: number; notes?: string }) =>
    request<OrderDetail>(`/orders/${encodeURIComponent(orderId)}/items/${encodeURIComponent(itemId)}`, {
      method: 'PATCH',
      body: JSON.stringify(payload),
    }),

  deleteOrderItem: (orderId: string, itemId: string) =>
    request<OrderDetail>(`/orders/${encodeURIComponent(orderId)}/items/${encodeURIComponent(itemId)}`, {
      method: 'DELETE',
    }),

  splitOrder: (
    orderId: string,
    payload: { target_table_id?: string | null; items: { order_item_id: string; quantity: number }[]; notes?: string },
  ) =>
    request<{ source_order: OrderDetail; new_order: OrderDetail }>(
      `/orders/${encodeURIComponent(orderId)}/split`,
      { method: 'POST', body: JSON.stringify(payload) },
    ),

  payOrder: (
    orderId: string,
    payload: {
      payments: PaymentInput[];
      discount_type?: DiscountType;
      discount_value?: number;
      notes?: string;
      customer_id?: string | null;
      clear_customer?: boolean;
      promotion_id?: string | null;
      promotion_code?: string | null;
      clear_promotion?: boolean;
      points_to_redeem?: number;
    },
  ) =>
    request<OrderDetail>(`/orders/${encodeURIComponent(orderId)}/pay`, {
      method: 'POST',
      body: JSON.stringify(payload),
    }),

  cancelOrder: (orderId: string, reason: string) =>
    request<OrderDetail>(`/orders/${encodeURIComponent(orderId)}/cancel`, {
      method: 'POST',
      body: JSON.stringify({ reason }),
    }),

  refundOrder: (orderId: string, reason: string, restoreInventory = false) =>
    request<OrderDetail>(`/orders/${encodeURIComponent(orderId)}/refund`, {
      method: 'POST',
      body: JSON.stringify({ reason, restore_inventory: restoreInventory }),
    }),

  listCashLedger: (params?: CashLedgerParams) => {
    const qs = new URLSearchParams();
    if (params?.date) qs.set('date', params.date);
    if (params?.from_date) qs.set('from_date', params.from_date);
    if (params?.to_date) qs.set('to_date', params.to_date);
    if (params?.invoice_number?.trim()) qs.set('invoice_number', params.invoice_number.trim());
    if (params?.entry_type) qs.set('entry_type', params.entry_type);
    if (params?.search?.trim()) qs.set('search', params.search.trim());
    if (params?.page) qs.set('page', String(params.page));
    if (params?.page_size) qs.set('page_size', String(params.page_size));
    const suffix = qs.toString() ? `?${qs.toString()}` : '';
    return request<CashLedgerResponse>(`/cash-ledger${suffix}`);
  },

  // Phase 2: Realtime Barista KDS
  kdsStreamUrl: () => {
    const token = getStoredToken();
    const qs = token ? `?token=${encodeURIComponent(token)}` : '';
    return `${API_BASE}/kds/stream${qs}`;
  },

  getKdsQueue: (status: 'active' | 'completed' = 'active') =>
    request<KdsOrderCard[]>(`/kds/queue?status=${status}`),

  updateKdsItemStatus: (itemId: string, kitchenStatus: KitchenStatus) =>
    request<KdsOrderCard>(`/kds/items/${encodeURIComponent(itemId)}/status`, {
      method: 'PATCH',
      body: JSON.stringify({ kitchen_status: kitchenStatus }),
    }),

  updateKdsOrderStatus: (orderId: string, kitchenStatus: KitchenStatus) =>
    request<KdsOrderCard>(`/kds/orders/${encodeURIComponent(orderId)}/status`, {
      method: 'PATCH',
      body: JSON.stringify({ kitchen_status: kitchenStatus }),
    }),

  // Phase 2: Shifts, Cash Movements & Handover
  getCurrentShift: () => request<CurrentShiftResponse>('/shifts/current'),

  openShift: (payload: OpenShiftPayload) =>
    request<ShiftDetail>('/shifts/open', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),

  createCashMovement: (payload: CreateCashMovementPayload) =>
    request<{ movement: CashMovementEntry; shift: ShiftDetail }>('/shifts/current/movements', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),

  closeShift: (payload: CloseShiftPayload) =>
    request<ShiftDetail>('/shifts/current/close', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),

  listShifts: (params?: ListShiftsParams) => {
    const qs = new URLSearchParams();
    if (params?.date) qs.set('date', params.date);
    if (params?.from_date) qs.set('from_date', params.from_date);
    if (params?.to_date) qs.set('to_date', params.to_date);
    if (params?.opened_by) qs.set('opened_by', params.opened_by);
    if (params?.status) qs.set('status', params.status);
    if (params?.page) qs.set('page', String(params.page));
    if (params?.page_size) qs.set('page_size', String(params.page_size));
    const suffix = qs.toString() ? `?${qs.toString()}` : '';
    return request<ShiftListResponse>(`/shifts${suffix}`);
  },

  getShift: (id: string) => request<ShiftDetail>(`/shifts/${encodeURIComponent(id)}`),

  // Phase 3: Suppliers, Purchase Orders & Payables
  listSuppliers: (params?: { search?: string; is_active?: 'true' | 'false' | '' }) => {
    const qs = new URLSearchParams();
    if (params?.search?.trim()) qs.set('search', params.search.trim());
    if (params?.is_active) qs.set('is_active', params.is_active);
    const suffix = qs.toString() ? `?${qs.toString()}` : '';
    return request<Supplier[]>(`/suppliers${suffix}`);
  },

  getSupplier: (id: string) => request<SupplierDetail>(`/suppliers/${encodeURIComponent(id)}`),

  createSupplier: (payload: SaveSupplierPayload) =>
    request<Supplier>('/suppliers', { method: 'POST', body: JSON.stringify(payload) }),

  updateSupplier: (id: string, payload: Partial<SaveSupplierPayload>) =>
    request<Supplier>(`/suppliers/${encodeURIComponent(id)}`, {
      method: 'PUT',
      body: JSON.stringify(payload),
    }),

  updateSupplierIngredients: (
    id: string,
    items: { ingredient_id: string; last_unit_price: number; lead_time_days: number; notes?: string }[],
  ) =>
    request<SupplierDetail>(`/suppliers/${encodeURIComponent(id)}/ingredients`, {
      method: 'PUT',
      body: JSON.stringify({ items }),
    }),

  getPayablesSummary: () => request<PayablesSummaryResponse>('/suppliers/payables-summary'),

  listPurchaseOrders: (params?: {
    supplier_id?: string;
    status?: PoStatus | '';
    payment_status?: PoPaymentStatus | '';
    overdue_only?: boolean;
    search?: string;
    page?: number;
    page_size?: number;
  }) => {
    const qs = new URLSearchParams();
    if (params?.supplier_id) qs.set('supplier_id', params.supplier_id);
    if (params?.status) qs.set('status', params.status);
    if (params?.payment_status) qs.set('payment_status', params.payment_status);
    if (params?.overdue_only) qs.set('overdue_only', 'true');
    if (params?.search?.trim()) qs.set('search', params.search.trim());
    if (params?.page) qs.set('page', String(params.page));
    if (params?.page_size) qs.set('page_size', String(params.page_size));
    const suffix = qs.toString() ? `?${qs.toString()}` : '';
    return request<PurchaseOrderListResponse>(`/purchase-orders${suffix}`);
  },

  getPurchaseOrder: (id: string) =>
    request<PurchaseOrderDetail>(`/purchase-orders/${encodeURIComponent(id)}`),

  createPurchaseOrder: (payload: CreatePurchaseOrderPayload) =>
    request<PurchaseOrderDetail>('/purchase-orders', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),

  receivePurchaseOrder: (
    id: string,
    payload?: {
      due_date?: string | null;
      notes?: string;
      initial_payment?: {
        amount: number;
        payment_method: PaymentMethod;
        fund_source: FundSource;
        reference_code?: string;
        note?: string;
      };
    },
  ) =>
    request<PurchaseOrderDetail>(`/purchase-orders/${encodeURIComponent(id)}/receive`, {
      method: 'POST',
      body: JSON.stringify(payload ?? {}),
    }),

  cancelPurchaseOrder: (id: string, reason = '') =>
    request<PurchaseOrderDetail>(`/purchase-orders/${encodeURIComponent(id)}/cancel`, {
      method: 'POST',
      body: JSON.stringify({ reason }),
    }),

  createSupplierPayment: (
    poId: string,
    payload: {
      amount: number;
      payment_method: PaymentMethod;
      fund_source: FundSource;
      reference_code?: string;
      note?: string;
    },
  ) =>
    request<PurchaseOrderDetail>(`/purchase-orders/${encodeURIComponent(poId)}/payments`, {
      method: 'POST',
      body: JSON.stringify(payload),
    }),

  // Phase 3: Ingredients, Waste, Stocktakes & Alerts
  listIngredients: (params?: {
    search?: string;
    category?: string;
    low_stock_only?: boolean;
    include_inactive?: boolean;
  }) => {
    const qs = new URLSearchParams();
    if (params?.search?.trim()) qs.set('search', params.search.trim());
    if (params?.category?.trim()) qs.set('category', params.category.trim());
    if (params?.low_stock_only) qs.set('low_stock_only', 'true');
    if (params?.include_inactive !== undefined) {
      qs.set('include_inactive', String(params.include_inactive));
    }
    const suffix = qs.toString() ? `?${qs.toString()}` : '';
    return request<Ingredient[]>(`/ingredients${suffix}`);
  },

  createIngredient: (payload: SaveIngredientPayload) =>
    request<Ingredient>('/ingredients', { method: 'POST', body: JSON.stringify(payload) }),

  updateIngredient: (id: string, payload: Partial<SaveIngredientPayload>) =>
    request<Ingredient>(`/ingredients/${encodeURIComponent(id)}`, {
      method: 'PUT',
      body: JSON.stringify(payload),
    }),

  createWaste: (payload: {
    ingredient_id: string;
    quantity: number;
    reason: string;
    waste_type?: string;
  }) =>
    request<{ transaction: unknown; ingredient: Ingredient }>('/inventory/waste', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),

  listInventoryTransactions: (params?: {
    ingredient_id?: string;
    tx_type?: InventoryTxType | '';
    from_date?: string;
    to_date?: string;
    page?: number;
    page_size?: number;
  }) => {
    const qs = new URLSearchParams();
    if (params?.ingredient_id) qs.set('ingredient_id', params.ingredient_id);
    if (params?.tx_type) qs.set('tx_type', params.tx_type);
    if (params?.from_date) qs.set('from_date', params.from_date);
    if (params?.to_date) qs.set('to_date', params.to_date);
    if (params?.page) qs.set('page', String(params.page));
    if (params?.page_size) qs.set('page_size', String(params.page_size));
    const suffix = qs.toString() ? `?${qs.toString()}` : '';
    return request<InventoryTransactionListResponse>(`/inventory/transactions${suffix}`);
  },

  getInventoryAlerts: () => request<InventoryAlertsResponse>('/inventory/alerts'),

  listStocktakes: () => request<StocktakeRow[]>('/stocktakes'),

  getStocktake: (id: string) => request<StocktakeDetail>(`/stocktakes/${encodeURIComponent(id)}`),

  createStocktake: (payload: {
    note?: string;
    items: { ingredient_id: string; actual_stock: number; note?: string }[];
  }) =>
    request<StocktakeDetail>('/stocktakes', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),

  // Phase 3: Recipes (BOM) & Cost Analysis
  getProductRecipes: (productId: string) =>
    request<ProductRecipesResponse>(`/products/${encodeURIComponent(productId)}/recipes`),

  updateProductRecipes: (
    productId: string,
    payload: {
      variant_id: string | null;
      lines: { ingredient_id: string; quantity_required: number; notes?: string }[];
    },
  ) =>
    request<ProductRecipesResponse>(`/products/${encodeURIComponent(productId)}/recipes`, {
      method: 'PUT',
      body: JSON.stringify(payload),
    }),

  getRecipesCostAnalysis: () => request<RecipesCostAnalysisResponse>('/recipes/cost-analysis'),

  // Phase 4: CRM, Loyalty & Promotions
  listCustomers: (params?: {
    search?: string;
    tier?: CustomerTier | '';
    is_active?: 'true' | 'false' | '';
    page?: number;
    page_size?: number;
  }) => {
    const qs = new URLSearchParams();
    if (params?.search?.trim()) qs.set('search', params.search.trim());
    if (params?.tier) qs.set('tier', params.tier);
    if (params?.is_active) qs.set('is_active', params.is_active);
    if (params?.page) qs.set('page', String(params.page));
    if (params?.page_size) qs.set('page_size', String(params.page_size));
    const suffix = qs.toString() ? `?${qs.toString()}` : '';
    return request<CustomerListResponse>(`/customers${suffix}`);
  },

  lookupCustomer: (phone: string) =>
    request<CustomerLookupResponse>(`/customers/lookup?phone=${encodeURIComponent(phone)}`),

  getCustomer: (id: string) => request<CustomerDetail>(`/customers/${encodeURIComponent(id)}`),

  createCustomer: (payload: SaveCustomerPayload) =>
    request<Customer>('/customers', { method: 'POST', body: JSON.stringify(payload) }),

  updateCustomer: (id: string, payload: Partial<SaveCustomerPayload>) =>
    request<Customer>(`/customers/${encodeURIComponent(id)}`, {
      method: 'PUT',
      body: JSON.stringify(payload),
    }),

  adjustCustomerPoints: (id: string, pointsDelta: number, note: string) =>
    request<{ customer: Customer; transaction: unknown }>(
      `/customers/${encodeURIComponent(id)}/adjust-points`,
      {
        method: 'POST',
        body: JSON.stringify({ points_delta: pointsDelta, note }),
      },
    ),

  listPromotions: (params?: {
    promo_type?: PromoType | '';
    active_only?: boolean;
    search?: string;
  }) => {
    const qs = new URLSearchParams();
    if (params?.promo_type) qs.set('promo_type', params.promo_type);
    if (params?.active_only) qs.set('active_only', 'true');
    if (params?.search?.trim()) qs.set('search', params.search.trim());
    const suffix = qs.toString() ? `?${qs.toString()}` : '';
    return request<Promotion[]>(`/promotions${suffix}`);
  },

  getPromotion: (id: string) => request<Promotion>(`/promotions/${encodeURIComponent(id)}`),

  createPromotion: (payload: SavePromotionPayload) =>
    request<Promotion>('/promotions', { method: 'POST', body: JSON.stringify(payload) }),

  updatePromotion: (id: string, payload: Partial<SavePromotionPayload>) =>
    request<Promotion>(`/promotions/${encodeURIComponent(id)}`, {
      method: 'PUT',
      body: JSON.stringify(payload),
    }),

  deletePromotion: (id: string) =>
    request<DeletePromotionResponse>(`/promotions/${encodeURIComponent(id)}`, {
      method: 'DELETE',
    }),

  evaluatePromotions: (payload: {
    items: { product_id: string; quantity: number }[];
    subtotal: number;
    code?: string;
    now_hhmm?: string;
  }) =>
    request<EvaluatePromotionsResponse>('/promotions/evaluate', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),

  // Phase 5: Finance (Fund Accounts, Ledger, Expenses, P&L & Break-even)
  listFundAccounts: () => request<FundAccount[]>('/finance/fund-accounts'),

  transferFunds: (payload: {
    from_account_id: string;
    to_account_id: string;
    amount: number;
    note?: string;
    tx_date?: string;
  }) =>
    request<{
      transfer_out: FinancialTransaction;
      transfer_in: FinancialTransaction;
      from_account: FundAccount;
      to_account: FundAccount;
    }>('/finance/fund-accounts/transfer', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),

  createManualTransaction: (payload: {
    fund_account_id: string;
    tx_type: 'manual_in' | 'manual_out';
    amount: number;
    note: string;
    tx_date?: string;
  }) =>
    request<FinancialTransaction>('/finance/transactions/manual', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),

  listFinancialTransactions: (params?: {
    fund_account_id?: string;
    tx_type?: FundTxType | '';
    category?: FundTxCategory | '';
    from?: string;
    to?: string;
    search?: string;
    page?: number;
    page_size?: number;
  }) => {
    const qs = new URLSearchParams();
    if (params?.fund_account_id) qs.set('fund_account_id', params.fund_account_id);
    if (params?.tx_type) qs.set('tx_type', params.tx_type);
    if (params?.category) qs.set('category', params.category);
    if (params?.from) qs.set('from', params.from);
    if (params?.to) qs.set('to', params.to);
    if (params?.search?.trim()) qs.set('search', params.search.trim());
    if (params?.page) qs.set('page', String(params.page));
    if (params?.page_size) qs.set('page_size', String(params.page_size));
    const suffix = qs.toString() ? `?${qs.toString()}` : '';
    return request<FinancialTransactionListResponse>(`/finance/transactions${suffix}`);
  },

  listExpenseCategories: () => request<ExpenseCategory[]>('/finance/expense-categories'),

  createExpenseCategory: (payload: {
    code: string;
    name: string;
    cost_type: CostType;
    sort_order?: number;
  }) =>
    request<ExpenseCategory>('/finance/expense-categories', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),

  listExpenses: (params?: {
    cost_type?: CostType | '';
    category_id?: string;
    from?: string;
    to?: string;
    search?: string;
    page?: number;
    page_size?: number;
  }) => {
    const qs = new URLSearchParams();
    if (params?.cost_type) qs.set('cost_type', params.cost_type);
    if (params?.category_id) qs.set('category_id', params.category_id);
    if (params?.from) qs.set('from', params.from);
    if (params?.to) qs.set('to', params.to);
    if (params?.search?.trim()) qs.set('search', params.search.trim());
    if (params?.page) qs.set('page', String(params.page));
    if (params?.page_size) qs.set('page_size', String(params.page_size));
    const suffix = qs.toString() ? `?${qs.toString()}` : '';
    return request<ExpenseListResponse>(`/finance/expenses${suffix}`);
  },

  createExpense: (payload: SaveExpensePayload) =>
    request<ExpenseRow>('/finance/expenses', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),

  updateExpense: (id: string, payload: Partial<SaveExpensePayload>) =>
    request<ExpenseRow>(`/finance/expenses/${encodeURIComponent(id)}`, {
      method: 'PUT',
      body: JSON.stringify(payload),
    }),

  deleteExpense: (id: string) =>
    request<ExpenseRow>(`/finance/expenses/${encodeURIComponent(id)}`, {
      method: 'DELETE',
    }),

  getPnl: (params?: { from?: string; to?: string }) => {
    const qs = new URLSearchParams();
    if (params?.from) qs.set('from', params.from);
    if (params?.to) qs.set('to', params.to);
    const suffix = qs.toString() ? `?${qs.toString()}` : '';
    return request<PnlStatementResponse>(`/finance/pnl${suffix}`);
  },

  // Phase 5: Reports & CSV Export
  getMenuEngineering: (params?: { from?: string; to?: string }) => {
    const qs = new URLSearchParams();
    if (params?.from) qs.set('from', params.from);
    if (params?.to) qs.set('to', params.to);
    const suffix = qs.toString() ? `?${qs.toString()}` : '';
    return request<MenuEngineeringResponse>(`/reports/menu-engineering${suffix}`);
  },

  getHourlySales: (params?: { from?: string; to?: string }) => {
    const qs = new URLSearchParams();
    if (params?.from) qs.set('from', params.from);
    if (params?.to) qs.set('to', params.to);
    const suffix = qs.toString() ? `?${qs.toString()}` : '';
    return request<HourlySalesResponse>(`/reports/hourly-sales${suffix}`);
  },

  getStaffPerformance: (params?: { from?: string; to?: string }) => {
    const qs = new URLSearchParams();
    if (params?.from) qs.set('from', params.from);
    if (params?.to) qs.set('to', params.to);
    const suffix = qs.toString() ? `?${qs.toString()}` : '';
    return request<StaffPerformanceResponse>(`/reports/staff-performance${suffix}`);
  },

  downloadReportCsv: async (
    report: ExportCsvReportType,
    from?: string,
    to?: string,
  ): Promise<void> => {
    const qs = new URLSearchParams({ report });
    if (from) qs.set('from', from);
    if (to) qs.set('to', to);
    const token = getStoredToken();
    const res = await fetch(`${API_BASE}/reports/export.csv?${qs.toString()}`, {
      headers: token ? { Authorization: `Bearer ${token}` } : {},
    });
    if (!res.ok) {
      let message = `Xuất CSV thất bại (${res.status})`;
      try {
        const body = (await res.json()) as { error?: string };
        if (body.error) message = body.error;
      } catch {
        // ignore parse error
      }
      throw new ApiError(res.status, message);
    }
    const blob = await res.blob();
    const cd = res.headers.get('Content-Disposition') || '';
    const match = cd.match(/filename="([^"]+)"/);
    const filename = match ? match[1] : `cafe-${report}.csv`;
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    a.download = filename;
    document.body.appendChild(a);
    a.click();
    a.remove();
    URL.revokeObjectURL(url);
  },

  // Phase 5: HR, Schedules, Attendance & Payroll
  listStaffProfiles: () => request<StaffProfileView[]>('/hr/staff-profiles'),

  upsertStaffProfile: (
    userId: string,
    payload: {
      employment_type: EmploymentType;
      hourly_rate: number;
      monthly_salary: number;
      monthly_allowance: number;
      standard_hours_per_month: number;
      bank_info?: string;
      notes?: string;
    },
  ) =>
    request<StaffProfileView>(`/hr/staff-profiles/${encodeURIComponent(userId)}`, {
      method: 'PUT',
      body: JSON.stringify(payload),
    }),

  listSchedules: (params?: { from?: string; to?: string; user_id?: string }) => {
    const qs = new URLSearchParams();
    if (params?.from) qs.set('from', params.from);
    if (params?.to) qs.set('to', params.to);
    if (params?.user_id) qs.set('user_id', params.user_id);
    const suffix = qs.toString() ? `?${qs.toString()}` : '';
    return request<WorkScheduleRow[]>(`/hr/schedules${suffix}`);
  },

  createSchedule: (payload: {
    user_id: string;
    work_date: string;
    shift_name: WorkShiftName;
    start_time: string;
    end_time: string;
    note?: string;
  }) =>
    request<WorkScheduleRow>('/hr/schedules', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),

  deleteSchedule: (id: string) =>
    request<void>(`/hr/schedules/${encodeURIComponent(id)}`, { method: 'DELETE' }),

  clockIn: (payload: { pin?: string; note?: string }) =>
    request<AttendanceRow>(
      '/hr/attendance/clock-in',
      { method: 'POST', body: JSON.stringify(payload) },
      { skipAuthHandler: true },
    ),

  clockOut: (payload: { pin?: string; note?: string }) =>
    request<AttendanceRow>(
      '/hr/attendance/clock-out',
      { method: 'POST', body: JSON.stringify(payload) },
      { skipAuthHandler: true },
    ),

  listAttendance: (params?: { from?: string; to?: string; user_id?: string }) => {
    const qs = new URLSearchParams();
    if (params?.from) qs.set('from', params.from);
    if (params?.to) qs.set('to', params.to);
    if (params?.user_id) qs.set('user_id', params.user_id);
    const suffix = qs.toString() ? `?${qs.toString()}` : '';
    return request<AttendanceRow[]>(`/hr/attendance${suffix}`);
  },

  getPayrollSummary: (params?: { from?: string; to?: string }) => {
    const qs = new URLSearchParams();
    if (params?.from) qs.set('from', params.from);
    if (params?.to) qs.set('to', params.to);
    const suffix = qs.toString() ? `?${qs.toString()}` : '';
    return request<PayrollSummaryResponse>(`/hr/payroll-summary${suffix}`);
  },

  // Phase 6: QR Order (Public Guest + Staff Queue)
  getPublicQrMenu: (qrToken: string) =>
    publicRequest<PublicQrMenuResponse>(`/public/qr/${encodeURIComponent(qrToken)}/menu`),

  submitPublicQrOrder: (
    qrToken: string,
    payload: {
      customer_name?: string;
      customer_phone?: string;
      notes?: string;
      items: OrderItemInput[];
    },
  ) =>
    publicRequest<QrOrderRequestView>(`/public/qr/${encodeURIComponent(qrToken)}/orders`, {
      method: 'POST',
      body: JSON.stringify(payload),
    }),

  getPublicQrRequestStatus: (qrToken: string, requestId: string) =>
    publicRequest<PublicQrOrderStatusResponse>(
      `/public/qr/${encodeURIComponent(qrToken)}/requests/${encodeURIComponent(requestId)}`,
    ),

  rotateTableQrToken: (tableId: string) =>
    request<CafeTable>(`/tables/${encodeURIComponent(tableId)}/qr-token/rotate`, {
      method: 'POST',
    }),

  listQrOrders: (status?: QrOrderStatus) => {
    const suffix = status ? `?status=${encodeURIComponent(status)}` : '';
    return request<QrOrderRequestView[]>(`/qr-orders${suffix}`);
  },

  approveQrOrder: (id: string) =>
    request<ApproveQrOrderResponse>(`/qr-orders/${encodeURIComponent(id)}/approve`, {
      method: 'POST',
    }),

  rejectQrOrder: (id: string, reason: string) =>
    request<QrOrderRequestView>(`/qr-orders/${encodeURIComponent(id)}/reject`, {
      method: 'POST',
      body: JSON.stringify({ reason }),
    }),

  // Phase 6: System Info & Database Backups (Admin ONLY)
  getSystemInfo: () => request<SystemInfoResponse>('/system/info'),

  listBackups: () => request<BackupRecordView[]>('/system/backups'),

  createBackup: (note?: string) =>
    request<BackupRecordView>('/system/backups', {
      method: 'POST',
      body: JSON.stringify({ note: note ?? '' }),
    }),

  verifyBackup: (id: string) =>
    request<BackupVerifyResponse>(`/system/backups/${encodeURIComponent(id)}/verify`, {
      method: 'POST',
    }),

  downloadBackup: async (id: string, fallbackFilename: string): Promise<void> => {
    const token = getStoredToken();
    const res = await fetch(`${API_BASE}/system/backups/${encodeURIComponent(id)}/download`, {
      headers: token ? { Authorization: `Bearer ${token}` } : {},
    });
    if (!res.ok) {
      let message = `Tải bản sao lưu thất bại (${res.status})`;
      try {
        const body = (await res.json()) as { error?: string };
        if (body.error) message = body.error;
      } catch {
        // ignore parse error
      }
      throw new ApiError(res.status, message);
    }
    const blob = await res.blob();
    const cd = res.headers.get('Content-Disposition') || '';
    const match = cd.match(/filename="([^"]+)"/);
    const filename = match ? match[1] : fallbackFilename;
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    a.download = filename;
    document.body.appendChild(a);
    a.click();
    a.remove();
    URL.revokeObjectURL(url);
  },

  deleteBackup: (id: string) =>
    request<void>(`/system/backups/${encodeURIComponent(id)}`, {
      method: 'DELETE',
    }),
};
