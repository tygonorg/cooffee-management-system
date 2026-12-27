use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;

use crate::error::{AppError, AppResult};

pub const VALID_CHANNELS: [&str; 3] = ["dine_in", "take_away", "delivery"];
pub const VALID_ORDER_STATUSES: [&str; 4] = ["open", "paid", "cancelled", "refunded"];
pub const VALID_DISCOUNT_TYPES: [&str; 3] = ["none", "percent", "fixed"];
pub const VALID_PAYMENT_METHODS: [&str; 4] = ["cash", "bank_transfer", "card", "ewallet"];
pub const VALID_LEDGER_ENTRY_TYPES: [&str; 3] = ["sale_cash", "refund_cash", "adjustment"];

pub fn validate_channel(channel: &str) -> AppResult<String> {
    let n = channel.trim().to_lowercase();
    if VALID_CHANNELS.contains(&n.as_str()) {
        Ok(n)
    } else {
        Err(AppError::BadRequest(
            "Kênh bán không hợp lệ. Chỉ chấp nhận: dine_in, take_away, delivery.".to_string(),
        ))
    }
}

pub fn validate_order_status(status: &str) -> AppResult<String> {
    let n = status.trim().to_lowercase();
    if VALID_ORDER_STATUSES.contains(&n.as_str()) {
        Ok(n)
    } else {
        Err(AppError::BadRequest(
            "Trạng thái đơn hàng không hợp lệ. Chỉ chấp nhận: open, paid, cancelled, refunded."
                .to_string(),
        ))
    }
}

pub fn validate_discount(discount_type: &str, discount_value: i64) -> AppResult<(String, i64)> {
    let n = discount_type.trim().to_lowercase();
    if !VALID_DISCOUNT_TYPES.contains(&n.as_str()) {
        return Err(AppError::BadRequest(
            "Loại giảm giá không hợp lệ. Chỉ chấp nhận: none, percent, fixed.".to_string(),
        ));
    }
    if discount_value < 0 {
        return Err(AppError::BadRequest(
            "Giá trị giảm giá không được âm.".to_string(),
        ));
    }
    if n == "percent" && discount_value > 100 {
        return Err(AppError::BadRequest(
            "Giảm giá theo phần trăm phải nằm trong khoảng 0% đến 100%.".to_string(),
        ));
    }
    let val = if n == "none" { 0 } else { discount_value };
    Ok((n, val))
}

pub fn validate_payment_method(method: &str) -> AppResult<String> {
    let n = method.trim().to_lowercase();
    if VALID_PAYMENT_METHODS.contains(&n.as_str()) {
        Ok(n)
    } else {
        Err(AppError::BadRequest(
            "Phương thức thanh toán không hợp lệ. Chỉ chấp nhận: cash, bank_transfer, card, ewallet."
                .to_string(),
        ))
    }
}

pub fn compute_order_totals(
    subtotal: i64,
    discount_type: &str,
    discount_value: i64,
    vat_percent: i32,
) -> (i64, i64, i64) {
    let (manual_disc, vat_amount, total_amount) =
        compute_order_totals_with_crm(subtotal, discount_type, discount_value, 0, 0, vat_percent);
    (manual_disc, vat_amount, total_amount)
}

pub fn compute_order_totals_with_crm(
    subtotal: i64,
    discount_type: &str,
    discount_value: i64,
    promotion_discount_amount: i64,
    points_discount_amount: i64,
    vat_percent: i32,
) -> (i64, i64, i64) {
    let manual_discount_amount = match discount_type {
        "percent" => (subtotal.saturating_mul(discount_value.clamp(0, 100)) + 50) / 100,
        "fixed" => discount_value.clamp(0, subtotal),
        _ => 0,
    };
    let total_discount = subtotal.min(
        manual_discount_amount
            .saturating_add(promotion_discount_amount.max(0))
            .saturating_add(points_discount_amount.max(0)),
    );
    let taxable = subtotal.saturating_sub(total_discount);
    let vat_amount = (taxable.saturating_mul(i64::from(vat_percent.clamp(0, 100))) + 50) / 100;
    let total_amount = taxable.saturating_add(vat_amount);
    (manual_discount_amount, vat_amount, total_amount)
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct OrderRow {
    pub id: String,
    pub invoice_number: String,
    pub channel: String,
    pub delivery_source: Option<String>,
    pub table_id: Option<String>,
    pub table_name: Option<String>,
    pub zone_name: Option<String>,
    pub status: String,
    pub subtotal: i64,
    pub discount_type: String,
    pub discount_value: i64,
    pub discount_amount: i64,
    pub vat_percent: i32,
    pub vat_amount: i64,
    pub total_amount: i64,
    pub customer_id: Option<String>,
    pub customer_name: Option<String>,
    pub customer_phone: Option<String>,
    pub customer_tier: Option<String>,
    pub promotion_id: Option<String>,
    pub promotion_code_snapshot: Option<String>,
    pub promotion_name: Option<String>,
    pub promotion_discount_amount: i64,
    pub points_redeemed: i64,
    pub points_discount_amount: i64,
    pub points_earned: i64,
    pub notes: String,
    pub created_by: Option<String>,
    pub created_by_name: Option<String>,
    pub paid_at: Option<DateTime<Utc>>,
    pub cancelled_at: Option<DateTime<Utc>>,
    pub cancelled_by: Option<String>,
    pub cancelled_by_name: Option<String>,
    pub cancelled_reason: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct OrderItemModifier {
    pub id: String,
    pub order_item_id: String,
    pub modifier_option_id: Option<String>,
    pub group_name_snapshot: String,
    pub option_name_snapshot: String,
    pub price_adjustment: i64,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct OrderItemRow {
    pub id: String,
    pub order_id: String,
    pub product_id: Option<String>,
    pub variant_id: Option<String>,
    pub product_name_snapshot: String,
    pub variant_name_snapshot: String,
    pub unit_price: i64,
    pub unit_cost_snapshot: i64,
    pub quantity: i32,
    pub line_total: i64,
    pub notes: String,
    pub kitchen_status: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct OrderItemDetail {
    pub id: String,
    pub order_id: String,
    pub product_id: Option<String>,
    pub variant_id: Option<String>,
    pub product_name_snapshot: String,
    pub variant_name_snapshot: String,
    pub unit_price: i64,
    pub unit_cost_snapshot: i64,
    pub quantity: i32,
    pub line_total: i64,
    pub notes: String,
    pub kitchen_status: String,
    pub modifiers: Vec<OrderItemModifier>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct PaymentRecord {
    pub id: String,
    pub order_id: String,
    pub method: String,
    pub amount: i64,
    pub cash_received: Option<i64>,
    pub change_given: Option<i64>,
    pub reference_code: Option<String>,
    pub shift_id: Option<String>,
    pub cashier_id: Option<String>,
    pub cashier_name: Option<String>,
    pub paid_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct CashLedgerEntry {
    pub id: String,
    pub order_id: String,
    pub invoice_number: String,
    pub payment_id: Option<String>,
    pub shift_id: Option<String>,
    pub entry_type: String,
    pub cash_due: i64,
    pub cash_received: i64,
    pub change_given: i64,
    pub net_cash_delta: i64,
    pub running_balance: i64,
    pub cashier_id: Option<String>,
    pub cashier_name: Option<String>,
    pub note: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct OrderDetail {
    #[serde(flatten)]
    pub order: OrderRow,
    pub items: Vec<OrderItemDetail>,
    pub payments: Vec<PaymentRecord>,
    pub cash_ledger_entries: Vec<CashLedgerEntry>,
}

#[derive(Debug, Clone, Serialize)]
pub struct OrderListItem {
    #[serde(flatten)]
    pub order: OrderRow,
    pub item_count: i64,
    pub payment_methods: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct OrderListResponse {
    pub items: Vec<OrderListItem>,
    pub total: i64,
    pub page: i64,
    pub page_size: i64,
    pub total_pages: i64,
}

#[derive(Debug, Deserialize, Default)]
pub struct ListOrdersQuery {
    pub date: Option<String>,
    pub from_date: Option<String>,
    pub to_date: Option<String>,
    pub status: Option<String>,
    pub channel: Option<String>,
    pub table_id: Option<String>,
    pub search: Option<String>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct OrderItemInput {
    pub product_id: String,
    pub variant_id: Option<String>,
    #[serde(default = "default_one")]
    pub quantity: i32,
    #[serde(default)]
    pub modifier_option_ids: Vec<String>,
    #[serde(default)]
    pub notes: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PaymentInput {
    pub method: String,
    pub amount: i64,
    pub cash_received: Option<i64>,
    pub reference_code: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct CreateOrderRequest {
    pub channel: String,
    pub delivery_source: Option<String>,
    pub table_id: Option<String>,
    #[serde(default = "default_discount_type")]
    pub discount_type: String,
    #[serde(default)]
    pub discount_value: i64,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub items: Vec<OrderItemInput>,
    #[serde(default)]
    pub payments: Vec<PaymentInput>,
    #[serde(default)]
    pub customer_id: Option<String>,
    #[serde(default)]
    pub promotion_id: Option<String>,
    #[serde(default)]
    pub promotion_code: Option<String>,
    #[serde(default)]
    pub points_to_redeem: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateOrderRequest {
    pub channel: Option<String>,
    pub delivery_source: Option<String>,
    pub table_id: Option<String>,
    pub clear_table: Option<bool>,
    pub discount_type: Option<String>,
    pub discount_value: Option<i64>,
    pub notes: Option<String>,
    #[serde(default)]
    pub customer_id: Option<String>,
    #[serde(default)]
    pub clear_customer: Option<bool>,
    #[serde(default)]
    pub promotion_id: Option<String>,
    #[serde(default)]
    pub promotion_code: Option<String>,
    #[serde(default)]
    pub clear_promotion: Option<bool>,
    #[serde(default)]
    pub points_to_redeem: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct AddOrderItemsRequest {
    pub items: Vec<OrderItemInput>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateOrderItemRequest {
    pub quantity: Option<i32>,
    pub notes: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct PayOrderRequest {
    pub payments: Vec<PaymentInput>,
    pub discount_type: Option<String>,
    pub discount_value: Option<i64>,
    pub notes: Option<String>,
    #[serde(default)]
    pub customer_id: Option<String>,
    #[serde(default)]
    pub clear_customer: Option<bool>,
    #[serde(default)]
    pub promotion_id: Option<String>,
    #[serde(default)]
    pub promotion_code: Option<String>,
    #[serde(default)]
    pub clear_promotion: Option<bool>,
    #[serde(default)]
    pub points_to_redeem: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct CancelOrderRequest {
    pub reason: String,
}

#[derive(Debug, Deserialize)]
pub struct RefundOrderRequest {
    pub reason: String,
    #[serde(default)]
    pub restore_inventory: Option<bool>,
}

#[derive(Debug, Deserialize, Default)]
pub struct CashLedgerQuery {
    pub date: Option<String>,
    pub from_date: Option<String>,
    pub to_date: Option<String>,
    pub invoice_number: Option<String>,
    pub cashier_id: Option<String>,
    pub entry_type: Option<String>,
    pub search: Option<String>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct CashLedgerResponse {
    pub items: Vec<CashLedgerEntry>,
    pub total: i64,
    pub page: i64,
    pub page_size: i64,
    pub total_pages: i64,
    pub total_cash_in: i64,
    pub total_cash_refund: i64,
    pub total_adjustment: i64,
    pub period_net_delta: i64,
    pub current_balance: i64,
}

#[derive(Debug, Serialize)]
pub struct PaymentMethodBreakdown {
    pub method: String,
    pub total_amount: i64,
    pub transaction_count: i64,
}

#[derive(Debug, Serialize)]
pub struct TopProductSummary {
    pub product_id: Option<String>,
    pub product_name: String,
    pub quantity_sold: i64,
    pub revenue: i64,
}

#[derive(Debug, Serialize)]
pub struct DailyRevenuePoint {
    pub date: String,
    pub revenue: i64,
    pub order_count: i64,
}

#[derive(Debug, Serialize)]
pub struct SalesSummaryResponse {
    pub date: String,
    pub today_revenue: i64,
    pub paid_orders_count: i64,
    pub open_orders_count: i64,
    pub average_order_value: i64,
    pub open_tables_count: i64,
    pub total_tables_count: i64,
    pub current_cash_balance: i64,
    pub payment_breakdown: Vec<PaymentMethodBreakdown>,
    pub top_products: Vec<TopProductSummary>,
    pub revenue_last_7_days: Vec<DailyRevenuePoint>,
}

#[derive(Debug, Serialize)]
pub struct TableTransferResponse {
    pub source_table_id: String,
    pub target_table_id: String,
    pub moved_order_ids: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct TableMergeResponse {
    pub source_order_id: String,
    pub target_order_id: String,
    pub merged_item_count: i64,
    pub order: OrderDetail,
}

#[derive(Debug, Serialize)]
pub struct SplitOrderResponse {
    pub source_order: OrderDetail,
    pub new_order: OrderDetail,
}

fn default_one() -> i32 {
    1
}

fn default_discount_type() -> String {
    "none".to_string()
}
