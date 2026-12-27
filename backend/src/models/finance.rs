use chrono::{DateTime, Datelike, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;

use crate::error::{AppError, AppResult};

pub const VALID_FUND_TX_TYPES: &[&str] = &["inflow", "outflow", "transfer_in", "transfer_out"];
pub const VALID_FUND_CATEGORIES: &[&str] = &[
    "pos_bank_sale",
    "pos_card_sale",
    "pos_ewallet_sale",
    "pos_refund",
    "shift_cash_drop",
    "supplier_payment",
    "operating_expense",
    "manual_in",
    "manual_out",
    "fund_transfer",
];
pub const VALID_COST_TYPES: &[&str] = &["fixed", "variable"];

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct FundAccount {
    pub id: String,
    pub code: String,
    pub name: String,
    pub account_type: String,
    pub opening_balance: i64,
    pub current_balance: i64,
    pub is_active: bool,
    pub notes: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct FinancialTransactionRow {
    pub id: String,
    pub fund_account_id: String,
    pub fund_account_code: String,
    pub fund_account_name: String,
    pub tx_type: String,
    pub category: String,
    pub amount: i64,
    pub balance_after: i64,
    pub reference_type: Option<String>,
    pub reference_id: Option<String>,
    pub note: String,
    pub tx_date: String,
    pub created_by: Option<String>,
    pub created_by_name: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct FinancialTransactionListResponse {
    pub items: Vec<FinancialTransactionRow>,
    pub total: i64,
    pub page: i64,
    pub page_size: i64,
    pub total_inflow: i64,
    pub total_outflow: i64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TransferFundRequest {
    pub from_account_id: String,
    pub to_account_id: String,
    pub amount: i64,
    #[serde(default)]
    pub note: String,
    pub tx_date: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TransferFundResponse {
    pub transfer_out: FinancialTransactionRow,
    pub transfer_in: FinancialTransactionRow,
    pub from_account: FundAccount,
    pub to_account: FundAccount,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ManualTransactionRequest {
    pub fund_account_id: String,
    pub tx_type: String,
    pub amount: i64,
    pub note: String,
    pub tx_date: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct ListFinancialTransactionsQuery {
    pub fund_account_id: Option<String>,
    pub tx_type: Option<String>,
    pub category: Option<String>,
    pub from: Option<String>,
    pub to: Option<String>,
    pub search: Option<String>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct ExpenseCategory {
    pub id: String,
    pub code: String,
    pub name: String,
    pub cost_type: String,
    pub is_active: bool,
    pub sort_order: i32,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateExpenseCategoryRequest {
    pub code: String,
    pub name: String,
    pub cost_type: String,
    #[serde(default)]
    pub sort_order: i32,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct ExpenseRow {
    pub id: String,
    pub expense_code: String,
    pub category_id: String,
    pub category_code: String,
    pub category_name: String,
    pub fund_account_id: Option<String>,
    pub fund_account_name: Option<String>,
    pub title: String,
    pub amount: i64,
    pub cost_type: String,
    pub expense_date: String,
    pub is_recurring: bool,
    pub recurrence_day: Option<i32>,
    pub amortize_months: i32,
    pub note: String,
    pub created_by: Option<String>,
    pub created_by_name: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ListExpensesQuery {
    pub cost_type: Option<String>,
    pub category_id: Option<String>,
    pub from: Option<String>,
    pub to: Option<String>,
    pub search: Option<String>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ExpenseListResponse {
    pub items: Vec<ExpenseRow>,
    pub total: i64,
    pub page: i64,
    pub page_size: i64,
    pub total_amount: i64,
    pub fixed_total: i64,
    pub variable_total: i64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateExpenseRequest {
    pub category_id: String,
    pub fund_account_id: Option<String>,
    pub title: String,
    pub amount: i64,
    pub cost_type: Option<String>,
    pub expense_date: String,
    #[serde(default)]
    pub is_recurring: bool,
    pub recurrence_day: Option<i32>,
    #[serde(default = "default_amortize_months")]
    pub amortize_months: i32,
    #[serde(default)]
    pub note: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UpdateExpenseRequest {
    pub category_id: Option<String>,
    pub fund_account_id: Option<String>,
    #[serde(default)]
    pub clear_fund_account: bool,
    pub title: Option<String>,
    pub amount: Option<i64>,
    pub cost_type: Option<String>,
    pub expense_date: Option<String>,
    pub is_recurring: Option<bool>,
    pub recurrence_day: Option<i32>,
    #[serde(default)]
    pub clear_recurrence_day: bool,
    pub amortize_months: Option<i32>,
    pub note: Option<String>,
}

fn default_amortize_months() -> i32 {
    1
}

#[derive(Debug, Clone, Serialize)]
pub struct PnlExpenseBreakdownItem {
    pub category_id: String,
    pub category_code: String,
    pub category_name: String,
    pub cost_type: String,
    pub amount: i64,
    pub expense_count: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct PnlDailyPoint {
    pub date: String,
    pub net_revenue: i64,
    pub total_cogs: i64,
    pub opex: i64,
    pub net_profit: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct PnlStatementResponse {
    pub from: String,
    pub to: String,
    pub days_count: i64,
    pub paid_orders_count: i64,
    pub refunded_orders_count: i64,
    pub gross_sales: i64,
    pub manual_discounts: i64,
    pub promotion_discounts: i64,
    pub points_discounts: i64,
    pub total_discounts: i64,
    pub refunded_amount: i64,
    pub vat_collected: i64,
    pub net_revenue: i64,
    pub cogs_from_sales: i64,
    pub inventory_waste_cost: i64,
    pub total_cogs: i64,
    pub gross_profit: i64,
    pub gross_margin_percent: f64,
    pub fixed_expenses: i64,
    pub variable_expenses: i64,
    pub total_opex: i64,
    pub expense_breakdown: Vec<PnlExpenseBreakdownItem>,
    pub net_profit: i64,
    pub net_margin_percent: f64,
    pub estimated_payroll: i64,
    pub contribution_margin: i64,
    pub contribution_margin_ratio: f64,
    pub break_even_revenue: i64,
    pub daily_break_even_revenue: i64,
    pub daily_series: Vec<PnlDailyPoint>,
}

pub fn validate_cost_type(raw: &str) -> AppResult<String> {
    let val = raw.trim().to_ascii_lowercase();
    if VALID_COST_TYPES.contains(&val.as_str()) {
        Ok(val)
    } else {
        Err(AppError::BadRequest(format!(
            "Loại chi phí '{}' không hợp lệ. Chỉ chấp nhận 'fixed' hoặc 'variable'.",
            raw
        )))
    }
}

pub fn validate_manual_tx_type(raw: &str) -> AppResult<String> {
    let val = raw.trim().to_ascii_lowercase();
    if val == "manual_in" || val == "inflow" {
        Ok("inflow".to_string())
    } else if val == "manual_out" || val == "outflow" {
        Ok("outflow".to_string())
    } else {
        Err(AppError::BadRequest(format!(
            "Loại giao dịch thủ công '{}' không hợp lệ. Chỉ chấp nhận 'manual_in'/'inflow' hoặc 'manual_out'/'outflow'.",
            raw
        )))
    }
}

pub fn validate_fund_tx_type(raw: &str) -> AppResult<String> {
    let val = raw.trim().to_ascii_lowercase();
    if VALID_FUND_TX_TYPES.contains(&val.as_str()) {
        Ok(val)
    } else {
        Err(AppError::BadRequest(format!(
            "Loại giao dịch sổ quỹ '{}' không hợp lệ.",
            raw
        )))
    }
}

pub fn validate_fund_category(raw: &str) -> AppResult<String> {
    let val = raw.trim().to_ascii_lowercase();
    if VALID_FUND_CATEGORIES.contains(&val.as_str()) {
        Ok(val)
    } else {
        Err(AppError::BadRequest(format!(
            "Danh mục giao dịch sổ quỹ '{}' không hợp lệ.",
            raw
        )))
    }
}

pub fn validate_expense_recurrence(
    is_recurring: bool,
    recurrence_day: Option<i32>,
    amortize_months: i32,
) -> AppResult<()> {
    if amortize_months < 1 {
        return Err(AppError::BadRequest(
            "Số tháng phân bổ phải lớn hơn hoặc bằng 1.".to_string(),
        ));
    }
    if let Some(day) = recurrence_day {
        if !(1..=28).contains(&day) {
            return Err(AppError::BadRequest(
                "Ngày định kỳ hàng tháng phải nằm trong khoảng 1–28.".to_string(),
            ));
        }
    } else if is_recurring {
        // Optional day is allowed, UI defaults to expense day clamped to 1..=28.
    }
    Ok(())
}

/// Computes calendar-month-aligned allocation slices `(date, amount)` overlapping `[from, to]`.
/// - When `amortize_months <= 1`: assigns the full `amount` to `expense_date` if it lies in `[from, to]`.
/// - When `amortize_months > 1`: splits `amount` across `amortize_months` consecutive calendar months
///   starting from `(expense_date.year, expense_date.month)`. For each month overlapping `[from, to]`,
///   prorates by overlapping days / days_in_month and distributes across overlapping days so the
///   sum of daily points matches the period allocation down to the single VND.
pub fn allocate_expense_to_range(
    expense_date: NaiveDate,
    amount: i64,
    amortize_months: i32,
    from: NaiveDate,
    to: NaiveDate,
) -> (i64, Vec<(NaiveDate, i64)>) {
    if amount <= 0 || from > to {
        return (0, Vec::new());
    }
    let months = amortize_months.max(1) as i64;
    if months == 1 {
        return if expense_date >= from && expense_date <= to {
            (amount, vec![(expense_date, amount)])
        } else {
            (0, Vec::new())
        };
    }

    let base_share = amount / months;
    let remainder = amount % months;
    let start_year = expense_date.year();
    let start_month = expense_date.month() as i32; // 1..=12

    let mut total_allocated: i64 = 0;
    let mut daily_allocs: Vec<(NaiveDate, i64)> = Vec::new();

    for m in 0..months {
        let total_months_idx = (start_month - 1) as i64 + m;
        let y = start_year + (total_months_idx / 12) as i32;
        let mo = (total_months_idx % 12) as u32 + 1;
        let Some(slice_start) = NaiveDate::from_ymd_opt(y, mo, 1) else {
            continue;
        };
        let next_total_idx = total_months_idx + 1;
        let ny = start_year + (next_total_idx / 12) as i32;
        let nmo = (next_total_idx % 12) as u32 + 1;
        let Some(next_month_start) = NaiveDate::from_ymd_opt(ny, nmo, 1) else {
            continue;
        };
        let slice_end = next_month_start.pred_opt().unwrap_or(slice_start);

        let slice_amount = base_share + if m < remainder { 1 } else { 0 };
        let overlap_start = from.max(slice_start);
        let overlap_end = to.min(slice_end);
        if overlap_start > overlap_end {
            continue;
        }

        let slice_days = (slice_end - slice_start).num_days() + 1;
        let overlap_days = (overlap_end - overlap_start).num_days() + 1;
        let month_alloc = if overlap_days == slice_days {
            slice_amount
        } else {
            ((slice_amount as i128 * overlap_days as i128 + slice_days as i128 / 2)
                / slice_days as i128) as i64
        };
        total_allocated = total_allocated.saturating_add(month_alloc);

        // Spread month_alloc evenly across overlapping days so daily_series sum == total_opex.
        let per_day = month_alloc / overlap_days;
        let day_rem = month_alloc % overlap_days;
        let mut cursor = overlap_start;
        let mut idx = 0i64;
        while cursor <= overlap_end {
            let amt = per_day + if idx < day_rem { 1 } else { 0 };
            if amt != 0 {
                daily_allocs.push((cursor, amt));
            }
            if cursor == overlap_end {
                break;
            }
            cursor = cursor.succ_opt().unwrap_or(overlap_end);
            idx += 1;
        }
    }

    (total_allocated, daily_allocs)
}

pub fn fund_source_to_account_code(fund_source: &str) -> Option<&'static str> {
    match fund_source.trim().to_ascii_lowercase().as_str() {
        "cash_drawer" => Some("CASH_DRAWER"),
        "main_cash" => Some("MAIN_CASH"),
        "bank_account" => Some("BANK_ACCOUNT"),
        "ewallet" => Some("EWALLET_DELIVERY"),
        _ => None,
    }
}

pub fn payment_method_to_fund_info(method: &str) -> Option<(&'static str, &'static str)> {
    match method.trim().to_ascii_lowercase().as_str() {
        "bank_transfer" => Some(("BANK_ACCOUNT", "pos_bank_sale")),
        "card" => Some(("EWALLET_DELIVERY", "pos_card_sale")),
        "ewallet" => Some(("EWALLET_DELIVERY", "pos_ewallet_sale")),
        _ => None,
    }
}
