use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;

use crate::error::{AppError, AppResult};

pub const VALID_PO_STATUSES: [&str; 3] = ["draft", "received", "cancelled"];
pub const VALID_PO_PAYMENT_STATUSES: [&str; 3] = ["unpaid", "partial", "paid"];
pub const VALID_FUND_SOURCES: [&str; 3] = ["cash_drawer", "main_cash", "bank_account"];
pub const VALID_INV_TX_TYPES: [&str; 6] = [
    "purchase_in",
    "sale_deduct",
    "refund_restore",
    "waste_out",
    "stocktake_adjust",
    "manual_adjust",
];
pub const HIGH_FOOD_COST_THRESHOLD_PERCENT: f64 = 35.0;

pub fn validate_po_status(status: &str) -> AppResult<String> {
    let n = status.trim().to_lowercase();
    if VALID_PO_STATUSES.contains(&n.as_str()) {
        Ok(n)
    } else {
        Err(AppError::BadRequest(
            "Trạng thái phiếu nhập không hợp lệ. Chỉ chấp nhận: draft, received, cancelled."
                .to_string(),
        ))
    }
}

pub fn validate_po_payment_status(status: &str) -> AppResult<String> {
    let n = status.trim().to_lowercase();
    if VALID_PO_PAYMENT_STATUSES.contains(&n.as_str()) {
        Ok(n)
    } else {
        Err(AppError::BadRequest(
            "Trạng thái thanh toán không hợp lệ. Chỉ chấp nhận: unpaid, partial, paid.".to_string(),
        ))
    }
}

pub fn validate_fund_source(source: &str) -> AppResult<String> {
    let n = source.trim().to_lowercase();
    if VALID_FUND_SOURCES.contains(&n.as_str()) {
        Ok(n)
    } else {
        Err(AppError::BadRequest(
            "Nguồn quỹ chi không hợp lệ. Chỉ chấp nhận: cash_drawer, main_cash, bank_account."
                .to_string(),
        ))
    }
}

pub fn validate_inv_tx_type(tx_type: &str) -> AppResult<String> {
    let n = tx_type.trim().to_lowercase();
    if VALID_INV_TX_TYPES.contains(&n.as_str()) {
        Ok(n)
    } else {
        Err(AppError::BadRequest(
            "Loại giao dịch kho không hợp lệ.".to_string(),
        ))
    }
}

/// Computes the Weighted Average Cost (VNĐ per base unit) when receiving stock.
/// If `old_stock <= 0`, resets WAC directly to `incoming_unit_cost`.
pub fn compute_wac(old_stock: f64, old_wac: f64, incoming_base_qty: f64, incoming_unit_cost: f64) -> f64 {
    if incoming_base_qty <= 0.0 {
        return old_wac.max(0.0);
    }
    if old_stock <= 0.0 {
        return incoming_unit_cost.max(0.0);
    }
    let total_qty = old_stock + incoming_base_qty;
    if total_qty <= 0.0 {
        return incoming_unit_cost.max(0.0);
    }
    let new_wac = (old_stock * old_wac + incoming_base_qty * incoming_unit_cost) / total_qty;
    // Keep up to 4 decimals to prevent tiny floating-point noise while preserving precision for cheap items.
    (new_wac * 10_000.0).round() / 10_000.0
}

pub fn round_pct_1dp(value: f64) -> f64 {
    (value * 10.0).round() / 10.0
}

pub fn round_qty_3dp(value: f64) -> f64 {
    (value * 1_000.0).round() / 1_000.0
}

pub fn round_wac_4dp(value: f64) -> f64 {
    (value * 10_000.0).round() / 10_000.0
}

pub fn compute_food_cost_metrics(estimated_cogs: i64, selling_price: i64) -> (i64, f64, bool) {
    let gross_profit = selling_price.saturating_sub(estimated_cogs);
    let food_cost_percent = if selling_price > 0 {
        round_pct_1dp((estimated_cogs as f64 / selling_price as f64) * 100.0)
    } else {
        0.0
    };
    let high_cost_warning = selling_price > 0 && food_cost_percent > HIGH_FOOD_COST_THRESHOLD_PERCENT;
    (gross_profit, food_cost_percent, high_cost_warning)
}

// ---------------------------------------------------------------------
// Suppliers & Supplier Ingredients
// ---------------------------------------------------------------------
#[derive(Debug, Clone, Serialize, FromRow)]
pub struct Supplier {
    pub id: String,
    pub code: String,
    pub name: String,
    pub contact_name: String,
    pub phone: String,
    pub email: String,
    pub address: String,
    pub bank_bin: String,
    pub bank_account_no: String,
    pub bank_account_name: String,
    pub payment_term_days: i32,
    pub notes: String,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct SupplierIngredientRow {
    pub supplier_id: String,
    pub ingredient_id: String,
    pub ingredient_sku: String,
    pub ingredient_name: String,
    pub purchase_unit: String,
    pub base_unit: String,
    pub conversion_factor: f64,
    pub last_unit_price: i64,
    pub lead_time_days: i32,
    pub notes: String,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SupplierDetail {
    #[serde(flatten)]
    pub supplier: Supplier,
    pub ingredients: Vec<SupplierIngredientRow>,
    pub total_orders_count: i64,
    pub unpaid_po_count: i64,
    pub overdue_po_count: i64,
    pub total_purchased_amount: i64,
    pub total_paid_amount: i64,
    pub outstanding_balance: i64,
}

#[derive(Debug, Deserialize, Default)]
pub struct ListSuppliersQuery {
    pub search: Option<String>,
    pub is_active: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct CreateSupplierRequest {
    pub code: String,
    pub name: String,
    #[serde(default)]
    pub contact_name: String,
    #[serde(default)]
    pub phone: String,
    #[serde(default)]
    pub email: String,
    #[serde(default)]
    pub address: String,
    #[serde(default)]
    pub bank_bin: String,
    #[serde(default)]
    pub bank_account_no: String,
    #[serde(default)]
    pub bank_account_name: String,
    #[serde(default)]
    pub payment_term_days: i32,
    #[serde(default)]
    pub notes: String,
    #[serde(default = "default_true")]
    pub is_active: bool,
}

#[derive(Debug, Deserialize)]
pub struct UpdateSupplierRequest {
    pub code: Option<String>,
    pub name: Option<String>,
    pub contact_name: Option<String>,
    pub phone: Option<String>,
    pub email: Option<String>,
    pub address: Option<String>,
    pub bank_bin: Option<String>,
    pub bank_account_no: Option<String>,
    pub bank_account_name: Option<String>,
    pub payment_term_days: Option<i32>,
    pub notes: Option<String>,
    pub is_active: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct SupplierIngredientInput {
    pub ingredient_id: String,
    pub last_unit_price: i64,
    #[serde(default = "default_one_i32")]
    pub lead_time_days: i32,
    #[serde(default)]
    pub notes: String,
}

#[derive(Debug, Deserialize)]
pub struct UpdateSupplierIngredientsRequest {
    pub items: Vec<SupplierIngredientInput>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SupplierPayableItem {
    pub supplier_id: String,
    pub supplier_code: String,
    pub supplier_name: String,
    pub bank_bin: String,
    pub bank_account_no: String,
    pub bank_account_name: String,
    pub payment_term_days: i32,
    pub total_po_count: i64,
    pub unpaid_po_count: i64,
    pub overdue_po_count: i64,
    pub total_amount: i64,
    pub paid_amount: i64,
    pub outstanding_balance: i64,
    pub overdue_amount: i64,
    pub earliest_due_date: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct PayablesSummaryResponse {
    pub today: String,
    pub total_outstanding: i64,
    pub total_overdue: i64,
    pub total_unpaid_po_count: i64,
    pub total_overdue_po_count: i64,
    pub suppliers: Vec<SupplierPayableItem>,
}

// ---------------------------------------------------------------------
// Ingredients
// ---------------------------------------------------------------------
#[derive(Debug, Clone, Serialize, FromRow)]
pub struct IngredientRow {
    pub id: String,
    pub sku: String,
    pub name: String,
    pub category: String,
    pub base_unit: String,
    pub purchase_unit: String,
    pub conversion_factor: f64,
    pub current_stock: f64,
    pub min_stock: f64,
    pub weighted_avg_cost: f64,
    pub last_purchase_price: i64,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct IngredientView {
    #[serde(flatten)]
    pub ingredient: IngredientRow,
    pub is_low_stock: bool,
    pub is_negative_stock: bool,
    pub stock_in_purchase_unit: f64,
    pub stock_value: i64,
}

impl IngredientView {
    pub fn from_row(row: IngredientRow) -> Self {
        let is_negative_stock = row.current_stock < 0.0;
        let is_low_stock = row.current_stock <= row.min_stock;
        let stock_in_purchase_unit = if row.conversion_factor > 0.0 {
            round_qty_3dp(row.current_stock / row.conversion_factor)
        } else {
            0.0
        };
        let stock_value = (row.current_stock * row.weighted_avg_cost).round() as i64;
        Self {
            ingredient: row,
            is_low_stock,
            is_negative_stock,
            stock_in_purchase_unit,
            stock_value,
        }
    }
}

#[derive(Debug, Deserialize, Default)]
pub struct ListIngredientsQuery {
    pub search: Option<String>,
    pub category: Option<String>,
    pub low_stock_only: Option<String>,
    pub include_inactive: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct CreateIngredientRequest {
    pub sku: String,
    pub name: String,
    #[serde(default)]
    pub category: String,
    pub base_unit: String,
    pub purchase_unit: String,
    pub conversion_factor: f64,
    #[serde(default)]
    pub current_stock: f64,
    #[serde(default)]
    pub min_stock: f64,
    #[serde(default)]
    pub weighted_avg_cost: f64,
    #[serde(default)]
    pub last_purchase_price: i64,
    #[serde(default = "default_true")]
    pub is_active: bool,
}

#[derive(Debug, Deserialize)]
pub struct UpdateIngredientRequest {
    pub sku: Option<String>,
    pub name: Option<String>,
    pub category: Option<String>,
    pub base_unit: Option<String>,
    pub purchase_unit: Option<String>,
    pub conversion_factor: Option<f64>,
    pub min_stock: Option<f64>,
    pub last_purchase_price: Option<i64>,
    pub is_active: Option<bool>,
}

// ---------------------------------------------------------------------
// Purchase Orders & Supplier Payments
// ---------------------------------------------------------------------
#[derive(Debug, Clone, Serialize, FromRow)]
pub struct PurchaseOrderRow {
    pub id: String,
    pub po_number: String,
    pub supplier_id: String,
    pub supplier_code: String,
    pub supplier_name: String,
    pub supplier_bank_bin: String,
    pub supplier_bank_account_no: String,
    pub supplier_bank_account_name: String,
    pub status: String,
    pub payment_status: String,
    pub subtotal: i64,
    pub discount_amount: i64,
    pub vat_amount: i64,
    pub total_amount: i64,
    pub paid_amount: i64,
    pub due_date: Option<String>,
    pub received_at: Option<DateTime<Utc>>,
    pub notes: String,
    pub created_by: Option<String>,
    pub created_by_name: Option<String>,
    pub received_by: Option<String>,
    pub received_by_name: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct PurchaseOrderItemRow {
    pub id: String,
    pub purchase_order_id: String,
    pub ingredient_id: String,
    pub ingredient_sku: String,
    pub ingredient_name: String,
    pub purchase_unit: String,
    pub base_unit: String,
    pub quantity_in_purchase_unit: f64,
    pub conversion_factor_snapshot: f64,
    pub base_quantity: f64,
    pub unit_price: i64,
    pub line_total: i64,
    pub batch_number: String,
    pub expiry_date: Option<String>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct SupplierPaymentRow {
    pub id: String,
    pub purchase_order_id: String,
    pub supplier_id: String,
    pub amount: i64,
    pub payment_method: String,
    pub fund_source: String,
    pub reference_code: String,
    pub note: String,
    pub paid_by: Option<String>,
    pub paid_by_name: Option<String>,
    pub paid_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PurchaseOrderDetail {
    #[serde(flatten)]
    pub po: PurchaseOrderRow,
    pub remaining_amount: i64,
    pub is_overdue: bool,
    pub items: Vec<PurchaseOrderItemRow>,
    pub payments: Vec<SupplierPaymentRow>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PurchaseOrderListItem {
    #[serde(flatten)]
    pub po: PurchaseOrderRow,
    pub remaining_amount: i64,
    pub is_overdue: bool,
    pub item_count: i64,
}

#[derive(Debug, Serialize)]
pub struct PurchaseOrderListResponse {
    pub items: Vec<PurchaseOrderListItem>,
    pub total: i64,
    pub page: i64,
    pub page_size: i64,
    pub total_pages: i64,
}

#[derive(Debug, Deserialize, Default)]
pub struct ListPurchaseOrdersQuery {
    pub supplier_id: Option<String>,
    pub status: Option<String>,
    pub payment_status: Option<String>,
    pub overdue_only: Option<String>,
    pub search: Option<String>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct PurchaseOrderItemInput {
    pub ingredient_id: String,
    pub quantity_in_purchase_unit: f64,
    pub unit_price: i64,
    #[serde(default)]
    pub batch_number: String,
    pub expiry_date: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct CreatePurchaseOrderRequest {
    pub supplier_id: String,
    #[serde(default)]
    pub discount_amount: i64,
    #[serde(default)]
    pub vat_amount: i64,
    pub due_date: Option<String>,
    #[serde(default)]
    pub notes: String,
    pub items: Vec<PurchaseOrderItemInput>,
}

#[derive(Debug, Deserialize)]
pub struct InitialSupplierPaymentInput {
    pub amount: i64,
    pub payment_method: String,
    pub fund_source: String,
    #[serde(default)]
    pub reference_code: String,
    #[serde(default)]
    pub note: String,
}

#[derive(Debug, Deserialize, Default)]
pub struct ReceivePurchaseOrderRequest {
    pub due_date: Option<String>,
    pub notes: Option<String>,
    pub initial_payment: Option<InitialSupplierPaymentInput>,
}

#[derive(Debug, Deserialize, Default)]
pub struct CancelPurchaseOrderRequest {
    #[serde(default)]
    pub reason: String,
}

#[derive(Debug, Deserialize)]
pub struct CreateSupplierPaymentRequest {
    pub amount: i64,
    pub payment_method: String,
    pub fund_source: String,
    #[serde(default)]
    pub reference_code: String,
    #[serde(default)]
    pub note: String,
}

// ---------------------------------------------------------------------
// Inventory Transactions, Waste & Alerts
// ---------------------------------------------------------------------
#[derive(Debug, Clone, Serialize, FromRow)]
pub struct InventoryTransactionRow {
    pub id: String,
    pub ingredient_id: String,
    pub ingredient_sku: String,
    pub ingredient_name: String,
    pub base_unit: String,
    pub tx_type: String,
    pub quantity_delta: f64,
    pub stock_after: f64,
    pub unit_cost_at_tx: f64,
    pub total_cost: i64,
    pub reference_type: String,
    pub reference_id: Option<String>,
    pub note: String,
    pub created_by: Option<String>,
    pub created_by_name: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, Default)]
pub struct ListInventoryTransactionsQuery {
    pub ingredient_id: Option<String>,
    pub tx_type: Option<String>,
    pub from_date: Option<String>,
    pub to_date: Option<String>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct InventoryTransactionListResponse {
    pub items: Vec<InventoryTransactionRow>,
    pub total: i64,
    pub page: i64,
    pub page_size: i64,
    pub total_pages: i64,
}

#[derive(Debug, Deserialize)]
pub struct CreateWasteRequest {
    pub ingredient_id: String,
    pub quantity: f64,
    pub reason: String,
    #[serde(default)]
    pub waste_type: String,
}

#[derive(Debug, Serialize)]
pub struct CreateWasteResponse {
    pub transaction: InventoryTransactionRow,
    pub ingredient: IngredientView,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct ExpiringBatchItem {
    pub po_item_id: String,
    pub purchase_order_id: String,
    pub po_number: String,
    pub ingredient_id: String,
    pub ingredient_sku: String,
    pub ingredient_name: String,
    pub batch_number: String,
    pub expiry_date: String,
    pub base_quantity: f64,
    pub base_unit: String,
    pub days_remaining: i64,
}

#[derive(Debug, Serialize)]
pub struct InventoryAlertsResponse {
    pub today: String,
    pub low_stock_count: i64,
    pub negative_stock_count: i64,
    pub expiring_count: i64,
    pub low_stock_items: Vec<IngredientView>,
    pub expiring_batches: Vec<ExpiringBatchItem>,
}

// ---------------------------------------------------------------------
// Stocktakes
// ---------------------------------------------------------------------
#[derive(Debug, Clone, Serialize, FromRow)]
pub struct StocktakeRow {
    pub id: String,
    pub stocktake_code: String,
    pub status: String,
    pub note: String,
    pub total_variance_value: i64,
    pub created_by: Option<String>,
    pub created_by_name: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct StocktakeItemRow {
    pub id: String,
    pub stocktake_id: String,
    pub ingredient_id: String,
    pub ingredient_sku: String,
    pub ingredient_name: String,
    pub base_unit: String,
    pub theoretical_stock: f64,
    pub actual_stock: f64,
    pub variance_qty: f64,
    pub unit_cost_snapshot: f64,
    pub variance_value: i64,
    pub note: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct StocktakeDetail {
    #[serde(flatten)]
    pub stocktake: StocktakeRow,
    pub items: Vec<StocktakeItemRow>,
}

#[derive(Debug, Deserialize)]
pub struct StocktakeItemInput {
    pub ingredient_id: String,
    pub actual_stock: f64,
    #[serde(default)]
    pub note: String,
}

#[derive(Debug, Deserialize)]
pub struct CreateStocktakeRequest {
    #[serde(default)]
    pub note: String,
    pub items: Vec<StocktakeItemInput>,
}

// ---------------------------------------------------------------------
// Recipes (BOM) & Cost Analysis
// ---------------------------------------------------------------------
#[derive(Debug, Clone, Serialize, FromRow)]
pub struct RecipeLineRow {
    pub id: String,
    pub product_id: String,
    pub variant_id: Option<String>,
    pub ingredient_id: String,
    pub ingredient_sku: String,
    pub ingredient_name: String,
    pub base_unit: String,
    pub weighted_avg_cost: f64,
    pub current_stock: f64,
    pub quantity_required: f64,
    pub notes: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct RecipeLineView {
    pub id: String,
    pub ingredient_id: String,
    pub ingredient_sku: String,
    pub ingredient_name: String,
    pub base_unit: String,
    pub weighted_avg_cost: f64,
    pub current_stock: f64,
    pub quantity_required: f64,
    pub line_cost: i64,
    pub notes: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct RecipeGroupView {
    pub variant_id: Option<String>,
    pub variant_name: String,
    pub uses_fallback: bool,
    pub selling_price: i64,
    pub estimated_cogs: i64,
    pub gross_profit: i64,
    pub food_cost_percent: f64,
    pub high_cost_warning: bool,
    pub lines: Vec<RecipeLineView>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProductRecipesResponse {
    pub product_id: String,
    pub product_sku: String,
    pub product_name: String,
    pub category_name: String,
    pub base_price: i64,
    pub threshold_percent: f64,
    pub default_recipe: RecipeGroupView,
    pub variant_recipes: Vec<RecipeGroupView>,
}

#[derive(Debug, Deserialize)]
pub struct RecipeLineInput {
    pub ingredient_id: String,
    pub quantity_required: f64,
    #[serde(default)]
    pub notes: String,
}

#[derive(Debug, Deserialize)]
pub struct UpdateProductRecipesRequest {
    /// If `Some(variant_id)`, replaces recipes for that specific variant.
    /// If `None`, replaces the product's default recipe (`variant_id IS NULL`).
    pub variant_id: Option<String>,
    pub lines: Vec<RecipeLineInput>,
}

#[derive(Debug, Serialize)]
pub struct MenuCostAnalysisItem {
    pub product_id: String,
    pub product_sku: String,
    pub product_name: String,
    pub category_name: String,
    pub status: String,
    pub has_recipe: bool,
    pub selling_price: i64,
    pub estimated_cogs: i64,
    pub gross_profit: i64,
    pub food_cost_percent: f64,
    pub high_cost_warning: bool,
    pub ingredient_count: usize,
}

#[derive(Debug, Serialize)]
pub struct TheoreticalVsActualSummary {
    pub total_sales_revenue: i64,
    pub total_snapshot_cogs: i64,
    pub total_waste_cost: i64,
    pub total_stocktake_variance_cost: i64,
    pub actual_total_cost: i64,
    pub variance_amount: i64,
    pub gross_profit_snapshot: i64,
    pub actual_gross_profit: i64,
    pub snapshot_food_cost_percent: f64,
    pub actual_food_cost_percent: f64,
}

#[derive(Debug, Serialize)]
pub struct RecipesCostAnalysisResponse {
    pub threshold_percent: f64,
    pub total_products: usize,
    pub products_with_recipe: usize,
    pub high_cost_count: usize,
    pub average_food_cost_percent: f64,
    pub items: Vec<MenuCostAnalysisItem>,
    pub theoretical_vs_actual: TheoreticalVsActualSummary,
}

fn default_true() -> bool {
    true
}

fn default_one_i32() -> i32 {
    1
}
