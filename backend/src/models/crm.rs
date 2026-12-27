use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;

use crate::error::{AppError, AppResult};

pub const VALID_CUSTOMER_TIERS: [&str; 3] = ["member", "silver", "gold"];
pub const VALID_PROMO_TYPES: [&str; 3] = ["voucher", "happy_hour", "combo"];
pub const VALID_PROMO_DISCOUNT_TYPES: [&str; 2] = ["percent", "fixed"];

pub fn normalize_phone(raw: &str) -> String {
    raw.chars()
        .filter(|c| !c.is_whitespace() && !matches!(c, '-' | '.' | '(' | ')'))
        .collect()
}

pub fn validate_phone(raw: &str) -> AppResult<String> {
    let normalized = normalize_phone(raw);
    if normalized.is_empty() {
        return Err(AppError::BadRequest(
            "Số điện thoại khách hàng không được để trống.".to_string(),
        ));
    }
    let digits_only = normalized.strip_prefix('+').unwrap_or(&normalized);
    if !digits_only.chars().all(|c| c.is_ascii_digit()) || digits_only.len() < 8 || digits_only.len() > 15 {
        return Err(AppError::BadRequest(
            "Số điện thoại không hợp lệ (chỉ gồm 8–15 chữ số).".to_string(),
        ));
    }
    Ok(normalized)
}

pub fn validate_customer_tier(raw: &str) -> AppResult<String> {
    let n = raw.trim().to_lowercase();
    if VALID_CUSTOMER_TIERS.contains(&n.as_str()) {
        Ok(n)
    } else {
        Err(AppError::BadRequest(
            "Hạng thành viên không hợp lệ. Chỉ chấp nhận: member, silver, gold.".to_string(),
        ))
    }
}

pub fn derive_customer_tier(total_spent: i64, silver_threshold: i64, gold_threshold: i64) -> &'static str {
    if total_spent >= gold_threshold {
        "gold"
    } else if total_spent >= silver_threshold {
        "silver"
    } else {
        "member"
    }
}

pub fn validate_birthday(raw: Option<&str>) -> AppResult<Option<String>> {
    let Some(s) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").map_err(|_| {
        AppError::BadRequest(format!(
            "Ngày sinh '{}' không hợp lệ. Vui lòng dùng định dạng YYYY-MM-DD.",
            s
        ))
    })?;
    Ok(Some(s.to_string()))
}

pub fn validate_promo_type(raw: &str) -> AppResult<String> {
    let n = raw.trim().to_lowercase();
    if VALID_PROMO_TYPES.contains(&n.as_str()) {
        Ok(n)
    } else {
        Err(AppError::BadRequest(
            "Loại khuyến mãi không hợp lệ. Chỉ chấp nhận: voucher, happy_hour, combo.".to_string(),
        ))
    }
}

pub fn validate_promo_discount_type(raw: &str) -> AppResult<String> {
    let n = raw.trim().to_lowercase();
    if VALID_PROMO_DISCOUNT_TYPES.contains(&n.as_str()) {
        Ok(n)
    } else {
        Err(AppError::BadRequest(
            "Loại giảm giá khuyến mãi không hợp lệ. Chỉ chấp nhận: percent, fixed.".to_string(),
        ))
    }
}

pub fn validate_hhmm(raw: &str) -> AppResult<String> {
    let s = raw.trim();
    let mut parts = s.split(':');
    let (Some(h_str), Some(m_str), None) = (parts.next(), parts.next(), parts.next()) else {
        return Err(AppError::BadRequest(format!(
            "Định dạng giờ '{}' không hợp lệ. Vui lòng dùng HH:MM (VD: 14:00).",
            s
        )));
    };
    if h_str.len() != 2 || m_str.len() != 2 {
        return Err(AppError::BadRequest(format!(
            "Định dạng giờ '{}' không hợp lệ. Vui lòng dùng HH:MM (VD: 14:00).",
            s
        )));
    }
    let h: u32 = h_str.parse().map_err(|_| {
        AppError::BadRequest(format!("Giờ '{}' không hợp lệ.", s))
    })?;
    let m: u32 = m_str.parse().map_err(|_| {
        AppError::BadRequest(format!("Phút '{}' không hợp lệ.", s))
    })?;
    if h > 23 || m > 59 {
        return Err(AppError::BadRequest(format!(
            "Khung giờ '{}' ngoài phạm vi 00:00–23:59.",
            s
        )));
    }
    Ok(format!("{:02}:{:02}", h, m))
}

pub fn is_within_happy_hour(cur_hhmm: &str, start_hhmm: &str, end_hhmm: &str) -> bool {
    if start_hhmm <= end_hhmm {
        cur_hhmm >= start_hhmm && cur_hhmm < end_hhmm
    } else {
        // Overnight window (e.g., 22:00 -> 02:00)
        cur_hhmm >= start_hhmm || cur_hhmm < end_hhmm
    }
}

pub fn compute_promotion_discount(
    subtotal: i64,
    discount_type: &str,
    discount_value: i64,
    max_discount_amount: Option<i64>,
) -> i64 {
    if subtotal <= 0 || discount_value <= 0 {
        return 0;
    }
    let raw = match discount_type {
        "percent" => (subtotal.saturating_mul(discount_value.clamp(0, 100)) + 50) / 100,
        "fixed" => discount_value,
        _ => 0,
    };
    let capped = match max_discount_amount {
        Some(cap) => raw.min(cap.max(0)),
        None => raw,
    };
    capped.clamp(0, subtotal)
}

pub fn parse_combo_items_json(raw: &str) -> Vec<ComboItemRequirement> {
    serde_json::from_str::<Vec<ComboItemRequirement>>(raw).unwrap_or_default()
}

// ----------------------------------------------------------------------
// Customers & Loyalty DTOs
// ----------------------------------------------------------------------
#[derive(Debug, Clone, Serialize, FromRow)]
pub struct Customer {
    pub id: String,
    pub phone: String,
    pub full_name: String,
    pub birthday: Option<String>,
    pub notes: String,
    pub tier: String,
    pub points_balance: i64,
    pub lifetime_points: i64,
    pub total_spent: i64,
    pub visit_count: i32,
    pub last_visit_at: Option<DateTime<Utc>>,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CustomerSummaryStats {
    pub total_customers: i64,
    pub member_count: i64,
    pub silver_count: i64,
    pub gold_count: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct CustomerListResponse {
    pub items: Vec<Customer>,
    pub total: i64,
    pub page: i64,
    pub page_size: i64,
    pub total_pages: i64,
    pub summary: CustomerSummaryStats,
}

#[derive(Debug, Clone, Serialize)]
pub struct CustomerLookupResponse {
    pub customer: Option<Customer>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct CustomerRecentOrder {
    pub id: String,
    pub invoice_number: String,
    pub channel: String,
    pub status: String,
    pub total_amount: i64,
    pub promotion_code_snapshot: Option<String>,
    pub promotion_discount_amount: i64,
    pub points_redeemed: i64,
    pub points_earned: i64,
    pub paid_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct FavoriteProductItem {
    pub product_id: Option<String>,
    pub product_name: String,
    pub total_quantity: i64,
    pub total_spent: i64,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct LoyaltyTransactionEntry {
    pub id: String,
    pub customer_id: String,
    pub order_id: Option<String>,
    pub invoice_number: Option<String>,
    pub tx_type: String,
    pub points_delta: i64,
    pub balance_after: i64,
    pub note: String,
    pub created_by: Option<String>,
    pub created_by_name: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CustomerDetail {
    #[serde(flatten)]
    pub customer: Customer,
    pub recent_orders: Vec<CustomerRecentOrder>,
    pub favorite_products: Vec<FavoriteProductItem>,
    pub loyalty_transactions: Vec<LoyaltyTransactionEntry>,
}

#[derive(Debug, Deserialize, Default)]
pub struct ListCustomersQuery {
    pub search: Option<String>,
    pub tier: Option<String>,
    pub is_active: Option<String>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct LookupCustomerQuery {
    pub phone: String,
}

#[derive(Debug, Deserialize)]
pub struct CreateCustomerRequest {
    pub phone: String,
    pub full_name: String,
    pub birthday: Option<String>,
    #[serde(default)]
    pub notes: String,
}

#[derive(Debug, Deserialize)]
pub struct UpdateCustomerRequest {
    pub phone: Option<String>,
    pub full_name: Option<String>,
    pub birthday: Option<String>,
    #[serde(default)]
    pub clear_birthday: Option<bool>,
    pub notes: Option<String>,
    pub is_active: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct AdjustPointsRequest {
    pub points_delta: i64,
    pub note: String,
}

#[derive(Debug, Serialize)]
pub struct AdjustPointsResponse {
    pub customer: Customer,
    pub transaction: LoyaltyTransactionEntry,
}

// ----------------------------------------------------------------------
// Promotions DTOs
// ----------------------------------------------------------------------
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ComboItemRequirement {
    pub product_id: String,
    #[serde(default = "default_min_qty")]
    pub min_quantity: i32,
}

#[derive(Debug, Clone, Serialize)]
pub struct ComboItemView {
    pub product_id: String,
    pub product_sku: Option<String>,
    pub product_name: Option<String>,
    pub min_quantity: i32,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct PromotionRow {
    pub id: String,
    pub code: Option<String>,
    pub name: String,
    pub description: String,
    pub promo_type: String,
    pub discount_type: String,
    pub discount_value: i64,
    pub max_discount_amount: Option<i64>,
    pub min_order_amount: i64,
    pub happy_hour_start: Option<String>,
    pub happy_hour_end: Option<String>,
    pub combo_items_json: String,
    pub start_at: Option<DateTime<Utc>>,
    pub end_at: Option<DateTime<Utc>>,
    pub usage_limit: Option<i32>,
    pub usage_count: i32,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PromotionView {
    #[serde(flatten)]
    pub promotion: PromotionRow,
    pub combo_items: Vec<ComboItemView>,
}

#[derive(Debug, Serialize)]
pub struct DeletePromotionResponse {
    pub deleted: bool,
    pub deactivated: bool,
    pub promotion: Option<PromotionView>,
}

#[derive(Debug, Deserialize, Default)]
pub struct ListPromotionsQuery {
    pub promo_type: Option<String>,
    pub active_only: Option<String>,
    pub search: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct CreatePromotionRequest {
    pub code: Option<String>,
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub promo_type: String,
    pub discount_type: String,
    pub discount_value: i64,
    pub max_discount_amount: Option<i64>,
    #[serde(default)]
    pub min_order_amount: i64,
    pub happy_hour_start: Option<String>,
    pub happy_hour_end: Option<String>,
    #[serde(default)]
    pub combo_items: Vec<ComboItemRequirement>,
    pub start_at: Option<DateTime<Utc>>,
    pub end_at: Option<DateTime<Utc>>,
    pub usage_limit: Option<i32>,
    #[serde(default = "default_true")]
    pub is_active: bool,
}

#[derive(Debug, Deserialize)]
pub struct UpdatePromotionRequest {
    pub code: Option<String>,
    pub name: Option<String>,
    pub description: Option<String>,
    pub promo_type: Option<String>,
    pub discount_type: Option<String>,
    pub discount_value: Option<i64>,
    pub max_discount_amount: Option<i64>,
    #[serde(default)]
    pub clear_max_discount: Option<bool>,
    pub min_order_amount: Option<i64>,
    pub happy_hour_start: Option<String>,
    pub happy_hour_end: Option<String>,
    pub combo_items: Option<Vec<ComboItemRequirement>>,
    pub start_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub clear_start_at: Option<bool>,
    pub end_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub clear_end_at: Option<bool>,
    pub usage_limit: Option<i32>,
    #[serde(default)]
    pub clear_usage_limit: Option<bool>,
    pub is_active: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct EvaluateOrderItemInput {
    pub product_id: String,
    #[serde(default = "default_min_qty")]
    pub quantity: i32,
}

#[derive(Debug, Deserialize)]
pub struct EvaluatePromotionsRequest {
    #[serde(default)]
    pub items: Vec<EvaluateOrderItemInput>,
    #[serde(default)]
    pub subtotal: i64,
    pub code: Option<String>,
    pub now_hhmm: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct EvaluatedPromotion {
    pub promotion: PromotionView,
    pub discount_amount: i64,
}

#[derive(Debug, Serialize)]
pub struct EvaluatePromotionsResponse {
    pub evaluated_hhmm: String,
    pub eligible: Vec<EvaluatedPromotion>,
    pub code_error: Option<String>,
}

fn default_min_qty() -> i32 {
    1
}

fn default_true() -> bool {
    true
}
