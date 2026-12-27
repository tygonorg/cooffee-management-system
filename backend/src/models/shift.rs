use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;

use crate::{
    error::{AppError, AppResult},
    models::CashLedgerEntry,
};

pub const VALID_MOVEMENT_TYPES: [&str; 3] = ["cash_in", "cash_out", "cash_drop"];
pub const VALID_SHIFT_STATUSES: [&str; 2] = ["open", "closed"];
pub const VALID_VND_DENOMINATIONS: [i64; 9] = [
    500_000, 200_000, 100_000, 50_000, 20_000, 10_000, 5_000, 2_000, 1_000,
];

pub fn validate_movement_type(raw: &str) -> AppResult<String> {
    let n = raw.trim().to_lowercase();
    if VALID_MOVEMENT_TYPES.contains(&n.as_str()) {
        Ok(n)
    } else {
        Err(AppError::BadRequest(
            "Loại phiếu thu/chi không hợp lệ. Chỉ chấp nhận: cash_in, cash_out, cash_drop."
                .to_string(),
        ))
    }
}

pub fn validate_shift_status(raw: &str) -> AppResult<String> {
    let n = raw.trim().to_lowercase();
    if VALID_SHIFT_STATUSES.contains(&n.as_str()) {
        Ok(n)
    } else {
        Err(AppError::BadRequest(
            "Trạng thái ca không hợp lệ. Chỉ chấp nhận: open, closed.".to_string(),
        ))
    }
}

pub fn parse_and_total_denominations(
    input: &BTreeMap<String, i64>,
) -> AppResult<(BTreeMap<String, i64>, i64)> {
    let mut normalized = BTreeMap::new();
    let mut total: i64 = 0;

    for (raw_key, count) in input {
        let key = raw_key.trim();
        let denom_value = key.parse::<i64>().map_err(|_| {
            AppError::BadRequest(format!("Mệnh giá VNĐ '{}' không hợp lệ.", key))
        })?;
        if !VALID_VND_DENOMINATIONS.contains(&denom_value) {
            return Err(AppError::BadRequest(format!(
                "Mệnh giá VNĐ '{}' không được hỗ trợ. Chỉ chấp nhận: 500000, 200000, 100000, 50000, 20000, 10000, 5000, 2000, 1000.",
                key
            )));
        }
        if *count < 0 {
            return Err(AppError::BadRequest(format!(
                "Số lượng tờ tiền mệnh giá {}₫ không được âm.",
                denom_value
            )));
        }
        total = total.saturating_add(denom_value.saturating_mul(*count));
        normalized.insert(denom_value.to_string(), *count);
    }

    Ok((normalized, total))
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct ShiftRow {
    pub id: String,
    pub shift_code: String,
    pub status: String,
    pub opened_by: String,
    pub opened_by_name: Option<String>,
    pub opened_at: DateTime<Utc>,
    pub opening_float: i64,
    pub previous_shift_id: Option<String>,
    pub opening_note: String,
    pub closed_by: Option<String>,
    pub closed_by_name: Option<String>,
    pub closed_at: Option<DateTime<Utc>>,
    pub expected_cash: i64,
    pub actual_cash: Option<i64>,
    pub cash_variance: Option<i64>,
    pub variance_reason: String,
    pub cash_denominations_json: String,
    pub cash_dropped_to_safe: i64,
    pub next_shift_float: i64,
    pub handover_to_user_id: Option<String>,
    pub handover_to_user_name: Option<String>,
    pub handover_verified_at: Option<DateTime<Utc>>,
    pub total_orders_count: i32,
    pub total_cash_sales: i64,
    pub total_cash_refunds: i64,
    pub total_bank_transfer: i64,
    pub total_card_sales: i64,
    pub total_ewallet_sales: i64,
    pub total_cash_in: i64,
    pub total_cash_out: i64,
    pub total_cash_drop: i64,
    pub closing_note: String,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct CashMovementEntry {
    pub id: String,
    pub shift_id: String,
    pub movement_type: String,
    pub amount: i64,
    pub reason: String,
    pub created_by: String,
    pub created_by_name: Option<String>,
    pub approved_by: Option<String>,
    pub approved_by_name: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ShiftDetail {
    #[serde(flatten)]
    pub shift: ShiftRow,
    pub denominations: BTreeMap<String, i64>,
    pub cash_ledger_entries: Vec<CashLedgerEntry>,
    pub cash_movements: Vec<CashMovementEntry>,
}

#[derive(Debug, Serialize)]
pub struct CurrentShiftResponse {
    pub active_shift: Option<ShiftDetail>,
    pub last_closed_shift: Option<ShiftRow>,
    pub suggested_opening_float: i64,
}

#[derive(Debug, Serialize)]
pub struct ShiftListResponse {
    pub items: Vec<ShiftRow>,
    pub total: i64,
    pub page: i64,
    pub page_size: i64,
    pub total_pages: i64,
}

#[derive(Debug, Deserialize)]
pub struct OpenShiftRequest {
    pub opening_float: i64,
    #[serde(default)]
    pub opening_note: String,
}

#[derive(Debug, Deserialize)]
pub struct CreateCashMovementRequest {
    pub movement_type: String,
    pub amount: i64,
    pub reason: String,
    #[serde(default)]
    pub approved_by_pin: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct CreateCashMovementResponse {
    pub movement: CashMovementEntry,
    pub shift: ShiftDetail,
}

#[derive(Debug, Deserialize)]
pub struct CloseShiftRequest {
    #[serde(default)]
    pub denominations: Option<BTreeMap<String, i64>>,
    #[serde(default)]
    pub actual_cash: Option<i64>,
    #[serde(default)]
    pub variance_reason: String,
    pub cash_dropped_to_safe: i64,
    pub next_shift_float: i64,
    #[serde(default)]
    pub handover_to_pin: Option<String>,
    #[serde(default)]
    pub closing_note: String,
}

#[derive(Debug, Deserialize, Default)]
pub struct ListShiftsQuery {
    pub date: Option<String>,
    pub from_date: Option<String>,
    pub to_date: Option<String>,
    pub opened_by: Option<String>,
    pub status: Option<String>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}
