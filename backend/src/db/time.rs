use chrono::{DateTime, FixedOffset, NaiveDate, NaiveTime, TimeZone, Utc};

use crate::error::{AppError, AppResult};

/// Returns the fixed UTC offset for supported store timezones (defaults to UTC+7 `Asia/Ho_Chi_Minh`).
pub fn parse_timezone_offset(tz: &str) -> FixedOffset {
    match tz.trim() {
        "UTC" | "Etc/UTC" | "GMT" => FixedOffset::east_opt(0).unwrap(),
        "Asia/Tokyo" | "Asia/Seoul" => FixedOffset::east_opt(9 * 3600).unwrap(),
        "Asia/Singapore" | "Asia/Shanghai" | "Asia/Hong_Kong" => {
            FixedOffset::east_opt(8 * 3600).unwrap()
        }
        // Vietnam (Asia/Ho_Chi_Minh, Asia/Saigon) has no DST and is always UTC+7.
        _ => FixedOffset::east_opt(7 * 3600).unwrap(),
    }
}

pub fn local_today(tz: &str) -> NaiveDate {
    let offset = parse_timezone_offset(tz);
    Utc::now().with_timezone(&offset).date_naive()
}

pub fn parse_date_param(raw: &str) -> AppResult<NaiveDate> {
    let trimmed = raw.trim();
    NaiveDate::parse_from_str(trimmed, "%Y-%m-%d").map_err(|_| {
        AppError::BadRequest(format!(
            "Định dạng ngày '{}' không hợp lệ. Vui lòng dùng YYYY-MM-DD.",
            trimmed
        ))
    })
}

/// Returns half-open UTC range `[start_utc, end_utc)` covering the full local calendar day.
pub fn local_date_bounds_utc(date: NaiveDate, tz: &str) -> (DateTime<Utc>, DateTime<Utc>) {
    let offset = parse_timezone_offset(tz);
    let start_naive = date.and_time(NaiveTime::from_hms_opt(0, 0, 0).unwrap());
    let next_date = date.succ_opt().unwrap_or(date);
    let end_naive = next_date.and_time(NaiveTime::from_hms_opt(0, 0, 0).unwrap());

    let start_utc = offset
        .from_local_datetime(&start_naive)
        .single()
        .unwrap_or_else(|| offset.from_utc_datetime(&start_naive))
        .with_timezone(&Utc);
    let end_utc = offset
        .from_local_datetime(&end_naive)
        .single()
        .unwrap_or_else(|| offset.from_utc_datetime(&end_naive))
        .with_timezone(&Utc);
    (start_utc, end_utc)
}

/// Resolves optional `date`, `from_date`, `to_date` filters into an optional `[start_utc, end_utc)`.
pub fn resolve_date_range_utc(
    date: Option<&str>,
    from_date: Option<&str>,
    to_date: Option<&str>,
    tz: &str,
) -> AppResult<(Option<DateTime<Utc>>, Option<DateTime<Utc>>)> {
    if let Some(d) = date.map(str::trim).filter(|s| !s.is_empty()) {
        let parsed = parse_date_param(d)?;
        let (s, e) = local_date_bounds_utc(parsed, tz);
        return Ok((Some(s), Some(e)));
    }
    let start = match from_date.map(str::trim).filter(|s| !s.is_empty()) {
        Some(f) => Some(local_date_bounds_utc(parse_date_param(f)?, tz).0),
        None => None,
    };
    let end = match to_date.map(str::trim).filter(|s| !s.is_empty()) {
        Some(t) => Some(local_date_bounds_utc(parse_date_param(t)?, tz).1),
        None => None,
    };
    Ok((start, end))
}

pub fn format_invoice_date_prefix(now_utc: DateTime<Utc>, tz: &str) -> String {
    let offset = parse_timezone_offset(tz);
    let local_date = now_utc.with_timezone(&offset).date_naive();
    format!("HD-{}-", local_date.format("%Y%m%d"))
}

pub fn format_shift_date_prefix(now_utc: DateTime<Utc>, tz: &str) -> String {
    let offset = parse_timezone_offset(tz);
    let local_date = now_utc.with_timezone(&offset).date_naive();
    format!("CA-{}-", local_date.format("%Y%m%d"))
}

pub fn format_po_date_prefix(now_utc: DateTime<Utc>, tz: &str) -> String {
    let offset = parse_timezone_offset(tz);
    let local_date = now_utc.with_timezone(&offset).date_naive();
    format!("PN-{}-", local_date.format("%Y%m%d"))
}

pub fn format_stocktake_date_prefix(now_utc: DateTime<Utc>, tz: &str) -> String {
    let offset = parse_timezone_offset(tz);
    let local_date = now_utc.with_timezone(&offset).date_naive();
    format!("KK-{}-", local_date.format("%Y%m%d"))
}

pub fn format_expense_date_prefix(now_utc: DateTime<Utc>, tz: &str) -> String {
    let offset = parse_timezone_offset(tz);
    let local_date = now_utc.with_timezone(&offset).date_naive();
    format!("CP-{}-", local_date.format("%Y%m%d"))
}

pub fn format_qr_request_date_prefix(now_utc: DateTime<Utc>, tz: &str) -> String {
    let offset = parse_timezone_offset(tz);
    let local_date = now_utc.with_timezone(&offset).date_naive();
    format!("QR-{}-", local_date.format("%Y%m%d"))
}

pub fn local_hour_from_utc(dt_utc: DateTime<Utc>, tz: &str) -> u32 {
    use chrono::Timelike;
    let offset = parse_timezone_offset(tz);
    dt_utc.with_timezone(&offset).hour()
}

/// Resolves optional `from` / `to` (`YYYY-MM-DD`) defaulting to `[first_day_of_month, today]`.
pub fn resolve_period_dates(
    from: Option<&str>,
    to: Option<&str>,
    tz: &str,
) -> AppResult<(NaiveDate, NaiveDate, DateTime<Utc>, DateTime<Utc>)> {
    use chrono::Datelike;
    let today = local_today(tz);
    let default_from = NaiveDate::from_ymd_opt(today.year(), today.month(), 1).unwrap_or(today);

    let from_date = match from.map(str::trim).filter(|s| !s.is_empty()) {
        Some(f) => parse_date_param(f)?,
        None => default_from,
    };
    let to_date = match to.map(str::trim).filter(|s| !s.is_empty()) {
        Some(t) => parse_date_param(t)?,
        None => today,
    };
    if from_date > to_date {
        return Err(AppError::BadRequest(format!(
            "Ngày bắt đầu ({}) không được lớn hơn ngày kết thúc ({}).",
            from_date.format("%Y-%m-%d"),
            to_date.format("%Y-%m-%d")
        )));
    }
    if (to_date - from_date).num_days() > 3660 {
        return Err(AppError::BadRequest(
            "Khoảng thời gian báo cáo tối đa là 10 năm.".to_string(),
        ));
    }
    let (start_utc, _) = local_date_bounds_utc(from_date, tz);
    let (_, end_utc) = local_date_bounds_utc(to_date, tz);
    Ok((from_date, to_date, start_utc, end_utc))
}

pub fn local_date_from_utc(now_utc: DateTime<Utc>, tz: &str) -> NaiveDate {
    let offset = parse_timezone_offset(tz);
    now_utc.with_timezone(&offset).date_naive()
}

pub fn local_date_key(dt_utc: DateTime<Utc>, tz: &str) -> String {
    let offset = parse_timezone_offset(tz);
    dt_utc.with_timezone(&offset).format("%Y-%m-%d").to_string()
}

pub fn local_hhmm_from_utc(dt_utc: DateTime<Utc>, tz: &str) -> String {
    let offset = parse_timezone_offset(tz);
    dt_utc.with_timezone(&offset).format("%H:%M").to_string()
}
