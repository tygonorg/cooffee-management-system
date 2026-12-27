use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use sqlx::{PgConnection, Postgres, QueryBuilder, Sqlite, SqliteConnection, Transaction};
use uuid::Uuid;

use crate::{
    db::{DbPool, finance, time},
    error::{AppError, AppResult},
    models::{
        CashLedgerEntry, CashMovementEntry, CloseShiftRequest, CreateCashMovementRequest,
        CreateCashMovementResponse, CurrentShiftResponse, ListShiftsQuery, OpenShiftRequest,
        ShiftDetail, ShiftListResponse, ShiftRow, UserRole, parse_and_total_denominations,
        validate_movement_type, validate_shift_status,
    },
};

struct ShiftComputedTotals {
    total_orders_count: i32,
    total_cash_sales: i64,
    total_cash_refunds: i64,
    total_bank_transfer: i64,
    total_card_sales: i64,
    total_ewallet_sales: i64,
    total_cash_in: i64,
    total_cash_out: i64,
    total_cash_drop: i64,
    expected_cash: i64,
}

const SHIFT_SELECT_BASE: &str = "
    SELECT s.id, s.shift_code, s.status,
           s.opened_by, u1.full_name AS opened_by_name, s.opened_at,
           s.opening_float, s.previous_shift_id, s.opening_note,
           s.closed_by, u2.full_name AS closed_by_name, s.closed_at,
           s.expected_cash, s.actual_cash, s.cash_variance, s.variance_reason,
           s.cash_denominations_json, s.cash_dropped_to_safe, s.next_shift_float,
           s.handover_to_user_id, u3.full_name AS handover_to_user_name, s.handover_verified_at,
           s.total_orders_count, s.total_cash_sales, s.total_cash_refunds,
           s.total_bank_transfer, s.total_card_sales, s.total_ewallet_sales,
           s.total_cash_in, s.total_cash_out, s.total_cash_drop, s.closing_note
    FROM shifts s
    LEFT JOIN users u1 ON u1.id = s.opened_by
    LEFT JOIN users u2 ON u2.id = s.closed_by
    LEFT JOIN users u3 ON u3.id = s.handover_to_user_id
";

impl DbPool {
    pub async fn get_current_shift(&self) -> AppResult<CurrentShiftResponse> {
        let active_id: Option<String> = match self {
            Self::Sqlite(pool) => sqlx::query_scalar(
                "SELECT id FROM shifts WHERE status = 'open' ORDER BY opened_at DESC LIMIT 1",
            )
            .fetch_optional(pool)
            .await?,
            Self::Postgres(pool) => sqlx::query_scalar(
                "SELECT id FROM shifts WHERE status = 'open' ORDER BY opened_at DESC LIMIT 1",
            )
            .fetch_optional(pool)
            .await?,
        };

        let active_shift = match active_id {
            Some(ref id) => Some(self.get_shift_detail(id).await?),
            None => None,
        };

        let last_closed_shift: Option<ShiftRow> = match self {
            Self::Sqlite(pool) => {
                let sql = format!(
                    "{} WHERE s.status = 'closed' ORDER BY s.closed_at DESC, s.opened_at DESC LIMIT 1",
                    SHIFT_SELECT_BASE
                );
                sqlx::query_as::<_, ShiftRow>(&sql)
                    .fetch_optional(pool)
                    .await?
            }
            Self::Postgres(pool) => {
                let sql = format!(
                    "{} WHERE s.status = 'closed' ORDER BY s.closed_at DESC, s.opened_at DESC LIMIT 1",
                    SHIFT_SELECT_BASE
                );
                sqlx::query_as::<_, ShiftRow>(&sql)
                    .fetch_optional(pool)
                    .await?
            }
        };

        let suggested_opening_float = last_closed_shift
            .as_ref()
            .map(|s| s.next_shift_float)
            .unwrap_or(0);

        Ok(CurrentShiftResponse {
            active_shift,
            last_closed_shift,
            suggested_opening_float,
        })
    }

    pub async fn open_shift(
        &self,
        req: OpenShiftRequest,
        actor_id: &str,
        default_timezone: &str,
    ) -> AppResult<ShiftDetail> {
        if req.opening_float < 0 {
            return Err(AppError::BadRequest(
                "Tiền lẻ đầu két không được âm.".to_string(),
            ));
        }

        let settings = self.get_store_settings(default_timezone).await?;
        let now = Utc::now();
        let prefix = time::format_shift_date_prefix(now, &settings.timezone);
        let shift_id = Uuid::new_v4().to_string();
        let opening_note = req.opening_note.trim().to_string();

        match self {
            Self::Sqlite(pool) => {
                let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
                let existing_open: Option<String> = sqlx::query_scalar(
                    "SELECT shift_code FROM shifts WHERE status = 'open' LIMIT 1",
                )
                .fetch_optional(&mut *tx)
                .await?;
                if let Some(code) = existing_open {
                    return Err(AppError::Conflict(format!(
                        "Hiện đã có ca đang mở ({}). Vui lòng chốt ca trước khi mở ca mới.",
                        code
                    )));
                }

                let prev_id: Option<String> = sqlx::query_scalar(
                    "SELECT id FROM shifts WHERE status = 'closed' ORDER BY closed_at DESC, opened_at DESC LIMIT 1",
                )
                .fetch_optional(&mut *tx)
                .await?;

                let shift_code = next_shift_code_sqlite(&mut tx, &prefix).await?;

                sqlx::query(
                    "INSERT INTO shifts (
                        id, shift_code, status, opened_by, opened_at, opening_float,
                        previous_shift_id, opening_note
                    ) VALUES (?, ?, 'open', ?, ?, ?, ?, ?)",
                )
                .bind(&shift_id)
                .bind(&shift_code)
                .bind(actor_id)
                .bind(now)
                .bind(req.opening_float)
                .bind(&prev_id)
                .bind(&opening_note)
                .execute(&mut *tx)
                .await?;

                tx.commit().await?;
            }
            Self::Postgres(pool) => {
                let mut tx = pool.begin().await?;
                sqlx::query("SELECT pg_advisory_xact_lock(71003)")
                    .execute(&mut *tx)
                    .await?;

                let existing_open: Option<String> = sqlx::query_scalar(
                    "SELECT shift_code FROM shifts WHERE status = 'open' LIMIT 1",
                )
                .fetch_optional(&mut *tx)
                .await?;
                if let Some(code) = existing_open {
                    return Err(AppError::Conflict(format!(
                        "Hiện đã có ca đang mở ({}). Vui lòng chốt ca trước khi mở ca mới.",
                        code
                    )));
                }

                let prev_id: Option<String> = sqlx::query_scalar(
                    "SELECT id FROM shifts WHERE status = 'closed' ORDER BY closed_at DESC, opened_at DESC LIMIT 1",
                )
                .fetch_optional(&mut *tx)
                .await?;

                let shift_code = next_shift_code_pg(&mut tx, &prefix).await?;

                sqlx::query(
                    "INSERT INTO shifts (
                        id, shift_code, status, opened_by, opened_at, opening_float,
                        previous_shift_id, opening_note
                    ) VALUES ($1, $2, 'open', $3, $4, $5, $6, $7)",
                )
                .bind(&shift_id)
                .bind(&shift_code)
                .bind(actor_id)
                .bind(now)
                .bind(req.opening_float)
                .bind(&prev_id)
                .bind(&opening_note)
                .execute(&mut *tx)
                .await?;

                tx.commit().await?;
            }
        }

        self.get_shift_detail(&shift_id).await
    }

    pub async fn create_cash_movement(
        &self,
        req: CreateCashMovementRequest,
        actor_id: &str,
    ) -> AppResult<CreateCashMovementResponse> {
        let movement_type = validate_movement_type(&req.movement_type)?;
        if req.amount <= 0 {
            return Err(AppError::BadRequest(
                "Số tiền thu/chi lẻ phải lớn hơn 0.".to_string(),
            ));
        }
        let reason = req.reason.trim().to_string();
        if reason.is_empty() {
            return Err(AppError::BadRequest(
                "Bắt buộc nhập lý do thu/chi lẻ hoặc nộp tiền giữa ca.".to_string(),
            ));
        }

        let approved_by: Option<String> = match req
            .approved_by_pin
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(pin) => {
                let matched = self.find_active_user_by_pin(pin).await.map_err(|_| {
                    AppError::BadRequest("Mã PIN người duyệt không hợp lệ.".to_string())
                })?;
                let user = matched.ok_or_else(|| {
                    AppError::BadRequest(
                        "Mã PIN người duyệt không đúng hoặc tài khoản đã bị khóa.".to_string(),
                    )
                })?;
                let role = UserRole::from_db(&user.role)?;
                if !role.is_management() {
                    return Err(AppError::Forbidden(
                        "Chỉ Chủ quán hoặc Quản lý ca mới có quyền duyệt phiếu thu/chi."
                            .to_string(),
                    ));
                }
                Some(user.id)
            }
            None => None,
        };

        let movement_id = Uuid::new_v4().to_string();
        let now = Utc::now();
        let tx_date = time::local_date_key(
            now,
            &self.get_store_settings("Asia/Ho_Chi_Minh").await?.timezone,
        );

        let shift_id = match self {
            Self::Sqlite(pool) => {
                let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
                let shift_id: String = sqlx::query_scalar(
                    "SELECT id FROM shifts WHERE status = 'open' ORDER BY opened_at DESC LIMIT 1",
                )
                .fetch_optional(&mut *tx)
                .await?
                .ok_or_else(|| {
                    AppError::BadRequest(
                        "Chưa có ca làm việc nào đang mở. Vui lòng mở ca trước khi lập phiếu thu/chi."
                            .to_string(),
                    )
                })?;

                sqlx::query(
                    "INSERT INTO cash_movements (
                        id, shift_id, movement_type, amount, reason, created_by, approved_by, created_at
                    ) VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
                )
                .bind(&movement_id)
                .bind(&shift_id)
                .bind(&movement_type)
                .bind(req.amount)
                .bind(&reason)
                .bind(actor_id)
                .bind(&approved_by)
                .bind(now)
                .execute(&mut *tx)
                .await?;

                if movement_type == "cash_drop" {
                    finance::record_shift_cash_drop_sqlite(
                        &mut tx,
                        req.amount,
                        &movement_id,
                        &format!("Nộp tiền giữa ca: {}", reason),
                        &tx_date,
                        actor_id,
                        now,
                    )
                    .await?;
                }

                tx.commit().await?;
                shift_id
            }
            Self::Postgres(pool) => {
                let mut tx = pool.begin().await?;
                sqlx::query("SELECT pg_advisory_xact_lock(71003)")
                    .execute(&mut *tx)
                    .await?;
                if movement_type == "cash_drop" {
                    sqlx::query("SELECT pg_advisory_xact_lock(71006)")
                        .execute(&mut *tx)
                        .await?;
                }

                let shift_id: String = sqlx::query_scalar(
                    "SELECT id FROM shifts WHERE status = 'open' ORDER BY opened_at DESC LIMIT 1",
                )
                .fetch_optional(&mut *tx)
                .await?
                .ok_or_else(|| {
                    AppError::BadRequest(
                        "Chưa có ca làm việc nào đang mở. Vui lòng mở ca trước khi lập phiếu thu/chi."
                            .to_string(),
                    )
                })?;

                sqlx::query(
                    "INSERT INTO cash_movements (
                        id, shift_id, movement_type, amount, reason, created_by, approved_by, created_at
                    ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
                )
                .bind(&movement_id)
                .bind(&shift_id)
                .bind(&movement_type)
                .bind(req.amount)
                .bind(&reason)
                .bind(actor_id)
                .bind(&approved_by)
                .bind(now)
                .execute(&mut *tx)
                .await?;

                if movement_type == "cash_drop" {
                    finance::record_shift_cash_drop_pg(
                        &mut tx,
                        req.amount,
                        &movement_id,
                        &format!("Nộp tiền giữa ca: {}", reason),
                        &tx_date,
                        actor_id,
                        now,
                    )
                    .await?;
                }

                tx.commit().await?;
                shift_id
            }
        };

        let shift = self.get_shift_detail(&shift_id).await?;
        let movement = shift
            .cash_movements
            .iter()
            .find(|m| m.id == movement_id)
            .cloned()
            .ok_or(AppError::Internal(
                "Không thể tải lại phiếu thu/chi vừa tạo.".to_string(),
            ))?;

        Ok(CreateCashMovementResponse { movement, shift })
    }

    pub async fn close_current_shift(
        &self,
        req: CloseShiftRequest,
        actor_id: &str,
    ) -> AppResult<ShiftDetail> {
        let has_denoms = req
            .denominations
            .as_ref()
            .map(|m| !m.is_empty())
            .unwrap_or(false);

        let (normalized_denoms, actual_cash) = if has_denoms {
            let map = req.denominations.as_ref().unwrap();
            let (norm, denom_total) = parse_and_total_denominations(map)?;
            if let Some(explicit_actual) = req.actual_cash {
                if explicit_actual != denom_total {
                    return Err(AppError::BadRequest(format!(
                        "Tổng tiền thực đếm ({}₫) không khớp tổng bảng mệnh giá VNĐ ({}₫).",
                        explicit_actual, denom_total
                    )));
                }
            }
            (norm, denom_total)
        } else if let Some(explicit_actual) = req.actual_cash {
            (BTreeMap::new(), explicit_actual)
        } else {
            return Err(AppError::BadRequest(
                "Vui lòng nhập bảng kiểm đếm mệnh giá VNĐ hoặc tổng tiền mặt thực đếm.".to_string(),
            ));
        };

        if actual_cash < 0 {
            return Err(AppError::BadRequest(
                "Tiền mặt thực đếm không được âm.".to_string(),
            ));
        }
        if req.cash_dropped_to_safe < 0 || req.next_shift_float < 0 {
            return Err(AppError::BadRequest(
                "Tiền rút nộp chủ và tiền đầu két ca sau không được âm.".to_string(),
            ));
        }
        if req.cash_dropped_to_safe.saturating_add(req.next_shift_float) != actual_cash {
            return Err(AppError::BadRequest(format!(
                "Tiền rút nộp chủ ({}₫) + Tiền giữ lại đầu két ca sau ({}₫) phải bằng Tiền mặt thực đếm ({}₫).",
                req.cash_dropped_to_safe, req.next_shift_float, actual_cash
            )));
        }

        let now = Utc::now();
        let (handover_to_user_id, handover_verified_at) = match req
            .handover_to_pin
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(pin) => {
                // Return 400/403 instead of 401 so the cashier's active session isn't logged out on a typo.
                let matched = self.find_active_user_by_pin(pin).await.map_err(|_| {
                    AppError::BadRequest(
                        "Mã PIN người nhận ca phải gồm 4–6 chữ số (0–9).".to_string(),
                    )
                })?;
                let receiver = matched.ok_or_else(|| {
                    AppError::BadRequest(
                        "Mã PIN bàn giao không hợp lệ hoặc tài khoản đã bị khóa.".to_string(),
                    )
                })?;
                let role = UserRole::from_db(&receiver.role)?;
                if !matches!(role, UserRole::Admin | UserRole::Manager | UserRole::Cashier) {
                    return Err(AppError::Forbidden(
                        "Chỉ Admin, Quản lý ca hoặc Thu ngân mới được xác nhận bàn giao ca."
                            .to_string(),
                    ));
                }
                (Some(receiver.id), Some(now))
            }
            None => (None, None),
        };

        let variance_reason = req.variance_reason.trim().to_string();
        let closing_note = req.closing_note.trim().to_string();
        let denom_json = serde_json::to_string(&normalized_denoms)
            .map_err(|e| AppError::Internal(format!("Lỗi lưu bảng mệnh giá: {}", e)))?;
        let tx_date = time::local_date_key(
            now,
            &self.get_store_settings("Asia/Ho_Chi_Minh").await?.timezone,
        );

        let closed_shift_id = match self {
            Self::Sqlite(pool) => {
                let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
                let (shift_id, opening_float): (String, i64) = sqlx::query_as(
                    "SELECT id, opening_float FROM shifts WHERE status = 'open' ORDER BY opened_at DESC LIMIT 1",
                )
                .fetch_optional(&mut *tx)
                .await?
                .ok_or_else(|| {
                    AppError::BadRequest("Hiện không có ca làm việc nào đang mở để chốt.".to_string())
                })?;

                let totals =
                    compute_shift_totals_sqlite(&mut tx, &shift_id, opening_float).await?;
                let variance = actual_cash - totals.expected_cash;
                if variance != 0 && variance_reason.is_empty() {
                    return Err(AppError::BadRequest(format!(
                        "Tiền két chênh lệch {}₫ so với lý thuyết ({}₫). Bắt buộc nhập lý do giải trình.",
                        variance, totals.expected_cash
                    )));
                }

                sqlx::query(
                    "UPDATE shifts
                     SET status = 'closed',
                         closed_by = ?,
                         closed_at = ?,
                         expected_cash = ?,
                         actual_cash = ?,
                         cash_variance = ?,
                         variance_reason = ?,
                         cash_denominations_json = ?,
                         cash_dropped_to_safe = ?,
                         next_shift_float = ?,
                         handover_to_user_id = ?,
                         handover_verified_at = ?,
                         total_orders_count = ?,
                         total_cash_sales = ?,
                         total_cash_refunds = ?,
                         total_bank_transfer = ?,
                         total_card_sales = ?,
                         total_ewallet_sales = ?,
                         total_cash_in = ?,
                         total_cash_out = ?,
                         total_cash_drop = ?,
                         closing_note = ?
                     WHERE id = ?",
                )
                .bind(actor_id)
                .bind(now)
                .bind(totals.expected_cash)
                .bind(actual_cash)
                .bind(variance)
                .bind(&variance_reason)
                .bind(&denom_json)
                .bind(req.cash_dropped_to_safe)
                .bind(req.next_shift_float)
                .bind(&handover_to_user_id)
                .bind(handover_verified_at)
                .bind(totals.total_orders_count)
                .bind(totals.total_cash_sales)
                .bind(totals.total_cash_refunds)
                .bind(totals.total_bank_transfer)
                .bind(totals.total_card_sales)
                .bind(totals.total_ewallet_sales)
                .bind(totals.total_cash_in)
                .bind(totals.total_cash_out)
                .bind(totals.total_cash_drop)
                .bind(&closing_note)
                .bind(&shift_id)
                .execute(&mut *tx)
                .await?;

                if req.cash_dropped_to_safe > 0 {
                    finance::record_shift_cash_drop_sqlite(
                        &mut tx,
                        req.cash_dropped_to_safe,
                        &shift_id,
                        "Nộp tiền mặt chốt ca về quỹ tổng",
                        &tx_date,
                        actor_id,
                        now,
                    )
                    .await?;
                }

                tx.commit().await?;
                shift_id
            }
            Self::Postgres(pool) => {
                let mut tx = pool.begin().await?;
                // Consistent lock order: 71002 (cash_ledger) -> 71003 (shifts) -> 71006 (finance)
                sqlx::query("SELECT pg_advisory_xact_lock(71002)")
                    .execute(&mut *tx)
                    .await?;
                sqlx::query("SELECT pg_advisory_xact_lock(71003)")
                    .execute(&mut *tx)
                    .await?;
                if req.cash_dropped_to_safe > 0 {
                    sqlx::query("SELECT pg_advisory_xact_lock(71006)")
                        .execute(&mut *tx)
                        .await?;
                }

                let (shift_id, opening_float): (String, i64) = sqlx::query_as(
                    "SELECT id, opening_float FROM shifts WHERE status = 'open' ORDER BY opened_at DESC LIMIT 1",
                )
                .fetch_optional(&mut *tx)
                .await?
                .ok_or_else(|| {
                    AppError::BadRequest("Hiện không có ca làm việc nào đang mở để chốt.".to_string())
                })?;

                let totals = compute_shift_totals_pg(&mut tx, &shift_id, opening_float).await?;
                let variance = actual_cash - totals.expected_cash;
                if variance != 0 && variance_reason.is_empty() {
                    return Err(AppError::BadRequest(format!(
                        "Tiền két chênh lệch {}₫ so với lý thuyết ({}₫). Bắt buộc nhập lý do giải trình.",
                        variance, totals.expected_cash
                    )));
                }

                sqlx::query(
                    "UPDATE shifts
                     SET status = 'closed',
                         closed_by = $1,
                         closed_at = $2,
                         expected_cash = $3,
                         actual_cash = $4,
                         cash_variance = $5,
                         variance_reason = $6,
                         cash_denominations_json = $7,
                         cash_dropped_to_safe = $8,
                         next_shift_float = $9,
                         handover_to_user_id = $10,
                         handover_verified_at = $11,
                         total_orders_count = $12,
                         total_cash_sales = $13,
                         total_cash_refunds = $14,
                         total_bank_transfer = $15,
                         total_card_sales = $16,
                         total_ewallet_sales = $17,
                         total_cash_in = $18,
                         total_cash_out = $19,
                         total_cash_drop = $20,
                         closing_note = $21
                     WHERE id = $22",
                )
                .bind(actor_id)
                .bind(now)
                .bind(totals.expected_cash)
                .bind(actual_cash)
                .bind(variance)
                .bind(&variance_reason)
                .bind(&denom_json)
                .bind(req.cash_dropped_to_safe)
                .bind(req.next_shift_float)
                .bind(&handover_to_user_id)
                .bind(handover_verified_at)
                .bind(totals.total_orders_count)
                .bind(totals.total_cash_sales)
                .bind(totals.total_cash_refunds)
                .bind(totals.total_bank_transfer)
                .bind(totals.total_card_sales)
                .bind(totals.total_ewallet_sales)
                .bind(totals.total_cash_in)
                .bind(totals.total_cash_out)
                .bind(totals.total_cash_drop)
                .bind(&closing_note)
                .bind(&shift_id)
                .execute(&mut *tx)
                .await?;

                if req.cash_dropped_to_safe > 0 {
                    finance::record_shift_cash_drop_pg(
                        &mut tx,
                        req.cash_dropped_to_safe,
                        &shift_id,
                        "Nộp tiền mặt chốt ca về quỹ tổng",
                        &tx_date,
                        actor_id,
                        now,
                    )
                    .await?;
                }

                tx.commit().await?;
                shift_id
            }
        };

        self.get_shift_detail(&closed_shift_id).await
    }

    pub async fn get_shift_detail(&self, id: &str) -> AppResult<ShiftDetail> {
        let (shift, ledger_entries, movements) = match self {
            Self::Sqlite(pool) => {
                let sql = format!("{} WHERE s.id = ?", SHIFT_SELECT_BASE);
                let mut shift = sqlx::query_as::<_, ShiftRow>(&sql)
                    .bind(id)
                    .fetch_optional(pool)
                    .await?
                    .ok_or(AppError::NotFound)?;

                let ledger_entries = sqlx::query_as::<_, CashLedgerEntry>(
                    "SELECT c.id, c.order_id, c.invoice_number, c.payment_id, c.shift_id, c.entry_type,
                            c.cash_due, c.cash_received, c.change_given, c.net_cash_delta, c.running_balance,
                            c.cashier_id, u.full_name AS cashier_name, c.note, c.created_at
                     FROM cash_ledger c
                     LEFT JOIN users u ON u.id = c.cashier_id
                     WHERE c.shift_id = ?
                     ORDER BY c.created_at ASC, c.id ASC",
                )
                .bind(id)
                .fetch_all(pool)
                .await?;

                let movements = sqlx::query_as::<_, CashMovementEntry>(
                    "SELECT m.id, m.shift_id, m.movement_type, m.amount, m.reason,
                            m.created_by, u1.full_name AS created_by_name,
                            m.approved_by, u2.full_name AS approved_by_name, m.created_at
                     FROM cash_movements m
                     LEFT JOIN users u1 ON u1.id = m.created_by
                     LEFT JOIN users u2 ON u2.id = m.approved_by
                     WHERE m.shift_id = ?
                     ORDER BY m.created_at ASC, m.id ASC",
                )
                .bind(id)
                .fetch_all(pool)
                .await?;

                if shift.status == "open" {
                    let mut conn = pool.acquire().await?;
                    let totals = compute_shift_totals_sqlite_exec(&mut *conn, id, shift.opening_float).await?;
                    apply_computed_totals(&mut shift, totals);
                }

                (shift, ledger_entries, movements)
            }
            Self::Postgres(pool) => {
                let sql = format!("{} WHERE s.id = $1", SHIFT_SELECT_BASE);
                let mut shift = sqlx::query_as::<_, ShiftRow>(&sql)
                    .bind(id)
                    .fetch_optional(pool)
                    .await?
                    .ok_or(AppError::NotFound)?;

                let ledger_entries = sqlx::query_as::<_, CashLedgerEntry>(
                    "SELECT c.id, c.order_id, c.invoice_number, c.payment_id, c.shift_id, c.entry_type,
                            c.cash_due, c.cash_received, c.change_given, c.net_cash_delta, c.running_balance,
                            c.cashier_id, u.full_name AS cashier_name, c.note, c.created_at
                     FROM cash_ledger c
                     LEFT JOIN users u ON u.id = c.cashier_id
                     WHERE c.shift_id = $1
                     ORDER BY c.created_at ASC, c.id ASC",
                )
                .bind(id)
                .fetch_all(pool)
                .await?;

                let movements = sqlx::query_as::<_, CashMovementEntry>(
                    "SELECT m.id, m.shift_id, m.movement_type, m.amount, m.reason,
                            m.created_by, u1.full_name AS created_by_name,
                            m.approved_by, u2.full_name AS approved_by_name, m.created_at
                     FROM cash_movements m
                     LEFT JOIN users u1 ON u1.id = m.created_by
                     LEFT JOIN users u2 ON u2.id = m.approved_by
                     WHERE m.shift_id = $1
                     ORDER BY m.created_at ASC, m.id ASC",
                )
                .bind(id)
                .fetch_all(pool)
                .await?;

                if shift.status == "open" {
                    let mut conn = pool.acquire().await?;
                    let totals = compute_shift_totals_pg_exec(&mut *conn, id, shift.opening_float).await?;
                    apply_computed_totals(&mut shift, totals);
                }

                (shift, ledger_entries, movements)
            }
        };

        let denominations: BTreeMap<String, i64> =
            serde_json::from_str(&shift.cash_denominations_json).unwrap_or_default();

        Ok(ShiftDetail {
            shift,
            denominations,
            cash_ledger_entries: ledger_entries,
            cash_movements: movements,
        })
    }

    pub async fn list_shifts(
        &self,
        query: &ListShiftsQuery,
        default_timezone: &str,
    ) -> AppResult<ShiftListResponse> {
        let page = query.page.unwrap_or(1).max(1);
        let page_size = query.page_size.unwrap_or(20).clamp(1, 100);
        let offset = (page - 1).saturating_mul(page_size);

        let status_filter = match query.status.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(s) => Some(validate_shift_status(s)?),
            None => None,
        };

        let (start_utc, end_utc) = time::resolve_date_range_utc(
            query.date.as_deref(),
            query.from_date.as_deref(),
            query.to_date.as_deref(),
            default_timezone,
        )?;

        let (mut items, total) = match self {
            Self::Sqlite(pool) => {
                let mut count_qb: QueryBuilder<Sqlite> =
                    QueryBuilder::new("SELECT CAST(COUNT(*) AS BIGINT) FROM shifts s WHERE 1=1");
                push_shift_filters_sqlite(
                    &mut count_qb,
                    status_filter.as_deref(),
                    query.opened_by.as_deref(),
                    start_utc,
                    end_utc,
                );
                let total: i64 = count_qb.build_query_scalar().fetch_one(pool).await?;

                let mut qb: QueryBuilder<Sqlite> = QueryBuilder::new(SHIFT_SELECT_BASE);
                qb.push(" WHERE 1=1");
                push_shift_filters_sqlite(
                    &mut qb,
                    status_filter.as_deref(),
                    query.opened_by.as_deref(),
                    start_utc,
                    end_utc,
                );
                qb.push(" ORDER BY s.opened_at DESC, s.shift_code DESC LIMIT ")
                    .push_bind(page_size)
                    .push(" OFFSET ")
                    .push_bind(offset);

                let mut rows = qb.build_query_as::<ShiftRow>().fetch_all(pool).await?;
                if rows.iter().any(|r| r.status == "open") {
                    let mut conn = pool.acquire().await?;
                    for row in &mut rows {
                        if row.status == "open" {
                            let totals = compute_shift_totals_sqlite_exec(
                                &mut conn,
                                &row.id,
                                row.opening_float,
                            )
                            .await?;
                            apply_computed_totals(row, totals);
                        }
                    }
                }
                (rows, total)
            }
            Self::Postgres(pool) => {
                let mut count_qb: QueryBuilder<Postgres> =
                    QueryBuilder::new("SELECT CAST(COUNT(*) AS BIGINT) FROM shifts s WHERE 1=1");
                push_shift_filters_pg(
                    &mut count_qb,
                    status_filter.as_deref(),
                    query.opened_by.as_deref(),
                    start_utc,
                    end_utc,
                );
                let total: i64 = count_qb.build_query_scalar().fetch_one(pool).await?;

                let mut qb: QueryBuilder<Postgres> = QueryBuilder::new(SHIFT_SELECT_BASE);
                qb.push(" WHERE 1=1");
                push_shift_filters_pg(
                    &mut qb,
                    status_filter.as_deref(),
                    query.opened_by.as_deref(),
                    start_utc,
                    end_utc,
                );
                qb.push(" ORDER BY s.opened_at DESC, s.shift_code DESC LIMIT ")
                    .push_bind(page_size)
                    .push(" OFFSET ")
                    .push_bind(offset);

                let mut rows = qb.build_query_as::<ShiftRow>().fetch_all(pool).await?;
                if rows.iter().any(|r| r.status == "open") {
                    let mut conn = pool.acquire().await?;
                    for row in &mut rows {
                        if row.status == "open" {
                            let totals =
                                compute_shift_totals_pg_exec(&mut conn, &row.id, row.opening_float)
                                    .await?;
                            apply_computed_totals(row, totals);
                        }
                    }
                }
                (rows, total)
            }
        };

        // Ensure ordering stays consistent even if live fields updated
        items.shrink_to_fit();

        let total_pages = if total == 0 {
            1
        } else {
            (total + page_size - 1) / page_size
        };

        Ok(ShiftListResponse {
            items,
            total,
            page,
            page_size,
            total_pages,
        })
    }
}

fn apply_computed_totals(shift: &mut ShiftRow, totals: ShiftComputedTotals) {
    shift.total_orders_count = totals.total_orders_count;
    shift.total_cash_sales = totals.total_cash_sales;
    shift.total_cash_refunds = totals.total_cash_refunds;
    shift.total_bank_transfer = totals.total_bank_transfer;
    shift.total_card_sales = totals.total_card_sales;
    shift.total_ewallet_sales = totals.total_ewallet_sales;
    shift.total_cash_in = totals.total_cash_in;
    shift.total_cash_out = totals.total_cash_out;
    shift.total_cash_drop = totals.total_cash_drop;
    shift.expected_cash = totals.expected_cash;
}

async fn next_shift_code_sqlite(
    tx: &mut Transaction<'_, Sqlite>,
    prefix: &str,
) -> AppResult<String> {
    let pattern = format!("{}%", prefix);
    let last: Option<String> = sqlx::query_scalar(
        "SELECT shift_code FROM shifts WHERE shift_code LIKE ? ORDER BY shift_code DESC LIMIT 1",
    )
    .bind(&pattern)
    .fetch_optional(&mut **tx)
    .await?;

    let next_seq = last
        .as_deref()
        .and_then(|s| s.strip_prefix(prefix))
        .and_then(|num| num.parse::<u64>().ok())
        .unwrap_or(0)
        + 1;
    Ok(format!("{}{:02}", prefix, next_seq))
}

async fn next_shift_code_pg(
    tx: &mut Transaction<'_, Postgres>,
    prefix: &str,
) -> AppResult<String> {
    let pattern = format!("{}%", prefix);
    let last: Option<String> = sqlx::query_scalar(
        "SELECT shift_code FROM shifts WHERE shift_code LIKE $1 ORDER BY shift_code DESC LIMIT 1",
    )
    .bind(&pattern)
    .fetch_optional(&mut **tx)
    .await?;

    let next_seq = last
        .as_deref()
        .and_then(|s| s.strip_prefix(prefix))
        .and_then(|num| num.parse::<u64>().ok())
        .unwrap_or(0)
        + 1;
    Ok(format!("{}{:02}", prefix, next_seq))
}

async fn compute_shift_totals_sqlite(
    tx: &mut Transaction<'_, Sqlite>,
    shift_id: &str,
    opening_float: i64,
) -> AppResult<ShiftComputedTotals> {
    compute_shift_totals_sqlite_exec(&mut **tx, shift_id, opening_float).await
}

async fn compute_shift_totals_sqlite_exec(
    exec: &mut SqliteConnection,
    shift_id: &str,
    opening_float: i64,
) -> AppResult<ShiftComputedTotals> {
    let (total_cash_sales, total_cash_refunds): (i64, i64) = sqlx::query_as(
        "SELECT
            CAST(COALESCE(SUM(CASE WHEN entry_type = 'sale_cash' THEN net_cash_delta ELSE 0 END), 0) AS BIGINT),
            CAST(COALESCE(SUM(CASE WHEN entry_type = 'refund_cash' THEN ABS(net_cash_delta) ELSE 0 END), 0) AS BIGINT)
         FROM cash_ledger WHERE shift_id = ?",
    )
    .bind(shift_id)
    .fetch_one(&mut *exec)
    .await?;

    let (total_orders_count, total_bank_transfer, total_card_sales, total_ewallet_sales): (
        i64,
        i64,
        i64,
        i64,
    ) = sqlx::query_as(
        "SELECT
            CAST(COUNT(DISTINCT order_id) AS BIGINT),
            CAST(COALESCE(SUM(CASE WHEN method = 'bank_transfer' THEN amount ELSE 0 END), 0) AS BIGINT),
            CAST(COALESCE(SUM(CASE WHEN method = 'card' THEN amount ELSE 0 END), 0) AS BIGINT),
            CAST(COALESCE(SUM(CASE WHEN method = 'ewallet' THEN amount ELSE 0 END), 0) AS BIGINT)
         FROM payments WHERE shift_id = ?",
    )
    .bind(shift_id)
    .fetch_one(&mut *exec)
    .await?;

    let (total_cash_in, total_cash_out, total_cash_drop): (i64, i64, i64) = sqlx::query_as(
        "SELECT
            CAST(COALESCE(SUM(CASE WHEN movement_type = 'cash_in' THEN amount ELSE 0 END), 0) AS BIGINT),
            CAST(COALESCE(SUM(CASE WHEN movement_type = 'cash_out' THEN amount ELSE 0 END), 0) AS BIGINT),
            CAST(COALESCE(SUM(CASE WHEN movement_type = 'cash_drop' THEN amount ELSE 0 END), 0) AS BIGINT)
         FROM cash_movements WHERE shift_id = ?",
    )
    .bind(shift_id)
    .fetch_one(&mut *exec)
    .await?;

    let expected_cash = opening_float + total_cash_sales - total_cash_refunds + total_cash_in
        - total_cash_out
        - total_cash_drop;

    Ok(ShiftComputedTotals {
        total_orders_count: total_orders_count as i32,
        total_cash_sales,
        total_cash_refunds,
        total_bank_transfer,
        total_card_sales,
        total_ewallet_sales,
        total_cash_in,
        total_cash_out,
        total_cash_drop,
        expected_cash,
    })
}

async fn compute_shift_totals_pg(
    tx: &mut Transaction<'_, Postgres>,
    shift_id: &str,
    opening_float: i64,
) -> AppResult<ShiftComputedTotals> {
    compute_shift_totals_pg_exec(&mut **tx, shift_id, opening_float).await
}

async fn compute_shift_totals_pg_exec(
    exec: &mut PgConnection,
    shift_id: &str,
    opening_float: i64,
) -> AppResult<ShiftComputedTotals> {
    let (total_cash_sales, total_cash_refunds): (i64, i64) = sqlx::query_as(
        "SELECT
            CAST(COALESCE(SUM(CASE WHEN entry_type = 'sale_cash' THEN net_cash_delta ELSE 0 END), 0) AS BIGINT),
            CAST(COALESCE(SUM(CASE WHEN entry_type = 'refund_cash' THEN ABS(net_cash_delta) ELSE 0 END), 0) AS BIGINT)
         FROM cash_ledger WHERE shift_id = $1",
    )
    .bind(shift_id)
    .fetch_one(&mut *exec)
    .await?;

    let (total_orders_count, total_bank_transfer, total_card_sales, total_ewallet_sales): (
        i64,
        i64,
        i64,
        i64,
    ) = sqlx::query_as(
        "SELECT
            CAST(COUNT(DISTINCT order_id) AS BIGINT),
            CAST(COALESCE(SUM(CASE WHEN method = 'bank_transfer' THEN amount ELSE 0 END), 0) AS BIGINT),
            CAST(COALESCE(SUM(CASE WHEN method = 'card' THEN amount ELSE 0 END), 0) AS BIGINT),
            CAST(COALESCE(SUM(CASE WHEN method = 'ewallet' THEN amount ELSE 0 END), 0) AS BIGINT)
         FROM payments WHERE shift_id = $1",
    )
    .bind(shift_id)
    .fetch_one(&mut *exec)
    .await?;

    let (total_cash_in, total_cash_out, total_cash_drop): (i64, i64, i64) = sqlx::query_as(
        "SELECT
            CAST(COALESCE(SUM(CASE WHEN movement_type = 'cash_in' THEN amount ELSE 0 END), 0) AS BIGINT),
            CAST(COALESCE(SUM(CASE WHEN movement_type = 'cash_out' THEN amount ELSE 0 END), 0) AS BIGINT),
            CAST(COALESCE(SUM(CASE WHEN movement_type = 'cash_drop' THEN amount ELSE 0 END), 0) AS BIGINT)
         FROM cash_movements WHERE shift_id = $1",
    )
    .bind(shift_id)
    .fetch_one(&mut *exec)
    .await?;

    let expected_cash = opening_float + total_cash_sales - total_cash_refunds + total_cash_in
        - total_cash_out
        - total_cash_drop;

    Ok(ShiftComputedTotals {
        total_orders_count: total_orders_count as i32,
        total_cash_sales,
        total_cash_refunds,
        total_bank_transfer,
        total_card_sales,
        total_ewallet_sales,
        total_cash_in,
        total_cash_out,
        total_cash_drop,
        expected_cash,
    })
}

fn push_shift_filters_sqlite<'a>(
    qb: &mut QueryBuilder<'a, Sqlite>,
    status: Option<&'a str>,
    opened_by: Option<&'a str>,
    start_utc: Option<DateTime<Utc>>,
    end_utc: Option<DateTime<Utc>>,
) {
    if let Some(st) = status {
        qb.push(" AND s.status = ").push_bind(st);
    }
    if let Some(uid) = opened_by.map(str::trim).filter(|s| !s.is_empty()) {
        qb.push(" AND s.opened_by = ").push_bind(uid);
    }
    if let Some(s) = start_utc {
        qb.push(" AND s.opened_at >= ").push_bind(s);
    }
    if let Some(e) = end_utc {
        qb.push(" AND s.opened_at < ").push_bind(e);
    }
}

fn push_shift_filters_pg<'a>(
    qb: &mut QueryBuilder<'a, Postgres>,
    status: Option<&'a str>,
    opened_by: Option<&'a str>,
    start_utc: Option<DateTime<Utc>>,
    end_utc: Option<DateTime<Utc>>,
) {
    if let Some(st) = status {
        qb.push(" AND s.status = ").push_bind(st);
    }
    if let Some(uid) = opened_by.map(str::trim).filter(|s| !s.is_empty()) {
        qb.push(" AND s.opened_by = ").push_bind(uid);
    }
    if let Some(s) = start_utc {
        qb.push(" AND s.opened_at >= ").push_bind(s);
    }
    if let Some(e) = end_utc {
        qb.push(" AND s.opened_at < ").push_bind(e);
    }
}
