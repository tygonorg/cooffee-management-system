pub mod audit;
pub mod common;
pub mod crm;
pub mod finance;
pub mod hr;
pub mod inventory;
pub mod kds;
pub mod menu;
pub mod order;
pub mod qr_order;
pub mod reports;
pub mod settings;
pub mod shift;
pub mod system;
pub mod table;
pub mod user;

pub use audit::{AuditLogEntry, AuditLogListResponse, AuditLogQuery, NewAuditLog};
pub use common::{HealthResponse, OverviewResponse};
pub use finance::{
    CreateExpenseCategoryRequest, CreateExpenseRequest, ExpenseCategory, ExpenseListResponse,
    ExpenseRow, FinancialTransactionListResponse, FinancialTransactionRow, FundAccount,
    ListExpensesQuery, ListFinancialTransactionsQuery, ManualTransactionRequest, PnlDailyPoint,
    PnlExpenseBreakdownItem, PnlStatementResponse, TransferFundRequest, TransferFundResponse,
    UpdateExpenseRequest, allocate_expense_to_range, fund_source_to_account_code,
    payment_method_to_fund_info, validate_cost_type,
    validate_expense_recurrence, validate_fund_category, validate_fund_tx_type,
    validate_manual_tx_type,
};
pub use hr::{
    AttendanceRow, ClockInRequest, ClockOutRequest, CreateWorkScheduleRequest,
    ListAttendanceQuery, ListSchedulesQuery, PayrollSummaryItem, PayrollSummaryQuery,
    PayrollSummaryResponse, StaffProfileView, UpsertStaffProfileRequest, WorkScheduleRow,
    compute_estimated_wage, validate_employment_type, validate_shift_name,
};
pub use reports::{
    ExportCsvQuery, HourlySalesPoint, HourlySalesResponse, MenuEngineeringItem,
    MenuEngineeringResponse, ReportRangeQuery, StaffPerformanceItem, StaffPerformanceResponse,
    csv_row,
};
pub use crm::{
    AdjustPointsRequest, AdjustPointsResponse, ComboItemRequirement, ComboItemView,
    CreateCustomerRequest, CreatePromotionRequest, Customer, CustomerDetail, CustomerListResponse,
    CustomerLookupResponse, CustomerRecentOrder, CustomerSummaryStats, DeletePromotionResponse,
    EvaluatePromotionsRequest, EvaluatePromotionsResponse, EvaluatedPromotion, FavoriteProductItem,
    ListCustomersQuery, ListPromotionsQuery, LookupCustomerQuery, LoyaltyTransactionEntry,
    PromotionRow, PromotionView, UpdateCustomerRequest, UpdatePromotionRequest,
    compute_promotion_discount, derive_customer_tier, is_within_happy_hour, normalize_phone,
    parse_combo_items_json, validate_birthday, validate_customer_tier, validate_hhmm,
    validate_phone, validate_promo_discount_type, validate_promo_type,
};
pub use inventory::{
    CancelPurchaseOrderRequest, CreateIngredientRequest, CreatePurchaseOrderRequest,
    CreateStocktakeRequest, CreateSupplierPaymentRequest, CreateSupplierRequest,
    CreateWasteRequest, CreateWasteResponse, ExpiringBatchItem, HIGH_FOOD_COST_THRESHOLD_PERCENT,
    IngredientRow, IngredientView, InventoryAlertsResponse, InventoryTransactionListResponse,
    InventoryTransactionRow, ListIngredientsQuery, ListInventoryTransactionsQuery,
    ListPurchaseOrdersQuery, ListSuppliersQuery, MenuCostAnalysisItem, PayablesSummaryResponse,
    ProductRecipesResponse, PurchaseOrderDetail, PurchaseOrderItemRow, PurchaseOrderListItem,
    PurchaseOrderListResponse, PurchaseOrderRow, ReceivePurchaseOrderRequest, RecipeGroupView,
    RecipeLineInput, RecipeLineRow, RecipeLineView, RecipesCostAnalysisResponse, StocktakeDetail,
    StocktakeItemRow, StocktakeRow, Supplier, SupplierDetail, SupplierIngredientInput,
    SupplierIngredientRow, SupplierPayableItem, SupplierPaymentRow, TheoreticalVsActualSummary,
    UpdateIngredientRequest, UpdateProductRecipesRequest, UpdateSupplierIngredientsRequest,
    UpdateSupplierRequest, compute_food_cost_metrics, compute_wac, round_pct_1dp, round_qty_3dp,
    round_wac_4dp, validate_fund_source, validate_inv_tx_type, validate_po_payment_status,
    validate_po_status,
};
pub use kds::{
    KdsOrderCard, KdsOrderHeaderRow, KdsOrderItem, KdsOrderItemRow, KdsQueueQuery,
    KdsStreamQuery, UpdateKitchenStatusRequest, derive_overall_kitchen_status,
    validate_kitchen_status,
};
pub use menu::{
    Category, CreateCategoryRequest, CreateModifierGroupRequest, CreateProductRequest,
    ListProductsQuery, ModifierGroupDetail, ModifierGroupRow, ModifierOption,
    ModifierOptionInput, PosMenuResponse, ProductDetail, ProductModifierGroupLink, ProductRow,
    ProductVariant, ProductVariantInput, UpdateCategoryRequest, UpdateModifierGroupRequest,
    UpdateProductRequest, UpdateProductStatusRequest, validate_product_status,
    validate_selection_type,
};
pub use order::{
    AddOrderItemsRequest, CancelOrderRequest, CashLedgerEntry, CashLedgerQuery,
    CashLedgerResponse, CreateOrderRequest, DailyRevenuePoint, ListOrdersQuery, OrderDetail,
    OrderItemDetail, OrderItemInput, OrderItemModifier, OrderItemRow, OrderListItem,
    OrderListResponse, OrderRow, PayOrderRequest, PaymentInput, PaymentMethodBreakdown,
    PaymentRecord, RefundOrderRequest, SalesSummaryResponse, SplitOrderResponse,
    TableMergeResponse, TableTransferResponse, TopProductSummary, UpdateOrderItemRequest,
    UpdateOrderRequest, VALID_LEDGER_ENTRY_TYPES, compute_order_totals,
    compute_order_totals_with_crm, validate_channel, validate_discount, validate_order_status,
    validate_payment_method,
};
pub use settings::{StoreSettings, UpdateStoreSettingsRequest, VALID_PAPER_WIDTHS};
pub use shift::{
    CashMovementEntry, CloseShiftRequest, CreateCashMovementRequest, CreateCashMovementResponse,
    CurrentShiftResponse, ListShiftsQuery, OpenShiftRequest, ShiftDetail, ShiftListResponse,
    ShiftRow, parse_and_total_denominations, validate_movement_type, validate_shift_status,
};
pub use qr_order::{
    ApproveQrOrderResponse, ListQrOrdersQuery, PublicCategoryInfo, PublicModifierGroupInfo,
    PublicModifierOptionInfo, PublicProductInfo, PublicQrMenuResponse,
    PublicQrOrderStatusResponse, PublicStoreInfo, PublicTableInfo, PublicVariantInfo,
    QrOrderItemSnapshot, QrOrderModifierSnapshot, QrOrderRequestRow, QrOrderRequestView,
    RejectQrOrderRequest, SubmitPublicQrOrderRequest, generate_qr_token,
    validate_qr_request_status,
};
pub use system::{
    BackupRecordRow, BackupRecordView, BackupVerifyResponse, CreateBackupRequest,
    SystemInfoResponse,
};
pub use table::{
    CafeTableRow, CafeTableWithOrder, CreateTableRequest, CreateZoneRequest, ListTablesQuery,
    MergeTablesRequest, SplitOrderRequest, TransferTableRequest,
    UpdateTableRequest, UpdateZoneRequest, Zone, validate_table_status,
};
pub use user::{
    AuthResponse, CreateUserRequest, ListUsersQuery, LoginRequest, PinLoginRequest,
    ResetPasswordRequest, ResetPinRequest, UpdateUserRequest, UpdateUserStatusRequest,
    UserPublic, UserRecord, UserRole,
};
