use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;

use crate::error::{AppError, AppResult};

pub const VALID_EMPLOYMENT_TYPES: &[&str] = &["full_time", "part_time"];
pub const VALID_SHIFT_NAMES: &[&str] = &["morning", "afternoon", "evening", "full"];

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct StaffProfileView {
    pub user_id: String,
    pub username: String,
    pub full_name: String,
    pub role: String,
    pub is_active: bool,
    pub has_pin: bool,
    pub employment_type: String,
    pub hourly_rate: i64,
    pub monthly_salary: i64,
    pub monthly_allowance: i64,
    pub standard_hours_per_month: i32,
    pub bank_info: String,
    pub notes: String,
    pub updated_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UpsertStaffProfileRequest {
    pub employment_type: String,
    #[serde(default)]
    pub hourly_rate: i64,
    #[serde(default)]
    pub monthly_salary: i64,
    #[serde(default)]
    pub monthly_allowance: i64,
    #[serde(default = "default_standard_hours")]
    pub standard_hours_per_month: i32,
    #[serde(default)]
    pub bank_info: String,
    #[serde(default)]
    pub notes: String,
}

fn default_standard_hours() -> i32 {
    208
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct WorkScheduleRow {
    pub id: String,
    pub user_id: String,
    pub user_full_name: String,
    pub user_role: String,
    pub work_date: String,
    pub shift_name: String,
    pub start_time: String,
    pub end_time: String,
    pub note: String,
    pub created_by: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct ListSchedulesQuery {
    pub from: Option<String>,
    pub to: Option<String>,
    pub user_id: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateWorkScheduleRequest {
    pub user_id: String,
    pub work_date: String,
    pub shift_name: String,
    pub start_time: String,
    pub end_time: String,
    #[serde(default)]
    pub note: String,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct AttendanceRow {
    pub id: String,
    pub user_id: String,
    pub user_full_name: String,
    pub user_role: String,
    pub work_date: String,
    pub clock_in_at: DateTime<Utc>,
    pub clock_out_at: Option<DateTime<Utc>>,
    pub worked_minutes: i32,
    pub clock_in_method: String,
    pub note: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct ClockInRequest {
    pub pin: Option<String>,
    #[serde(default)]
    pub note: String,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct ClockOutRequest {
    pub pin: Option<String>,
    #[serde(default)]
    pub note: String,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct ListAttendanceQuery {
    pub from: Option<String>,
    pub to: Option<String>,
    pub user_id: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct PayrollSummaryQuery {
    pub from: Option<String>,
    pub to: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PayrollSummaryItem {
    pub user_id: String,
    pub username: String,
    pub full_name: String,
    pub role: String,
    pub employment_type: String,
    pub hourly_rate: i64,
    pub monthly_salary: i64,
    pub monthly_allowance: i64,
    pub standard_hours_per_month: i32,
    pub session_count: i64,
    pub open_sessions_count: i64,
    pub attendance_days: i64,
    pub worked_minutes: i64,
    pub worked_hours: f64,
    pub base_pay: i64,
    pub allowance_pay: i64,
    pub estimated_wage: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct PayrollSummaryResponse {
    pub from: String,
    pub to: String,
    pub total_worked_minutes: i64,
    pub total_worked_hours: f64,
    pub total_estimated_payroll: i64,
    pub items: Vec<PayrollSummaryItem>,
}

pub fn validate_employment_type(raw: &str) -> AppResult<String> {
    let val = raw.trim().to_ascii_lowercase();
    if VALID_EMPLOYMENT_TYPES.contains(&val.as_str()) {
        Ok(val)
    } else {
        Err(AppError::BadRequest(format!(
            "Loại hình nhân sự '{}' không hợp lệ. Chỉ chấp nhận 'full_time' hoặc 'part_time'.",
            raw
        )))
    }
}

pub fn validate_shift_name(raw: &str) -> AppResult<String> {
    let val = raw.trim().to_ascii_lowercase();
    if VALID_SHIFT_NAMES.contains(&val.as_str()) {
        Ok(val)
    } else {
        Err(AppError::BadRequest(format!(
            "Tên ca '{}' không hợp lệ. Chỉ chấp nhận: morning, afternoon, evening, full.",
            raw
        )))
    }
}

pub fn compute_estimated_wage(
    employment_type: &str,
    hourly_rate: i64,
    monthly_salary: i64,
    monthly_allowance: i64,
    standard_hours_per_month: i32,
    worked_minutes: i64,
    session_count: i64,
    period_days: i64,
) -> (i64, i64, i64) {
    let worked_hours = worked_minutes.max(0) as f64 / 60.0;
    let base_pay = if employment_type == "part_time" {
        (worked_hours * hourly_rate.max(0) as f64).round() as i64
    } else {
        let effective_hourly = if hourly_rate > 0 {
            hourly_rate as f64
        } else {
            monthly_salary.max(0) as f64 / standard_hours_per_month.max(1) as f64
        };
        (worked_hours * effective_hourly).round() as i64
    };
    let allowance_pay = if session_count > 0 && monthly_allowance > 0 {
        let ratio = (period_days.max(1) as f64 / 30.0).min(1.0);
        (monthly_allowance as f64 * ratio).round() as i64
    } else {
        0
    };
    (base_pay, allowance_pay, base_pay.saturating_add(allowance_pay))
}
