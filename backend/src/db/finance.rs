use std::collections::HashMap;

use chrono::{DateTime, Datelike, NaiveDate, Utc};
use sqlx::{FromRow, Postgres, Sqlite, Transaction};
use uuid::Uuid;

use crate::{
    db::{DbPool, time},
    error::{AppError, AppResult},
    models::{
        CreateExpenseCategoryRequest, CreateExpenseRequest, ExpenseCategory, ExpenseListResponse,
        ExpenseRow, FinancialTransactionListResponse, FinancialTransactionRow, FundAccount,
        ListExpensesQuery, ListFinancialTransactionsQuery, ManualTransactionRequest,
        PnlDailyPoint, PnlExpenseBreakdownItem, PnlStatementResponse, TransferFundRequest,
        TransferFundResponse, UpdateExpenseRequest, allocate_expense_to_range, round_pct_1dp,
        validate_cost_type, validate_expense_recurrence, validate_fund_category,
        validate_fund_tx_type, validate_manual_tx_type,
    },
};

#[derive(Debug, FromRow)]
struct PaidOrderPnlRow {
    id: String,
    paid_at: DateTime<Utc>,
    subtotal: i64,
    discount_amount: i64,
    promotion_discount_amount: i64,
    points_discount_amount: i64,
    vat_amount: i64,
}

#[derive(Debug, FromRow)]
struct RefundedOrderPnlRow {
    effective_at: DateTime<Utc>,
    total_amount: i64,
}

#[derive(Debug, FromRow)]
struct WasteTxPnlRow {
    created_at: DateTime<Utc>,
    total_cost: i64,
}

#[derive(Debug, FromRow)]
struct ExpensePnlRow {
    category_id: String,
    category_code: String,
    category_name: String,
    cost_type: String,
    expense_date: String,
    amount: i64,
    amortize_months: i32,
}

#[derive(Debug, FromRow)]
struct ExpenseRecordRaw {
    expense_code: String,
    category_id: String,
    fund_account_id: Option<String>,
    title: String,
    amount: i64,
    cost_type: String,
    expense_date: String,
    is_recurring: bool,
    recurrence_day: Option<i32>,
    amortize_months: i32,
    note: String,
}

impl DbPool {
    /// Seeds Phase 5 default Vietnamese fund accounts, 8 expense categories, and demo staff profiles.
    /// Completely idempotent and safe to run multiple times.
    pub async fn seed_demo_phase5_if_empty(&self) -> AppResult<bool> {
        let now = Utc::now();
        let mut seeded_any = false;

        // 1. Fund accounts (4 default accounts)
        let fund_count: i64 = match self {
            Self::Sqlite(pool) => {
                sqlx::query_scalar("SELECT CAST(COUNT(*) AS BIGINT) FROM fund_accounts")
                    .fetch_one(pool)
                    .await?
            }
            Self::Postgres(pool) => {
                sqlx::query_scalar("SELECT CAST(COUNT(*) AS BIGINT) FROM fund_accounts")
                    .fetch_one(pool)
                    .await?
            }
        };
        if fund_count == 0 {
            let defaults: &[(&str, &str, &str, i64, &str)] = &[
                (
                    "CASH_DRAWER",
                    "Két tiền mặt tại quầy",
                    "cash_drawer",
                    2_000_000,
                    "Tiền lẻ đầu két & giao dịch tiền mặt tại quầy POS",
                ),
                (
                    "MAIN_CASH",
                    "Quỹ tiền mặt tổng",
                    "main_cash",
                    20_000_000,
                    "Két sắt / quỹ tiền mặt tổng của chủ quán",
                ),
                (
                    "BANK_ACCOUNT",
                    "Tài khoản ngân hàng VietQR",
                    "bank_account",
                    50_000_000,
                    "Tài khoản nhận chuyển khoản VietQR & chi trả NCC",
                ),
                (
                    "EWALLET_DELIVERY",
                    "Ví điện tử & Sàn giao hàng",
                    "ewallet",
                    5_000_000,
                    "Tiền thẻ, ví điện tử và đối soát sàn GrabFood/ShopeeFood",
                ),
            ];
            for (code, name, acc_type, opening, notes) in defaults {
                let id = Uuid::new_v4().to_string();
                match self {
                    Self::Sqlite(pool) => {
                        sqlx::query(
                            "INSERT OR IGNORE INTO fund_accounts (
                                id, code, name, account_type, opening_balance, current_balance,
                                is_active, notes, created_at, updated_at
                            ) VALUES (?, ?, ?, ?, ?, ?, 1, ?, ?, ?)",
                        )
                        .bind(&id)
                        .bind(*code)
                        .bind(*name)
                        .bind(*acc_type)
                        .bind(*opening)
                        .bind(*opening)
                        .bind(*notes)
                        .bind(now)
                        .bind(now)
                        .execute(pool)
                        .await?;
                    }
                    Self::Postgres(pool) => {
                        sqlx::query(
                            "INSERT INTO fund_accounts (
                                id, code, name, account_type, opening_balance, current_balance,
                                is_active, notes, created_at, updated_at
                            ) VALUES ($1, $2, $3, $4, $5, $6, TRUE, $7, $8, $9)
                            ON CONFLICT (code) DO NOTHING",
                        )
                        .bind(&id)
                        .bind(*code)
                        .bind(*name)
                        .bind(*acc_type)
                        .bind(*opening)
                        .bind(*opening)
                        .bind(*notes)
                        .bind(now)
                        .bind(now)
                        .execute(pool)
                        .await?;
                    }
                }
            }
            seeded_any = true;
            tracing::info!("Đã khởi tạo 4 tài khoản quỹ mẫu (CASH_DRAWER, MAIN_CASH, BANK_ACCOUNT, EWALLET_DELIVERY)");
        }

        // 2. Expense categories (8 standard F&B categories: 4 fixed + 4 variable)
        let cat_count: i64 = match self {
            Self::Sqlite(pool) => {
                sqlx::query_scalar("SELECT CAST(COUNT(*) AS BIGINT) FROM expense_categories")
                    .fetch_one(pool)
                    .await?
            }
            Self::Postgres(pool) => {
                sqlx::query_scalar("SELECT CAST(COUNT(*) AS BIGINT) FROM expense_categories")
                    .fetch_one(pool)
                    .await?
            }
        };
        if cat_count == 0 {
            let categories: &[(&str, &str, &str, i32)] = &[
                ("RENT", "Mặt bằng", "fixed", 1),
                ("FIXED_SALARY", "Lương cứng", "fixed", 2),
                ("INTERNET_SOFTWARE", "Internet & Phần mềm", "fixed", 3),
                ("DEPRECIATION", "Khấu hao máy pha", "fixed", 4),
                ("UTILITIES", "Điện & Nước", "variable", 5),
                ("MARKETING", "Marketing", "variable", 6),
                ("PACKAGING_SUPPLIES", "Bao bì & Vật tư phụ", "variable", 7),
                ("MAINTENANCE", "Bảo trì & Sửa chữa", "variable", 8),
            ];
            for (code, name, cost_type, sort_order) in categories {
                let id = Uuid::new_v4().to_string();
                match self {
                    Self::Sqlite(pool) => {
                        sqlx::query(
                            "INSERT OR IGNORE INTO expense_categories (
                                id, code, name, cost_type, is_active, sort_order, created_at
                            ) VALUES (?, ?, ?, ?, 1, ?, ?)",
                        )
                        .bind(&id)
                        .bind(*code)
                        .bind(*name)
                        .bind(*cost_type)
                        .bind(*sort_order)
                        .bind(now)
                        .execute(pool)
                        .await?;
                    }
                    Self::Postgres(pool) => {
                        sqlx::query(
                            "INSERT INTO expense_categories (
                                id, code, name, cost_type, is_active, sort_order, created_at
                            ) VALUES ($1, $2, $3, $4, TRUE, $5, $6)
                            ON CONFLICT (code) DO NOTHING",
                        )
                        .bind(&id)
                        .bind(*code)
                        .bind(*name)
                        .bind(*cost_type)
                        .bind(*sort_order)
                        .bind(now)
                        .execute(pool)
                        .await?;
                    }
                }
            }
            seeded_any = true;
            tracing::info!("Đã khởi tạo 8 danh mục chi phí Định phí/Biến phí mẫu");
        }

        // 3. Demo staff profiles for the 4 seeded accounts
        if self.seed_demo_staff_profiles_if_empty().await? {
            seeded_any = true;
        }

        Ok(seeded_any)
    }

    pub async fn list_fund_accounts(&self) -> AppResult<Vec<FundAccount>> {
        let sql = "SELECT id, code, name, account_type, opening_balance, current_balance,
                          is_active, notes, created_at, updated_at
                   FROM fund_accounts
                   ORDER BY CASE account_type
                       WHEN 'cash_drawer' THEN 1
                       WHEN 'main_cash' THEN 2
                       WHEN 'bank_account' THEN 3
                       WHEN 'ewallet' THEN 4
                       ELSE 5
                   END, code ASC";
        let rows = match self {
            Self::Sqlite(pool) => sqlx::query_as::<_, FundAccount>(sql).fetch_all(pool).await?,
            Self::Postgres(pool) => sqlx::query_as::<_, FundAccount>(sql).fetch_all(pool).await?,
        };
        Ok(rows)
    }

    pub async fn transfer_funds(
        &self,
        req: TransferFundRequest,
        actor_id: &str,
        default_timezone: &str,
    ) -> AppResult<TransferFundResponse> {
        let from_id = req.from_account_id.trim();
        let to_id = req.to_account_id.trim();
        if from_id.is_empty() || to_id.is_empty() {
            return Err(AppError::BadRequest(
                "Vui lòng chọn đầy đủ tài khoản quỹ nguồn và quỹ đích.".to_string(),
            ));
        }
        if from_id == to_id {
            return Err(AppError::BadRequest(
                "Tài khoản quỹ nguồn và quỹ đích phải khác nhau.".to_string(),
            ));
        }
        if req.amount <= 0 {
            return Err(AppError::BadRequest(
                "Số tiền chuyển quỹ phải lớn hơn 0.".to_string(),
            ));
        }
        let now = Utc::now();
        let tx_date = match req.tx_date.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(d) => time::parse_date_param(d)?.format("%Y-%m-%d").to_string(),
            None => time::local_date_key(now, default_timezone),
        };
        let note = req.note.trim();
        let out_id = Uuid::new_v4().to_string();
        let in_id = Uuid::new_v4().to_string();
        let pair_ref = Uuid::new_v4().to_string();

        match self {
            Self::Sqlite(pool) => {
                let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
                let from_acc = sqlx::query_as::<_, FundAccount>(
                    "SELECT id, code, name, account_type, opening_balance, current_balance, is_active, notes, created_at, updated_at
                     FROM fund_accounts WHERE id = ?",
                )
                .bind(from_id)
                .fetch_optional(&mut *tx)
                .await?
                .ok_or_else(|| AppError::NotFound)?;

                let to_acc = sqlx::query_as::<_, FundAccount>(
                    "SELECT id, code, name, account_type, opening_balance, current_balance, is_active, notes, created_at, updated_at
                     FROM fund_accounts WHERE id = ?",
                )
                .bind(to_id)
                .fetch_optional(&mut *tx)
                .await?
                .ok_or_else(|| AppError::NotFound)?;

                if !from_acc.is_active || !to_acc.is_active {
                    return Err(AppError::BadRequest(
                        "Không thể chuyển tiền giữa tài khoản quỹ đã tạm ngưng.".to_string(),
                    ));
                }
                if from_acc.current_balance < req.amount {
                    return Err(AppError::BadRequest(format!(
                        "Số dư quỹ nguồn '{}' ({}₫) không đủ để chuyển {}₫.",
                        from_acc.name, from_acc.current_balance, req.amount
                    )));
                }

                let new_from = from_acc.current_balance - req.amount;
                let new_to = to_acc.current_balance + req.amount;

                let out_ts = next_fund_tx_ts_sqlite(&mut tx, from_id, now).await?;
                let in_ts = next_fund_tx_ts_sqlite(
                    &mut tx,
                    to_id,
                    now + chrono::Duration::milliseconds(1),
                )
                .await?;

                sqlx::query("UPDATE fund_accounts SET current_balance = ?, updated_at = ? WHERE id = ?")
                    .bind(new_from)
                    .bind(out_ts)
                    .bind(from_id)
                    .execute(&mut *tx)
                    .await?;
                sqlx::query("UPDATE fund_accounts SET current_balance = ?, updated_at = ? WHERE id = ?")
                    .bind(new_to)
                    .bind(in_ts)
                    .bind(to_id)
                    .execute(&mut *tx)
                    .await?;

                let out_note = if note.is_empty() {
                    format!("Chuyển quỹ sang {}", to_acc.name)
                } else {
                    format!("Chuyển sang {}: {}", to_acc.name, note)
                };
                let in_note = if note.is_empty() {
                    format!("Nhận chuyển quỹ từ {}", from_acc.name)
                } else {
                    format!("Nhận từ {}: {}", from_acc.name, note)
                };

                sqlx::query(
                    "INSERT INTO financial_transactions (
                        id, fund_account_id, tx_type, category, amount, balance_after,
                        reference_type, reference_id, note, tx_date, created_by, created_at
                    ) VALUES (?, ?, 'transfer_out', 'fund_transfer', ?, ?, 'fund_transfer', ?, ?, ?, ?, ?)",
                )
                .bind(&out_id)
                .bind(from_id)
                .bind(req.amount)
                .bind(new_from)
                .bind(&pair_ref)
                .bind(&out_note)
                .bind(&tx_date)
                .bind(actor_id)
                .bind(out_ts)
                .execute(&mut *tx)
                .await?;

                sqlx::query(
                    "INSERT INTO financial_transactions (
                        id, fund_account_id, tx_type, category, amount, balance_after,
                        reference_type, reference_id, note, tx_date, created_by, created_at
                    ) VALUES (?, ?, 'transfer_in', 'fund_transfer', ?, ?, 'fund_transfer', ?, ?, ?, ?, ?)",
                )
                .bind(&in_id)
                .bind(to_id)
                .bind(req.amount)
                .bind(new_to)
                .bind(&pair_ref)
                .bind(&in_note)
                .bind(&tx_date)
                .bind(actor_id)
                .bind(in_ts)
                .execute(&mut *tx)
                .await?;

                tx.commit().await?;
            }
            Self::Postgres(pool) => {
                let mut tx = pool.begin().await?;
                sqlx::query("SELECT pg_advisory_xact_lock(71006)")
                    .execute(&mut *tx)
                    .await?;

                let from_acc = sqlx::query_as::<_, FundAccount>(
                    "SELECT id, code, name, account_type, opening_balance, current_balance, is_active, notes, created_at, updated_at
                     FROM fund_accounts WHERE id = $1 FOR UPDATE",
                )
                .bind(from_id)
                .fetch_optional(&mut *tx)
                .await?
                .ok_or_else(|| AppError::NotFound)?;

                let to_acc = sqlx::query_as::<_, FundAccount>(
                    "SELECT id, code, name, account_type, opening_balance, current_balance, is_active, notes, created_at, updated_at
                     FROM fund_accounts WHERE id = $1 FOR UPDATE",
                )
                .bind(to_id)
                .fetch_optional(&mut *tx)
                .await?
                .ok_or_else(|| AppError::NotFound)?;

                if !from_acc.is_active || !to_acc.is_active {
                    return Err(AppError::BadRequest(
                        "Không thể chuyển tiền giữa tài khoản quỹ đã tạm ngưng.".to_string(),
                    ));
                }
                if from_acc.current_balance < req.amount {
                    return Err(AppError::BadRequest(format!(
                        "Số dư quỹ nguồn '{}' ({}₫) không đủ để chuyển {}₫.",
                        from_acc.name, from_acc.current_balance, req.amount
                    )));
                }

                let new_from = from_acc.current_balance - req.amount;
                let new_to = to_acc.current_balance + req.amount;

                let out_ts = next_fund_tx_ts_pg(&mut tx, from_id, now).await?;
                let in_ts = next_fund_tx_ts_pg(
                    &mut tx,
                    to_id,
                    now + chrono::Duration::milliseconds(1),
                )
                .await?;

                sqlx::query("UPDATE fund_accounts SET current_balance = $1, updated_at = $2 WHERE id = $3")
                    .bind(new_from)
                    .bind(out_ts)
                    .bind(from_id)
                    .execute(&mut *tx)
                    .await?;
                sqlx::query("UPDATE fund_accounts SET current_balance = $1, updated_at = $2 WHERE id = $3")
                    .bind(new_to)
                    .bind(in_ts)
                    .bind(to_id)
                    .execute(&mut *tx)
                    .await?;

                let out_note = if note.is_empty() {
                    format!("Chuyển quỹ sang {}", to_acc.name)
                } else {
                    format!("Chuyển sang {}: {}", to_acc.name, note)
                };
                let in_note = if note.is_empty() {
                    format!("Nhận chuyển quỹ từ {}", from_acc.name)
                } else {
                    format!("Nhận từ {}: {}", from_acc.name, note)
                };

                sqlx::query(
                    "INSERT INTO financial_transactions (
                        id, fund_account_id, tx_type, category, amount, balance_after,
                        reference_type, reference_id, note, tx_date, created_by, created_at
                    ) VALUES ($1, $2, 'transfer_out', 'fund_transfer', $3, $4, 'fund_transfer', $5, $6, $7, $8, $9)",
                )
                .bind(&out_id)
                .bind(from_id)
                .bind(req.amount)
                .bind(new_from)
                .bind(&pair_ref)
                .bind(&out_note)
                .bind(&tx_date)
                .bind(actor_id)
                .bind(out_ts)
                .execute(&mut *tx)
                .await?;

                sqlx::query(
                    "INSERT INTO financial_transactions (
                        id, fund_account_id, tx_type, category, amount, balance_after,
                        reference_type, reference_id, note, tx_date, created_by, created_at
                    ) VALUES ($1, $2, 'transfer_in', 'fund_transfer', $3, $4, 'fund_transfer', $5, $6, $7, $8, $9)",
                )
                .bind(&in_id)
                .bind(to_id)
                .bind(req.amount)
                .bind(new_to)
                .bind(&pair_ref)
                .bind(&in_note)
                .bind(&tx_date)
                .bind(actor_id)
                .bind(in_ts)
                .execute(&mut *tx)
                .await?;

                tx.commit().await?;
            }
        }

        let transfer_out = self.get_financial_transaction_by_id(&out_id).await?;
        let transfer_in = self.get_financial_transaction_by_id(&in_id).await?;
        let accounts = self.list_fund_accounts().await?;
        let from_account = accounts
            .iter()
            .find(|a| a.id == from_id)
            .cloned()
            .ok_or(AppError::NotFound)?;
        let to_account = accounts
            .iter()
            .find(|a| a.id == to_id)
            .cloned()
            .ok_or(AppError::NotFound)?;

        Ok(TransferFundResponse {
            transfer_out,
            transfer_in,
            from_account,
            to_account,
        })
    }

    pub async fn create_manual_transaction(
        &self,
        req: ManualTransactionRequest,
        actor_id: &str,
        default_timezone: &str,
    ) -> AppResult<FinancialTransactionRow> {
        let tx_type = validate_manual_tx_type(&req.tx_type)?;
        let category = if tx_type == "inflow" {
            "manual_in"
        } else {
            "manual_out"
        };
        if req.amount <= 0 {
            return Err(AppError::BadRequest(
                "Số tiền giao dịch phải lớn hơn 0.".to_string(),
            ));
        }
        let note = req.note.trim().to_string();
        if note.is_empty() {
            return Err(AppError::BadRequest(
                "Vui lòng nhập lý do thu/chi thủ công.".to_string(),
            ));
        }
        let fund_id = req.fund_account_id.trim();
        let now = Utc::now();
        let tx_date = match req.tx_date.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(d) => time::parse_date_param(d)?.format("%Y-%m-%d").to_string(),
            None => time::local_date_key(now, default_timezone),
        };
        let tx_id = Uuid::new_v4().to_string();

        match self {
            Self::Sqlite(pool) => {
                let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
                let (cur_balance, is_active, name): (i64, bool, String) = sqlx::query_as(
                    "SELECT current_balance, is_active, name FROM fund_accounts WHERE id = ?",
                )
                .bind(fund_id)
                .fetch_optional(&mut *tx)
                .await?
                .ok_or(AppError::NotFound)?;
                if !is_active {
                    return Err(AppError::BadRequest(
                        "Tài khoản quỹ đã tạm ngưng hoạt động.".to_string(),
                    ));
                }
                if tx_type == "outflow" && cur_balance < req.amount {
                    return Err(AppError::BadRequest(format!(
                        "Số dư quỹ '{}' ({}₫) không đủ để chi {}₫.",
                        name, cur_balance, req.amount
                    )));
                }
                let next_balance = if tx_type == "inflow" {
                    cur_balance + req.amount
                } else {
                    cur_balance - req.amount
                };
                let tx_ts = next_fund_tx_ts_sqlite(&mut tx, fund_id, now).await?;
                sqlx::query("UPDATE fund_accounts SET current_balance = ?, updated_at = ? WHERE id = ?")
                    .bind(next_balance)
                    .bind(tx_ts)
                    .bind(fund_id)
                    .execute(&mut *tx)
                    .await?;
                sqlx::query(
                    "INSERT INTO financial_transactions (
                        id, fund_account_id, tx_type, category, amount, balance_after,
                        reference_type, reference_id, note, tx_date, created_by, created_at
                    ) VALUES (?, ?, ?, ?, ?, ?, 'manual', NULL, ?, ?, ?, ?)",
                )
                .bind(&tx_id)
                .bind(fund_id)
                .bind(&tx_type)
                .bind(category)
                .bind(req.amount)
                .bind(next_balance)
                .bind(&note)
                .bind(&tx_date)
                .bind(actor_id)
                .bind(tx_ts)
                .execute(&mut *tx)
                .await?;
                tx.commit().await?;
            }
            Self::Postgres(pool) => {
                let mut tx = pool.begin().await?;
                sqlx::query("SELECT pg_advisory_xact_lock(71006)")
                    .execute(&mut *tx)
                    .await?;
                let (cur_balance, is_active, name): (i64, bool, String) = sqlx::query_as(
                    "SELECT current_balance, is_active, name FROM fund_accounts WHERE id = $1 FOR UPDATE",
                )
                .bind(fund_id)
                .fetch_optional(&mut *tx)
                .await?
                .ok_or(AppError::NotFound)?;
                if !is_active {
                    return Err(AppError::BadRequest(
                        "Tài khoản quỹ đã tạm ngưng hoạt động.".to_string(),
                    ));
                }
                if tx_type == "outflow" && cur_balance < req.amount {
                    return Err(AppError::BadRequest(format!(
                        "Số dư quỹ '{}' ({}₫) không đủ để chi {}₫.",
                        name, cur_balance, req.amount
                    )));
                }
                let next_balance = if tx_type == "inflow" {
                    cur_balance + req.amount
                } else {
                    cur_balance - req.amount
                };
                let tx_ts = next_fund_tx_ts_pg(&mut tx, fund_id, now).await?;
                sqlx::query("UPDATE fund_accounts SET current_balance = $1, updated_at = $2 WHERE id = $3")
                    .bind(next_balance)
                    .bind(tx_ts)
                    .bind(fund_id)
                    .execute(&mut *tx)
                    .await?;
                sqlx::query(
                    "INSERT INTO financial_transactions (
                        id, fund_account_id, tx_type, category, amount, balance_after,
                        reference_type, reference_id, note, tx_date, created_by, created_at
                    ) VALUES ($1, $2, $3, $4, $5, $6, 'manual', NULL, $7, $8, $9, $10)",
                )
                .bind(&tx_id)
                .bind(fund_id)
                .bind(&tx_type)
                .bind(category)
                .bind(req.amount)
                .bind(next_balance)
                .bind(&note)
                .bind(&tx_date)
                .bind(actor_id)
                .bind(tx_ts)
                .execute(&mut *tx)
                .await?;
                tx.commit().await?;
            }
        }

        self.get_financial_transaction_by_id(&tx_id).await
    }

    pub async fn get_financial_transaction_by_id(&self, id: &str) -> AppResult<FinancialTransactionRow> {
        let sql = "SELECT ft.id, ft.fund_account_id, fa.code AS fund_account_code, fa.name AS fund_account_name,
                          ft.tx_type, ft.category, ft.amount, ft.balance_after,
                          ft.reference_type, ft.reference_id, ft.note, ft.tx_date,
                          ft.created_by, u.full_name AS created_by_name, ft.created_at
                   FROM financial_transactions ft
                   INNER JOIN fund_accounts fa ON fa.id = ft.fund_account_id
                   LEFT JOIN users u ON u.id = ft.created_by
                   WHERE ft.id = ";
        let row = match self {
            Self::Sqlite(pool) => {
                sqlx::query_as::<_, FinancialTransactionRow>(&format!("{}?", sql))
                    .bind(id)
                    .fetch_optional(pool)
                    .await?
            }
            Self::Postgres(pool) => {
                sqlx::query_as::<_, FinancialTransactionRow>(&format!("{}$1", sql))
                    .bind(id)
                    .fetch_optional(pool)
                    .await?
            }
        };
        row.ok_or(AppError::NotFound)
    }

    pub async fn list_financial_transactions(
        &self,
        query: &ListFinancialTransactionsQuery,
    ) -> AppResult<FinancialTransactionListResponse> {
        let page = query.page.unwrap_or(1).max(1);
        let page_size = query.page_size.unwrap_or(30).clamp(1, 200);
        let offset = (page - 1) * page_size;

        let fund_filter = query
            .fund_account_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let tx_type_filter = match query.tx_type.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(t) => Some(validate_fund_tx_type(t)?),
            None => None,
        };
        let category_filter = match query.category.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(c) => Some(validate_fund_category(c)?),
            None => None,
        };
        let from_filter = match query.from.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(f) => Some(time::parse_date_param(f)?.format("%Y-%m-%d").to_string()),
            None => None,
        };
        let to_filter = match query.to.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(t) => Some(time::parse_date_param(t)?.format("%Y-%m-%d").to_string()),
            None => None,
        };
        let search_filter = query
            .search
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.to_lowercase());

        match self {
            Self::Sqlite(pool) => {
                // Fetch filtered by non-text clauses, then apply Unicode case-insensitive search in Rust.
                let all_rows = sqlx::query_as::<_, FinancialTransactionRow>(
                    "SELECT ft.id, ft.fund_account_id, fa.code AS fund_account_code, fa.name AS fund_account_name,
                            ft.tx_type, ft.category, ft.amount, ft.balance_after,
                            ft.reference_type, ft.reference_id, ft.note, ft.tx_date,
                            ft.created_by, u.full_name AS created_by_name, ft.created_at
                     FROM financial_transactions ft
                     INNER JOIN fund_accounts fa ON fa.id = ft.fund_account_id
                     LEFT JOIN users u ON u.id = ft.created_by
                     WHERE (? IS NULL OR ft.fund_account_id = ?)
                       AND (? IS NULL OR ft.tx_type = ?)
                       AND (? IS NULL OR ft.category = ?)
                       AND (? IS NULL OR ft.tx_date >= ?)
                       AND (? IS NULL OR ft.tx_date <= ?)
                     ORDER BY ft.created_at DESC, ft.id DESC",
                )
                .bind(fund_filter)
                .bind(fund_filter)
                .bind(tx_type_filter.as_deref())
                .bind(tx_type_filter.as_deref())
                .bind(category_filter.as_deref())
                .bind(category_filter.as_deref())
                .bind(from_filter.as_deref())
                .bind(from_filter.as_deref())
                .bind(to_filter.as_deref())
                .bind(to_filter.as_deref())
                .fetch_all(pool)
                .await?;

                let filtered: Vec<FinancialTransactionRow> = match search_filter {
                    Some(needle) => all_rows
                        .into_iter()
                        .filter(|r| {
                            r.note.to_lowercase().contains(&needle)
                                || r.fund_account_name.to_lowercase().contains(&needle)
                                || r.fund_account_code.to_lowercase().contains(&needle)
                                || r.category.to_lowercase().contains(&needle)
                                || r.created_by_name
                                    .as_deref()
                                    .map(|n| n.to_lowercase().contains(&needle))
                                    .unwrap_or(false)
                        })
                        .collect(),
                    None => all_rows,
                };

                let mut total_inflow: i64 = 0;
                let mut total_outflow: i64 = 0;
                for r in &filtered {
                    if matches!(r.tx_type.as_str(), "inflow" | "transfer_in") {
                        total_inflow = total_inflow.saturating_add(r.amount);
                    } else {
                        total_outflow = total_outflow.saturating_add(r.amount);
                    }
                }
                let total = filtered.len() as i64;
                let items = filtered
                    .into_iter()
                    .skip(offset as usize)
                    .take(page_size as usize)
                    .collect();

                Ok(FinancialTransactionListResponse {
                    items,
                    total,
                    page,
                    page_size,
                    total_inflow,
                    total_outflow,
                })
            }
            Self::Postgres(pool) => {
                let pattern = search_filter.as_deref().map(|s| format!("%{}%", s));
                let (total, total_inflow, total_outflow): (i64, i64, i64) = sqlx::query_as(
                    "SELECT CAST(COUNT(*) AS BIGINT),
                            CAST(COALESCE(SUM(CASE WHEN ft.tx_type IN ('inflow','transfer_in') THEN ft.amount ELSE 0 END), 0) AS BIGINT),
                            CAST(COALESCE(SUM(CASE WHEN ft.tx_type IN ('outflow','transfer_out') THEN ft.amount ELSE 0 END), 0) AS BIGINT)
                     FROM financial_transactions ft
                     INNER JOIN fund_accounts fa ON fa.id = ft.fund_account_id
                     LEFT JOIN users u ON u.id = ft.created_by
                     WHERE ($1::TEXT IS NULL OR ft.fund_account_id = $1)
                       AND ($2::TEXT IS NULL OR ft.tx_type = $2)
                       AND ($3::TEXT IS NULL OR ft.category = $3)
                       AND ($4::TEXT IS NULL OR ft.tx_date >= $4)
                       AND ($5::TEXT IS NULL OR ft.tx_date <= $5)
                       AND ($6::TEXT IS NULL
                            OR ft.note ILIKE $6
                            OR fa.name ILIKE $6
                            OR fa.code ILIKE $6
                            OR ft.category ILIKE $6
                            OR COALESCE(u.full_name, '') ILIKE $6)",
                )
                .bind(fund_filter)
                .bind(tx_type_filter.as_deref())
                .bind(category_filter.as_deref())
                .bind(from_filter.as_deref())
                .bind(to_filter.as_deref())
                .bind(pattern.as_deref())
                .fetch_one(pool)
                .await?;

                let items = sqlx::query_as::<_, FinancialTransactionRow>(
                    "SELECT ft.id, ft.fund_account_id, fa.code AS fund_account_code, fa.name AS fund_account_name,
                            ft.tx_type, ft.category, ft.amount, ft.balance_after,
                            ft.reference_type, ft.reference_id, ft.note, ft.tx_date,
                            ft.created_by, u.full_name AS created_by_name, ft.created_at
                     FROM financial_transactions ft
                     INNER JOIN fund_accounts fa ON fa.id = ft.fund_account_id
                     LEFT JOIN users u ON u.id = ft.created_by
                     WHERE ($1::TEXT IS NULL OR ft.fund_account_id = $1)
                       AND ($2::TEXT IS NULL OR ft.tx_type = $2)
                       AND ($3::TEXT IS NULL OR ft.category = $3)
                       AND ($4::TEXT IS NULL OR ft.tx_date >= $4)
                       AND ($5::TEXT IS NULL OR ft.tx_date <= $5)
                       AND ($6::TEXT IS NULL
                            OR ft.note ILIKE $6
                            OR fa.name ILIKE $6
                            OR fa.code ILIKE $6
                            OR ft.category ILIKE $6
                            OR COALESCE(u.full_name, '') ILIKE $6)
                     ORDER BY ft.created_at DESC, ft.id DESC
                     LIMIT $7 OFFSET $8",
                )
                .bind(fund_filter)
                .bind(tx_type_filter.as_deref())
                .bind(category_filter.as_deref())
                .bind(from_filter.as_deref())
                .bind(to_filter.as_deref())
                .bind(pattern.as_deref())
                .bind(page_size)
                .bind(offset)
                .fetch_all(pool)
                .await?;

                Ok(FinancialTransactionListResponse {
                    items,
                    total,
                    page,
                    page_size,
                    total_inflow,
                    total_outflow,
                })
            }
        }
    }

    // ----------------------------------------------------------------------
    // Expense categories & Expenses CRUD
    // ----------------------------------------------------------------------
    pub async fn list_expense_categories(&self) -> AppResult<Vec<ExpenseCategory>> {
        let sql = "SELECT id, code, name, cost_type, is_active, sort_order, created_at
                   FROM expense_categories
                   ORDER BY sort_order ASC, name ASC";
        let rows = match self {
            Self::Sqlite(pool) => sqlx::query_as::<_, ExpenseCategory>(sql).fetch_all(pool).await?,
            Self::Postgres(pool) => sqlx::query_as::<_, ExpenseCategory>(sql).fetch_all(pool).await?,
        };
        Ok(rows)
    }

    pub async fn create_expense_category(
        &self,
        req: CreateExpenseCategoryRequest,
    ) -> AppResult<ExpenseCategory> {
        let code = req.code.trim().to_ascii_uppercase();
        let name = req.name.trim().to_string();
        if code.is_empty() || name.is_empty() {
            return Err(AppError::BadRequest(
                "Mã và tên danh mục chi phí không được để trống.".to_string(),
            ));
        }
        let cost_type = validate_cost_type(&req.cost_type)?;
        let id = Uuid::new_v4().to_string();
        let now = Utc::now();

        match self {
            Self::Sqlite(pool) => {
                let exists: i64 = sqlx::query_scalar(
                    "SELECT CAST(COUNT(*) AS BIGINT) FROM expense_categories WHERE code = ?",
                )
                .bind(&code)
                .fetch_one(pool)
                .await?;
                if exists > 0 {
                    return Err(AppError::Conflict(format!(
                        "Mã danh mục chi phí '{}' đã tồn tại.",
                        code
                    )));
                }
                sqlx::query(
                    "INSERT INTO expense_categories (id, code, name, cost_type, is_active, sort_order, created_at)
                     VALUES (?, ?, ?, ?, 1, ?, ?)",
                )
                .bind(&id)
                .bind(&code)
                .bind(&name)
                .bind(&cost_type)
                .bind(req.sort_order)
                .bind(now)
                .execute(pool)
                .await?;
            }
            Self::Postgres(pool) => {
                let exists: i64 = sqlx::query_scalar(
                    "SELECT CAST(COUNT(*) AS BIGINT) FROM expense_categories WHERE code = $1",
                )
                .bind(&code)
                .fetch_one(pool)
                .await?;
                if exists > 0 {
                    return Err(AppError::Conflict(format!(
                        "Mã danh mục chi phí '{}' đã tồn tại.",
                        code
                    )));
                }
                sqlx::query(
                    "INSERT INTO expense_categories (id, code, name, cost_type, is_active, sort_order, created_at)
                     VALUES ($1, $2, $3, $4, TRUE, $5, $6)",
                )
                .bind(&id)
                .bind(&code)
                .bind(&name)
                .bind(&cost_type)
                .bind(req.sort_order)
                .bind(now)
                .execute(pool)
                .await?;
            }
        }

        Ok(ExpenseCategory {
            id,
            code,
            name,
            cost_type,
            is_active: true,
            sort_order: req.sort_order,
            created_at: now,
        })
    }

    pub async fn get_expense_by_id(&self, id: &str) -> AppResult<ExpenseRow> {
        let sql = "SELECT e.id, e.expense_code, e.category_id, c.code AS category_code, c.name AS category_name,
                          e.fund_account_id, fa.name AS fund_account_name,
                          e.title, e.amount, e.cost_type, e.expense_date,
                          e.is_recurring, e.recurrence_day, e.amortize_months,
                          e.note, e.created_by, u.full_name AS created_by_name,
                          e.created_at, e.updated_at
                   FROM expenses e
                   INNER JOIN expense_categories c ON c.id = e.category_id
                   LEFT JOIN fund_accounts fa ON fa.id = e.fund_account_id
                   LEFT JOIN users u ON u.id = e.created_by
                   WHERE e.id = ";
        let row = match self {
            Self::Sqlite(pool) => {
                sqlx::query_as::<_, ExpenseRow>(&format!("{}?", sql))
                    .bind(id)
                    .fetch_optional(pool)
                    .await?
            }
            Self::Postgres(pool) => {
                sqlx::query_as::<_, ExpenseRow>(&format!("{}$1", sql))
                    .bind(id)
                    .fetch_optional(pool)
                    .await?
            }
        };
        row.ok_or(AppError::NotFound)
    }

    pub async fn list_expenses(&self, query: &ListExpensesQuery) -> AppResult<ExpenseListResponse> {
        let page = query.page.unwrap_or(1).max(1);
        let page_size = query.page_size.unwrap_or(30).clamp(1, 200);
        let offset = (page - 1) * page_size;

        let cost_type_filter = match query.cost_type.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(c) => Some(validate_cost_type(c)?),
            None => None,
        };
        let cat_filter = query
            .category_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let from_filter = match query.from.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(f) => Some(time::parse_date_param(f)?.format("%Y-%m-%d").to_string()),
            None => None,
        };
        let to_filter = match query.to.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(t) => Some(time::parse_date_param(t)?.format("%Y-%m-%d").to_string()),
            None => None,
        };
        let search_filter = query
            .search
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.to_lowercase());

        match self {
            Self::Sqlite(pool) => {
                let all_rows = sqlx::query_as::<_, ExpenseRow>(
                    "SELECT e.id, e.expense_code, e.category_id, c.code AS category_code, c.name AS category_name,
                            e.fund_account_id, fa.name AS fund_account_name,
                            e.title, e.amount, e.cost_type, e.expense_date,
                            e.is_recurring, e.recurrence_day, e.amortize_months,
                            e.note, e.created_by, u.full_name AS created_by_name,
                            e.created_at, e.updated_at
                     FROM expenses e
                     INNER JOIN expense_categories c ON c.id = e.category_id
                     LEFT JOIN fund_accounts fa ON fa.id = e.fund_account_id
                     LEFT JOIN users u ON u.id = e.created_by
                     WHERE (? IS NULL OR e.cost_type = ?)
                       AND (? IS NULL OR e.category_id = ?)
                       AND (? IS NULL OR e.expense_date >= ?)
                       AND (? IS NULL OR e.expense_date <= ?)
                     ORDER BY e.expense_date DESC, e.created_at DESC",
                )
                .bind(cost_type_filter.as_deref())
                .bind(cost_type_filter.as_deref())
                .bind(cat_filter)
                .bind(cat_filter)
                .bind(from_filter.as_deref())
                .bind(from_filter.as_deref())
                .bind(to_filter.as_deref())
                .bind(to_filter.as_deref())
                .fetch_all(pool)
                .await?;

                let filtered: Vec<ExpenseRow> = match search_filter {
                    Some(needle) => all_rows
                        .into_iter()
                        .filter(|r| {
                            r.title.to_lowercase().contains(&needle)
                                || r.expense_code.to_lowercase().contains(&needle)
                                || r.category_name.to_lowercase().contains(&needle)
                                || r.note.to_lowercase().contains(&needle)
                        })
                        .collect(),
                    None => all_rows,
                };

                let mut fixed_total: i64 = 0;
                let mut variable_total: i64 = 0;
                for r in &filtered {
                    if r.cost_type == "fixed" {
                        fixed_total = fixed_total.saturating_add(r.amount);
                    } else {
                        variable_total = variable_total.saturating_add(r.amount);
                    }
                }
                let total = filtered.len() as i64;
                let items = filtered
                    .into_iter()
                    .skip(offset as usize)
                    .take(page_size as usize)
                    .collect();

                Ok(ExpenseListResponse {
                    items,
                    total,
                    page,
                    page_size,
                    total_amount: fixed_total.saturating_add(variable_total),
                    fixed_total,
                    variable_total,
                })
            }
            Self::Postgres(pool) => {
                let pattern = search_filter.as_deref().map(|s| format!("%{}%", s));
                let (total, fixed_total, variable_total): (i64, i64, i64) = sqlx::query_as(
                    "SELECT CAST(COUNT(*) AS BIGINT),
                            CAST(COALESCE(SUM(CASE WHEN e.cost_type = 'fixed' THEN e.amount ELSE 0 END), 0) AS BIGINT),
                            CAST(COALESCE(SUM(CASE WHEN e.cost_type = 'variable' THEN e.amount ELSE 0 END), 0) AS BIGINT)
                     FROM expenses e
                     INNER JOIN expense_categories c ON c.id = e.category_id
                     WHERE ($1::TEXT IS NULL OR e.cost_type = $1)
                       AND ($2::TEXT IS NULL OR e.category_id = $2)
                       AND ($3::TEXT IS NULL OR e.expense_date >= $3)
                       AND ($4::TEXT IS NULL OR e.expense_date <= $4)
                       AND ($5::TEXT IS NULL
                            OR e.title ILIKE $5
                            OR e.expense_code ILIKE $5
                            OR c.name ILIKE $5
                            OR e.note ILIKE $5)",
                )
                .bind(cost_type_filter.as_deref())
                .bind(cat_filter)
                .bind(from_filter.as_deref())
                .bind(to_filter.as_deref())
                .bind(pattern.as_deref())
                .fetch_one(pool)
                .await?;

                let items = sqlx::query_as::<_, ExpenseRow>(
                    "SELECT e.id, e.expense_code, e.category_id, c.code AS category_code, c.name AS category_name,
                            e.fund_account_id, fa.name AS fund_account_name,
                            e.title, e.amount, e.cost_type, e.expense_date,
                            e.is_recurring, e.recurrence_day, e.amortize_months,
                            e.note, e.created_by, u.full_name AS created_by_name,
                            e.created_at, e.updated_at
                     FROM expenses e
                     INNER JOIN expense_categories c ON c.id = e.category_id
                     LEFT JOIN fund_accounts fa ON fa.id = e.fund_account_id
                     LEFT JOIN users u ON u.id = e.created_by
                     WHERE ($1::TEXT IS NULL OR e.cost_type = $1)
                       AND ($2::TEXT IS NULL OR e.category_id = $2)
                       AND ($3::TEXT IS NULL OR e.expense_date >= $3)
                       AND ($4::TEXT IS NULL OR e.expense_date <= $4)
                       AND ($5::TEXT IS NULL
                            OR e.title ILIKE $5
                            OR e.expense_code ILIKE $5
                            OR c.name ILIKE $5
                            OR e.note ILIKE $5)
                     ORDER BY e.expense_date DESC, e.created_at DESC
                     LIMIT $6 OFFSET $7",
                )
                .bind(cost_type_filter.as_deref())
                .bind(cat_filter)
                .bind(from_filter.as_deref())
                .bind(to_filter.as_deref())
                .bind(pattern.as_deref())
                .bind(page_size)
                .bind(offset)
                .fetch_all(pool)
                .await?;

                Ok(ExpenseListResponse {
                    items,
                    total,
                    page,
                    page_size,
                    total_amount: fixed_total.saturating_add(variable_total),
                    fixed_total,
                    variable_total,
                })
            }
        }
    }

    pub async fn create_expense(
        &self,
        req: CreateExpenseRequest,
        actor_id: &str,
        default_timezone: &str,
    ) -> AppResult<ExpenseRow> {
        let title = req.title.trim().to_string();
        if title.is_empty() {
            return Err(AppError::BadRequest(
                "Tiêu đề khoản chi không được để trống.".to_string(),
            ));
        }
        if req.amount <= 0 {
            return Err(AppError::BadRequest(
                "Số tiền chi phí phải lớn hơn 0.".to_string(),
            ));
        }
        let expense_date = time::parse_date_param(&req.expense_date)?
            .format("%Y-%m-%d")
            .to_string();
        validate_expense_recurrence(req.is_recurring, req.recurrence_day, req.amortize_months)?;
        let fund_account_id = req
            .fund_account_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);
        let note = req.note.trim().to_string();
        let now = Utc::now();
        let prefix = time::format_expense_date_prefix(now, default_timezone);
        let id = Uuid::new_v4().to_string();
        let tx_date = expense_date.clone();

        match self {
            Self::Sqlite(pool) => {
                let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
                let cat_cost_type: String = sqlx::query_scalar(
                    "SELECT cost_type FROM expense_categories WHERE id = ?",
                )
                .bind(req.category_id.trim())
                .fetch_optional(&mut *tx)
                .await?
                .ok_or_else(|| {
                    AppError::BadRequest("Danh mục chi phí không tồn tại.".to_string())
                })?;
                let cost_type = match req.cost_type.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                    Some(c) => validate_cost_type(c)?,
                    None => cat_cost_type,
                };
                if let Some(ref fid) = fund_account_id {
                    let exists: Option<String> =
                        sqlx::query_scalar("SELECT id FROM fund_accounts WHERE id = ?")
                            .bind(fid)
                            .fetch_optional(&mut *tx)
                            .await?;
                    if exists.is_none() {
                        return Err(AppError::BadRequest(
                            "Tài khoản quỹ thanh toán không tồn tại.".to_string(),
                        ));
                    }
                }
                let code = next_expense_code_sqlite(&mut tx, &prefix).await?;
                sqlx::query(
                    "INSERT INTO expenses (
                        id, expense_code, category_id, fund_account_id, title, amount,
                        cost_type, expense_date, is_recurring, recurrence_day, amortize_months,
                        note, created_by, created_at, updated_at
                    ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                )
                .bind(&id)
                .bind(&code)
                .bind(req.category_id.trim())
                .bind(&fund_account_id)
                .bind(&title)
                .bind(req.amount)
                .bind(&cost_type)
                .bind(&expense_date)
                .bind(req.is_recurring)
                .bind(req.recurrence_day)
                .bind(req.amortize_months)
                .bind(&note)
                .bind(actor_id)
                .bind(now)
                .bind(now)
                .execute(&mut *tx)
                .await?;

                if let Some(ref fid) = fund_account_id {
                    record_fund_flow_by_id_sqlite(
                        &mut tx,
                        fid,
                        "outflow",
                        "operating_expense",
                        req.amount,
                        Some("expense"),
                        Some(&id),
                        &format!("Chi phí {} — {}", code, title),
                        &tx_date,
                        Some(actor_id),
                        now,
                    )
                    .await?;
                }
                tx.commit().await?;
            }
            Self::Postgres(pool) => {
                let mut tx = pool.begin().await?;
                sqlx::query("SELECT pg_advisory_xact_lock(71006)")
                    .execute(&mut *tx)
                    .await?;
                let cat_cost_type: String = sqlx::query_scalar(
                    "SELECT cost_type FROM expense_categories WHERE id = $1",
                )
                .bind(req.category_id.trim())
                .fetch_optional(&mut *tx)
                .await?
                .ok_or_else(|| {
                    AppError::BadRequest("Danh mục chi phí không tồn tại.".to_string())
                })?;
                let cost_type = match req.cost_type.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                    Some(c) => validate_cost_type(c)?,
                    None => cat_cost_type,
                };
                if let Some(ref fid) = fund_account_id {
                    let exists: Option<String> =
                        sqlx::query_scalar("SELECT id FROM fund_accounts WHERE id = $1")
                            .bind(fid)
                            .fetch_optional(&mut *tx)
                            .await?;
                    if exists.is_none() {
                        return Err(AppError::BadRequest(
                            "Tài khoản quỹ thanh toán không tồn tại.".to_string(),
                        ));
                    }
                }
                let code = next_expense_code_pg(&mut tx, &prefix).await?;
                sqlx::query(
                    "INSERT INTO expenses (
                        id, expense_code, category_id, fund_account_id, title, amount,
                        cost_type, expense_date, is_recurring, recurrence_day, amortize_months,
                        note, created_by, created_at, updated_at
                    ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15)",
                )
                .bind(&id)
                .bind(&code)
                .bind(req.category_id.trim())
                .bind(&fund_account_id)
                .bind(&title)
                .bind(req.amount)
                .bind(&cost_type)
                .bind(&expense_date)
                .bind(req.is_recurring)
                .bind(req.recurrence_day)
                .bind(req.amortize_months)
                .bind(&note)
                .bind(actor_id)
                .bind(now)
                .bind(now)
                .execute(&mut *tx)
                .await?;

                if let Some(ref fid) = fund_account_id {
                    record_fund_flow_by_id_pg(
                        &mut tx,
                        fid,
                        "outflow",
                        "operating_expense",
                        req.amount,
                        Some("expense"),
                        Some(&id),
                        &format!("Chi phí {} — {}", code, title),
                        &tx_date,
                        Some(actor_id),
                        now,
                    )
                    .await?;
                }
                tx.commit().await?;
            }
        }

        self.get_expense_by_id(&id).await
    }

    pub async fn update_expense(
        &self,
        id: &str,
        req: UpdateExpenseRequest,
        actor_id: &str,
        default_timezone: &str,
    ) -> AppResult<ExpenseRow> {
        let now = Utc::now();
        let today_str = time::local_date_key(now, default_timezone);

        match self {
            Self::Sqlite(pool) => {
                let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
                let cur = sqlx::query_as::<_, ExpenseRecordRaw>(
                    "SELECT expense_code, category_id, fund_account_id, title, amount,
                            cost_type, expense_date, is_recurring, recurrence_day, amortize_months, note
                     FROM expenses WHERE id = ?",
                )
                .bind(id)
                .fetch_optional(&mut *tx)
                .await?
                .ok_or(AppError::NotFound)?;

                let next_cat_id = req
                    .category_id
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or(&cur.category_id)
                    .to_string();
                let cat_cost_type: String = sqlx::query_scalar(
                    "SELECT cost_type FROM expense_categories WHERE id = ?",
                )
                .bind(&next_cat_id)
                .fetch_optional(&mut *tx)
                .await?
                .ok_or_else(|| {
                    AppError::BadRequest("Danh mục chi phí không tồn tại.".to_string())
                })?;

                let next_fund_id = if req.clear_fund_account {
                    None
                } else if let Some(fid) = req.fund_account_id {
                    let t = fid.trim().to_string();
                    if t.is_empty() { None } else { Some(t) }
                } else {
                    cur.fund_account_id.clone()
                };
                if let Some(ref fid) = next_fund_id {
                    let exists: Option<String> =
                        sqlx::query_scalar("SELECT id FROM fund_accounts WHERE id = ?")
                            .bind(fid)
                            .fetch_optional(&mut *tx)
                            .await?;
                    if exists.is_none() {
                        return Err(AppError::BadRequest(
                            "Tài khoản quỹ thanh toán không tồn tại.".to_string(),
                        ));
                    }
                }

                let next_title = req
                    .title
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or(&cur.title)
                    .to_string();
                let next_amount = req.amount.unwrap_or(cur.amount);
                if next_amount <= 0 {
                    return Err(AppError::BadRequest(
                        "Số tiền chi phí phải lớn hơn 0.".to_string(),
                    ));
                }
                let next_cost_type = match req.cost_type.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                    Some(c) => validate_cost_type(c)?,
                    None if next_cat_id != cur.category_id => cat_cost_type,
                    None => cur.cost_type.clone(),
                };
                let next_date = match req.expense_date.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                    Some(d) => time::parse_date_param(d)?.format("%Y-%m-%d").to_string(),
                    None => cur.expense_date.clone(),
                };
                let next_recurring = req.is_recurring.unwrap_or(cur.is_recurring);
                let next_recurrence_day = if req.clear_recurrence_day {
                    None
                } else if req.recurrence_day.is_some() {
                    req.recurrence_day
                } else {
                    cur.recurrence_day
                };
                let next_amortize = req.amortize_months.unwrap_or(cur.amortize_months);
                validate_expense_recurrence(next_recurring, next_recurrence_day, next_amortize)?;
                let next_note = req
                    .note
                    .as_deref()
                    .map(|s| s.trim().to_string())
                    .unwrap_or_else(|| cur.note.clone());

                sqlx::query(
                    "UPDATE expenses
                     SET category_id = ?, fund_account_id = ?, title = ?, amount = ?,
                         cost_type = ?, expense_date = ?, is_recurring = ?, recurrence_day = ?,
                         amortize_months = ?, note = ?, updated_at = ?
                     WHERE id = ?",
                )
                .bind(&next_cat_id)
                .bind(&next_fund_id)
                .bind(&next_title)
                .bind(next_amount)
                .bind(&next_cost_type)
                .bind(&next_date)
                .bind(next_recurring)
                .bind(next_recurrence_day)
                .bind(next_amortize)
                .bind(&next_note)
                .bind(now)
                .bind(id)
                .execute(&mut *tx)
                .await?;

                let fund_changed = cur.fund_account_id != next_fund_id || cur.amount != next_amount;
                if fund_changed {
                    if let Some(ref old_fid) = cur.fund_account_id {
                        record_fund_flow_by_id_sqlite(
                            &mut tx,
                            old_fid,
                            "inflow",
                            "operating_expense",
                            cur.amount,
                            Some("expense_refund"),
                            Some(id),
                            &format!("Điều chỉnh/hoàn quỹ sửa chi phí {}", cur.expense_code),
                            &today_str,
                            Some(actor_id),
                            now,
                        )
                        .await?;
                    }
                    if let Some(ref new_fid) = next_fund_id {
                        record_fund_flow_by_id_sqlite(
                            &mut tx,
                            new_fid,
                            "outflow",
                            "operating_expense",
                            next_amount,
                            Some("expense"),
                            Some(id),
                            &format!("Chi phí {} (cập nhật) — {}", cur.expense_code, next_title),
                            &next_date,
                            Some(actor_id),
                            now + chrono::Duration::milliseconds(1),
                        )
                        .await?;
                    }
                }
                tx.commit().await?;
            }
            Self::Postgres(pool) => {
                let mut tx = pool.begin().await?;
                sqlx::query("SELECT pg_advisory_xact_lock(71006)")
                    .execute(&mut *tx)
                    .await?;
                let cur = sqlx::query_as::<_, ExpenseRecordRaw>(
                    "SELECT expense_code, category_id, fund_account_id, title, amount,
                            cost_type, expense_date, is_recurring, recurrence_day, amortize_months, note
                     FROM expenses WHERE id = $1 FOR UPDATE",
                )
                .bind(id)
                .fetch_optional(&mut *tx)
                .await?
                .ok_or(AppError::NotFound)?;

                let next_cat_id = req
                    .category_id
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or(&cur.category_id)
                    .to_string();
                let cat_cost_type: String = sqlx::query_scalar(
                    "SELECT cost_type FROM expense_categories WHERE id = $1",
                )
                .bind(&next_cat_id)
                .fetch_optional(&mut *tx)
                .await?
                .ok_or_else(|| {
                    AppError::BadRequest("Danh mục chi phí không tồn tại.".to_string())
                })?;

                let next_fund_id = if req.clear_fund_account {
                    None
                } else if let Some(fid) = req.fund_account_id {
                    let t = fid.trim().to_string();
                    if t.is_empty() { None } else { Some(t) }
                } else {
                    cur.fund_account_id.clone()
                };
                if let Some(ref fid) = next_fund_id {
                    let exists: Option<String> =
                        sqlx::query_scalar("SELECT id FROM fund_accounts WHERE id = $1")
                            .bind(fid)
                            .fetch_optional(&mut *tx)
                            .await?;
                    if exists.is_none() {
                        return Err(AppError::BadRequest(
                            "Tài khoản quỹ thanh toán không tồn tại.".to_string(),
                        ));
                    }
                }

                let next_title = req
                    .title
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or(&cur.title)
                    .to_string();
                let next_amount = req.amount.unwrap_or(cur.amount);
                if next_amount <= 0 {
                    return Err(AppError::BadRequest(
                        "Số tiền chi phí phải lớn hơn 0.".to_string(),
                    ));
                }
                let next_cost_type = match req.cost_type.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                    Some(c) => validate_cost_type(c)?,
                    None if next_cat_id != cur.category_id => cat_cost_type,
                    None => cur.cost_type.clone(),
                };
                let next_date = match req.expense_date.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                    Some(d) => time::parse_date_param(d)?.format("%Y-%m-%d").to_string(),
                    None => cur.expense_date.clone(),
                };
                let next_recurring = req.is_recurring.unwrap_or(cur.is_recurring);
                let next_recurrence_day = if req.clear_recurrence_day {
                    None
                } else if req.recurrence_day.is_some() {
                    req.recurrence_day
                } else {
                    cur.recurrence_day
                };
                let next_amortize = req.amortize_months.unwrap_or(cur.amortize_months);
                validate_expense_recurrence(next_recurring, next_recurrence_day, next_amortize)?;
                let next_note = req
                    .note
                    .as_deref()
                    .map(|s| s.trim().to_string())
                    .unwrap_or_else(|| cur.note.clone());

                sqlx::query(
                    "UPDATE expenses
                     SET category_id = $1, fund_account_id = $2, title = $3, amount = $4,
                         cost_type = $5, expense_date = $6, is_recurring = $7, recurrence_day = $8,
                         amortize_months = $9, note = $10, updated_at = $11
                     WHERE id = $12",
                )
                .bind(&next_cat_id)
                .bind(&next_fund_id)
                .bind(&next_title)
                .bind(next_amount)
                .bind(&next_cost_type)
                .bind(&next_date)
                .bind(next_recurring)
                .bind(next_recurrence_day)
                .bind(next_amortize)
                .bind(&next_note)
                .bind(now)
                .bind(id)
                .execute(&mut *tx)
                .await?;

                let fund_changed = cur.fund_account_id != next_fund_id || cur.amount != next_amount;
                if fund_changed {
                    if let Some(ref old_fid) = cur.fund_account_id {
                        record_fund_flow_by_id_pg(
                            &mut tx,
                            old_fid,
                            "inflow",
                            "operating_expense",
                            cur.amount,
                            Some("expense_refund"),
                            Some(id),
                            &format!("Điều chỉnh/hoàn quỹ sửa chi phí {}", cur.expense_code),
                            &today_str,
                            Some(actor_id),
                            now,
                        )
                        .await?;
                    }
                    if let Some(ref new_fid) = next_fund_id {
                        record_fund_flow_by_id_pg(
                            &mut tx,
                            new_fid,
                            "outflow",
                            "operating_expense",
                            next_amount,
                            Some("expense"),
                            Some(id),
                            &format!("Chi phí {} (cập nhật) — {}", cur.expense_code, next_title),
                            &next_date,
                            Some(actor_id),
                            now + chrono::Duration::milliseconds(1),
                        )
                        .await?;
                    }
                }
                tx.commit().await?;
            }
        }

        self.get_expense_by_id(id).await
    }

    pub async fn delete_expense(
        &self,
        id: &str,
        actor_id: &str,
        default_timezone: &str,
    ) -> AppResult<ExpenseRow> {
        let now = Utc::now();
        let today_str = time::local_date_key(now, default_timezone);
        let existing = self.get_expense_by_id(id).await?;

        match self {
            Self::Sqlite(pool) => {
                let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
                let cur: Option<(String, Option<String>, i64, String)> = sqlx::query_as(
                    "SELECT expense_code, fund_account_id, amount, title FROM expenses WHERE id = ?",
                )
                .bind(id)
                .fetch_optional(&mut *tx)
                .await?;
                let (code, fid_opt, amt, title) = cur.ok_or(AppError::NotFound)?;

                sqlx::query("DELETE FROM expenses WHERE id = ?")
                    .bind(id)
                    .execute(&mut *tx)
                    .await?;

                if let Some(fid) = fid_opt {
                    record_fund_flow_by_id_sqlite(
                        &mut tx,
                        &fid,
                        "inflow",
                        "operating_expense",
                        amt,
                        Some("expense_refund"),
                        Some(id),
                        &format!("Hoàn quỹ do xóa chi phí {} — {}", code, title),
                        &today_str,
                        Some(actor_id),
                        now,
                    )
                    .await?;
                }
                tx.commit().await?;
            }
            Self::Postgres(pool) => {
                let mut tx = pool.begin().await?;
                sqlx::query("SELECT pg_advisory_xact_lock(71006)")
                    .execute(&mut *tx)
                    .await?;
                let cur: Option<(String, Option<String>, i64, String)> = sqlx::query_as(
                    "SELECT expense_code, fund_account_id, amount, title FROM expenses WHERE id = $1 FOR UPDATE",
                )
                .bind(id)
                .fetch_optional(&mut *tx)
                .await?;
                let (code, fid_opt, amt, title) = cur.ok_or(AppError::NotFound)?;

                sqlx::query("DELETE FROM expenses WHERE id = $1")
                    .bind(id)
                    .execute(&mut *tx)
                    .await?;

                if let Some(fid) = fid_opt {
                    record_fund_flow_by_id_pg(
                        &mut tx,
                        &fid,
                        "inflow",
                        "operating_expense",
                        amt,
                        Some("expense_refund"),
                        Some(id),
                        &format!("Hoàn quỹ do xóa chi phí {} — {}", code, title),
                        &today_str,
                        Some(actor_id),
                        now,
                    )
                    .await?;
                }
                tx.commit().await?;
            }
        }

        Ok(existing)
    }

    // ----------------------------------------------------------------------
    // P&L Management Statement + Break-even Revenue
    // ----------------------------------------------------------------------
    pub async fn get_pnl_statement(
        &self,
        from_param: Option<&str>,
        to_param: Option<&str>,
        default_timezone: &str,
    ) -> AppResult<PnlStatementResponse> {
        let settings = self.get_store_settings(default_timezone).await?;
        let tz = settings.timezone.as_str();
        let (from_date, to_date, start_utc, end_utc) =
            time::resolve_period_dates(from_param, to_param, tz)?;
        let from_str = from_date.format("%Y-%m-%d").to_string();
        let to_str = to_date.format("%Y-%m-%d").to_string();
        let to_month_end_str = month_end_date(to_date).format("%Y-%m-%d").to_string();
        let days_count = (to_date - from_date).num_days() + 1;

        let (paid_orders, cogs_by_order, refunded_orders, waste_rows, expenses_raw) = match self {
            Self::Sqlite(pool) => {
                let paid = sqlx::query_as::<_, PaidOrderPnlRow>(
                    "SELECT id, paid_at, subtotal, discount_amount,
                            promotion_discount_amount, points_discount_amount, vat_amount
                     FROM orders
                     WHERE status = 'paid' AND paid_at IS NOT NULL
                       AND paid_at >= ? AND paid_at < ?",
                )
                .bind(start_utc)
                .bind(end_utc)
                .fetch_all(pool)
                .await?;

                let cogs_rows: Vec<(String, i64)> = sqlx::query_as(
                    "SELECT oi.order_id,
                            CAST(COALESCE(SUM(oi.unit_cost_snapshot * oi.quantity), 0) AS BIGINT)
                     FROM order_items oi
                     INNER JOIN orders o ON o.id = oi.order_id
                     WHERE o.status = 'paid' AND o.paid_at IS NOT NULL
                       AND o.paid_at >= ? AND o.paid_at < ?
                     GROUP BY oi.order_id",
                )
                .bind(start_utc)
                .bind(end_utc)
                .fetch_all(pool)
                .await?;

                let refunded = sqlx::query_as::<_, RefundedOrderPnlRow>(
                    "SELECT COALESCE(cancelled_at, updated_at) AS effective_at, total_amount
                     FROM orders
                     WHERE status = 'refunded'
                       AND COALESCE(cancelled_at, updated_at) >= ?
                       AND COALESCE(cancelled_at, updated_at) < ?",
                )
                .bind(start_utc)
                .bind(end_utc)
                .fetch_all(pool)
                .await?;

                let waste = sqlx::query_as::<_, WasteTxPnlRow>(
                    "SELECT created_at, total_cost
                     FROM inventory_transactions
                     WHERE (tx_type = 'waste_out' OR (tx_type = 'stocktake_adjust' AND quantity_delta < 0))
                       AND created_at >= ? AND created_at < ?",
                )
                .bind(start_utc)
                .bind(end_utc)
                .fetch_all(pool)
                .await?;

                let exps = sqlx::query_as::<_, ExpensePnlRow>(
                    "SELECT e.category_id, c.code AS category_code, c.name AS category_name,
                            e.cost_type, e.expense_date, e.amount, e.amortize_months
                     FROM expenses e
                     INNER JOIN expense_categories c ON c.id = e.category_id
                     WHERE e.expense_date <= ?",
                )
                .bind(&to_month_end_str)
                .fetch_all(pool)
                .await?;

                (paid, cogs_rows, refunded, waste, exps)
            }
            Self::Postgres(pool) => {
                let paid = sqlx::query_as::<_, PaidOrderPnlRow>(
                    "SELECT id, paid_at, subtotal, discount_amount,
                            promotion_discount_amount, points_discount_amount, vat_amount
                     FROM orders
                     WHERE status = 'paid' AND paid_at IS NOT NULL
                       AND paid_at >= $1 AND paid_at < $2",
                )
                .bind(start_utc)
                .bind(end_utc)
                .fetch_all(pool)
                .await?;

                let cogs_rows: Vec<(String, i64)> = sqlx::query_as(
                    "SELECT oi.order_id,
                            CAST(COALESCE(SUM(oi.unit_cost_snapshot * oi.quantity), 0) AS BIGINT)
                     FROM order_items oi
                     INNER JOIN orders o ON o.id = oi.order_id
                     WHERE o.status = 'paid' AND o.paid_at IS NOT NULL
                       AND o.paid_at >= $1 AND o.paid_at < $2
                     GROUP BY oi.order_id",
                )
                .bind(start_utc)
                .bind(end_utc)
                .fetch_all(pool)
                .await?;

                let refunded = sqlx::query_as::<_, RefundedOrderPnlRow>(
                    "SELECT COALESCE(cancelled_at, updated_at) AS effective_at, total_amount
                     FROM orders
                     WHERE status = 'refunded'
                       AND COALESCE(cancelled_at, updated_at) >= $1
                       AND COALESCE(cancelled_at, updated_at) < $2",
                )
                .bind(start_utc)
                .bind(end_utc)
                .fetch_all(pool)
                .await?;

                let waste = sqlx::query_as::<_, WasteTxPnlRow>(
                    "SELECT created_at, total_cost
                     FROM inventory_transactions
                     WHERE (tx_type = 'waste_out' OR (tx_type = 'stocktake_adjust' AND quantity_delta < 0))
                       AND created_at >= $1 AND created_at < $2",
                )
                .bind(start_utc)
                .bind(end_utc)
                .fetch_all(pool)
                .await?;

                let exps = sqlx::query_as::<_, ExpensePnlRow>(
                    "SELECT e.category_id, c.code AS category_code, c.name AS category_name,
                            e.cost_type, e.expense_date, e.amount, e.amortize_months
                     FROM expenses e
                     INNER JOIN expense_categories c ON c.id = e.category_id
                     WHERE e.expense_date <= $1",
                )
                .bind(&to_month_end_str)
                .fetch_all(pool)
                .await?;

                (paid, cogs_rows, refunded, waste, exps)
            }
        };

        let cogs_map: HashMap<String, i64> = cogs_by_order.into_iter().collect();

        // Daily accumulators keyed by NaiveDate -> (net_revenue, total_cogs, opex)
        let mut daily_map: HashMap<NaiveDate, (i64, i64, i64)> = HashMap::new();
        let mut cur = from_date;
        while cur <= to_date {
            daily_map.insert(cur, (0, 0, 0));
            if cur == to_date {
                break;
            }
            cur = cur.succ_opt().unwrap_or(to_date);
        }

        let paid_orders_count = paid_orders.len() as i64;
        let mut gross_sales: i64 = 0;
        let mut manual_discounts: i64 = 0;
        let mut promotion_discounts: i64 = 0;
        let mut points_discounts: i64 = 0;
        let mut total_discounts: i64 = 0;
        let mut vat_collected: i64 = 0;
        let mut cogs_from_sales: i64 = 0;

        for o in paid_orders {
            gross_sales = gross_sales.saturating_add(o.subtotal);
            manual_discounts = manual_discounts.saturating_add(o.discount_amount);
            promotion_discounts = promotion_discounts.saturating_add(o.promotion_discount_amount);
            points_discounts = points_discounts.saturating_add(o.points_discount_amount);
            let order_disc = o
                .subtotal
                .min(
                    o.discount_amount
                        .saturating_add(o.promotion_discount_amount)
                        .saturating_add(o.points_discount_amount),
                );
            total_discounts = total_discounts.saturating_add(order_disc);
            vat_collected = vat_collected.saturating_add(o.vat_amount);
            let order_cogs = cogs_map.get(&o.id).copied().unwrap_or(0);
            cogs_from_sales = cogs_from_sales.saturating_add(order_cogs);

            let dk = time::local_date_from_utc(o.paid_at, tz);
            if let Some(entry) = daily_map.get_mut(&dk) {
                entry.0 = entry.0.saturating_add(o.subtotal.saturating_sub(order_disc));
                entry.1 = entry.1.saturating_add(order_cogs);
            }
        }

        let refunded_orders_count = refunded_orders.len() as i64;
        let refunded_amount: i64 = refunded_orders
            .iter()
            .map(|r| {
                let _ = r.effective_at;
                r.total_amount
            })
            .sum();

        let mut inventory_waste_cost: i64 = 0;
        for w in waste_rows {
            let cost = w.total_cost.abs();
            inventory_waste_cost = inventory_waste_cost.saturating_add(cost);
            let dk = time::local_date_from_utc(w.created_at, tz);
            if let Some(entry) = daily_map.get_mut(&dk) {
                entry.1 = entry.1.saturating_add(cost);
            }
        }

        let net_revenue = gross_sales.saturating_sub(total_discounts);
        let total_cogs = cogs_from_sales.saturating_add(inventory_waste_cost);
        let gross_profit = net_revenue.saturating_sub(total_cogs);
        let gross_margin_percent = if net_revenue > 0 {
            round_pct_1dp(gross_profit as f64 * 100.0 / net_revenue as f64)
        } else {
            0.0
        };

        let mut fixed_expenses: i64 = 0;
        let mut variable_expenses: i64 = 0;
        let mut breakdown_map: HashMap<(String, String), PnlExpenseBreakdownItem> = HashMap::new();

        for exp in expenses_raw {
            let Ok(exp_date) = time::parse_date_param(&exp.expense_date) else {
                continue;
            };
            let (allocated, daily_allocs) = allocate_expense_to_range(
                exp_date,
                exp.amount,
                exp.amortize_months,
                from_date,
                to_date,
            );
            if allocated <= 0 {
                continue;
            }
            if exp.cost_type == "fixed" {
                fixed_expenses = fixed_expenses.saturating_add(allocated);
            } else {
                variable_expenses = variable_expenses.saturating_add(allocated);
            }
            for (d, amt) in daily_allocs {
                if let Some(entry) = daily_map.get_mut(&d) {
                    entry.2 = entry.2.saturating_add(amt);
                }
            }
            let key = (exp.category_id.clone(), exp.cost_type.clone());
            let entry = breakdown_map
                .entry(key)
                .or_insert_with(|| PnlExpenseBreakdownItem {
                    category_id: exp.category_id,
                    category_code: exp.category_code,
                    category_name: exp.category_name,
                    cost_type: exp.cost_type,
                    amount: 0,
                    expense_count: 0,
                });
            entry.amount = entry.amount.saturating_add(allocated);
            entry.expense_count += 1;
        }

        let mut expense_breakdown: Vec<PnlExpenseBreakdownItem> =
            breakdown_map.into_values().collect();
        expense_breakdown.sort_by(|a, b| b.amount.cmp(&a.amount).then(a.category_name.cmp(&b.category_name)));

        let total_opex = fixed_expenses.saturating_add(variable_expenses);
        let net_profit = gross_profit.saturating_sub(total_opex);
        let net_margin_percent = if net_revenue > 0 {
            round_pct_1dp(net_profit as f64 * 100.0 / net_revenue as f64)
        } else {
            0.0
        };

        let contribution_margin = net_revenue
            .saturating_sub(total_cogs)
            .saturating_sub(variable_expenses);
        let cm_ratio_raw = if net_revenue > 0 {
            contribution_margin as f64 / net_revenue as f64
        } else {
            0.0
        };
        let contribution_margin_ratio = round_pct_1dp(cm_ratio_raw * 100.0);
        let (break_even_revenue, daily_break_even_revenue) = if cm_ratio_raw > 0.0 && fixed_expenses > 0 {
            let be = (fixed_expenses as f64 / cm_ratio_raw).round() as i64;
            let daily_be = (be as f64 / days_count.max(1) as f64).round() as i64;
            (be, daily_be)
        } else {
            (0, 0)
        };

        let payroll = self
            .get_payroll_summary(Some(&from_str), Some(&to_str), tz)
            .await?;

        let mut daily_series = Vec::with_capacity(days_count as usize);
        let mut cursor = from_date;
        while cursor <= to_date {
            let (nr, cogs, opex) = daily_map.get(&cursor).copied().unwrap_or((0, 0, 0));
            daily_series.push(PnlDailyPoint {
                date: cursor.format("%Y-%m-%d").to_string(),
                net_revenue: nr,
                total_cogs: cogs,
                opex,
                net_profit: nr.saturating_sub(cogs).saturating_sub(opex),
            });
            if cursor == to_date {
                break;
            }
            cursor = cursor.succ_opt().unwrap_or(to_date);
        }

        Ok(PnlStatementResponse {
            from: from_str,
            to: to_str,
            days_count,
            paid_orders_count,
            refunded_orders_count,
            gross_sales,
            manual_discounts,
            promotion_discounts,
            points_discounts,
            total_discounts,
            refunded_amount,
            vat_collected,
            net_revenue,
            cogs_from_sales,
            inventory_waste_cost,
            total_cogs,
            gross_profit,
            gross_margin_percent,
            fixed_expenses,
            variable_expenses,
            total_opex,
            expense_breakdown,
            net_profit,
            net_margin_percent,
            estimated_payroll: payroll.total_estimated_payroll,
            contribution_margin,
            contribution_margin_ratio,
            break_even_revenue,
            daily_break_even_revenue,
            daily_series,
        })
    }
}

// ----------------------------------------------------------------------
// Internal & cross-module auto-sync helpers
// CRITICAL: auto-sync helpers by account code MUST silently skip when the
// matching `fund_account` does not exist (e.g. `SEED_DEMO_DATA=false`)!
// ----------------------------------------------------------------------
async fn next_expense_code_sqlite(
    tx: &mut Transaction<'_, Sqlite>,
    prefix: &str,
) -> AppResult<String> {
    let pattern = format!("{}%", prefix);
    let last: Option<String> = sqlx::query_scalar(
        "SELECT expense_code FROM expenses WHERE expense_code LIKE ? ORDER BY expense_code DESC LIMIT 1",
    )
    .bind(&pattern)
    .fetch_optional(&mut **tx)
    .await?;
    let next_seq = last
        .as_deref()
        .and_then(|s| s.strip_prefix(prefix))
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(0)
        + 1;
    Ok(format!("{}{:04}", prefix, next_seq))
}

async fn next_expense_code_pg(
    tx: &mut Transaction<'_, Postgres>,
    prefix: &str,
) -> AppResult<String> {
    let pattern = format!("{}%", prefix);
    let last: Option<String> = sqlx::query_scalar(
        "SELECT expense_code FROM expenses WHERE expense_code LIKE $1 ORDER BY expense_code DESC LIMIT 1",
    )
    .bind(&pattern)
    .fetch_optional(&mut **tx)
    .await?;
    let next_seq = last
        .as_deref()
        .and_then(|s| s.strip_prefix(prefix))
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(0)
        + 1;
    Ok(format!("{}{:04}", prefix, next_seq))
}

fn month_end_date(date: NaiveDate) -> NaiveDate {
    let (next_year, next_month) = if date.month() == 12 {
        (date.year() + 1, 1)
    } else {
        (date.year(), date.month() + 1)
    };
    NaiveDate::from_ymd_opt(next_year, next_month, 1)
        .and_then(|d| d.pred_opt())
        .unwrap_or(date)
}

fn next_monotonic_ts(prev_max: Option<DateTime<Utc>>, candidate: DateTime<Utc>) -> DateTime<Utc> {
    match prev_max {
        Some(prev) if prev >= candidate => prev + chrono::Duration::milliseconds(1),
        _ => candidate,
    }
}

async fn next_fund_tx_ts_sqlite(
    tx: &mut Transaction<'_, Sqlite>,
    fund_account_id: &str,
    candidate: DateTime<Utc>,
) -> AppResult<DateTime<Utc>> {
    let last_ts: Option<DateTime<Utc>> = sqlx::query_scalar(
        "SELECT created_at FROM financial_transactions
         WHERE fund_account_id = ?
         ORDER BY created_at DESC
         LIMIT 1",
    )
    .bind(fund_account_id)
    .fetch_optional(&mut **tx)
    .await?;
    Ok(next_monotonic_ts(last_ts, candidate))
}

async fn next_fund_tx_ts_pg(
    tx: &mut Transaction<'_, Postgres>,
    fund_account_id: &str,
    candidate: DateTime<Utc>,
) -> AppResult<DateTime<Utc>> {
    let last_ts: Option<DateTime<Utc>> = sqlx::query_scalar(
        "SELECT created_at FROM financial_transactions
         WHERE fund_account_id = $1
         ORDER BY created_at DESC
         LIMIT 1",
    )
    .bind(fund_account_id)
    .fetch_optional(&mut **tx)
    .await?;
    Ok(next_monotonic_ts(last_ts, candidate))
}

#[allow(clippy::too_many_arguments)]
async fn record_fund_flow_by_id_sqlite(
    tx: &mut Transaction<'_, Sqlite>,
    fund_account_id: &str,
    tx_type: &str,
    category: &str,
    amount: i64,
    reference_type: Option<&str>,
    reference_id: Option<&str>,
    note: &str,
    tx_date: &str,
    created_by: Option<&str>,
    now: DateTime<Utc>,
) -> AppResult<()> {
    if amount <= 0 {
        return Ok(());
    }
    let cur: i64 = sqlx::query_scalar("SELECT current_balance FROM fund_accounts WHERE id = ?")
        .bind(fund_account_id)
        .fetch_one(&mut **tx)
        .await?;
    let next = if matches!(tx_type, "inflow" | "transfer_in") {
        cur.saturating_add(amount)
    } else {
        cur.saturating_sub(amount)
    };
    let ts = next_fund_tx_ts_sqlite(tx, fund_account_id, now).await?;
    sqlx::query("UPDATE fund_accounts SET current_balance = ?, updated_at = ? WHERE id = ?")
        .bind(next)
        .bind(ts)
        .bind(fund_account_id)
        .execute(&mut **tx)
        .await?;
    sqlx::query(
        "INSERT INTO financial_transactions (
            id, fund_account_id, tx_type, category, amount, balance_after,
            reference_type, reference_id, note, tx_date, created_by, created_at
        ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(Uuid::new_v4().to_string())
    .bind(fund_account_id)
    .bind(tx_type)
    .bind(category)
    .bind(amount)
    .bind(next)
    .bind(reference_type)
    .bind(reference_id)
    .bind(note)
    .bind(tx_date)
    .bind(created_by)
    .bind(ts)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn record_fund_flow_by_id_pg(
    tx: &mut Transaction<'_, Postgres>,
    fund_account_id: &str,
    tx_type: &str,
    category: &str,
    amount: i64,
    reference_type: Option<&str>,
    reference_id: Option<&str>,
    note: &str,
    tx_date: &str,
    created_by: Option<&str>,
    now: DateTime<Utc>,
) -> AppResult<()> {
    if amount <= 0 {
        return Ok(());
    }
    let cur: i64 =
        sqlx::query_scalar("SELECT current_balance FROM fund_accounts WHERE id = $1 FOR UPDATE")
            .bind(fund_account_id)
            .fetch_one(&mut **tx)
            .await?;
    let next = if matches!(tx_type, "inflow" | "transfer_in") {
        cur.saturating_add(amount)
    } else {
        cur.saturating_sub(amount)
    };
    let ts = next_fund_tx_ts_pg(tx, fund_account_id, now).await?;
    sqlx::query("UPDATE fund_accounts SET current_balance = $1, updated_at = $2 WHERE id = $3")
        .bind(next)
        .bind(ts)
        .bind(fund_account_id)
        .execute(&mut **tx)
        .await?;
    sqlx::query(
        "INSERT INTO financial_transactions (
            id, fund_account_id, tx_type, category, amount, balance_after,
            reference_type, reference_id, note, tx_date, created_by, created_at
        ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)",
    )
    .bind(Uuid::new_v4().to_string())
    .bind(fund_account_id)
    .bind(tx_type)
    .bind(category)
    .bind(amount)
    .bind(next)
    .bind(reference_type)
    .bind(reference_id)
    .bind(note)
    .bind(tx_date)
    .bind(created_by)
    .bind(ts)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// Auto-syncs a single inflow/outflow to a `fund_account` identified by `code`.
/// Silently returns `Ok(false)` when that account does not exist (e.g. `SEED_DEMO_DATA=false`).
#[allow(clippy::too_many_arguments)]
pub async fn record_fund_flow_by_code_sqlite(
    tx: &mut Transaction<'_, Sqlite>,
    account_code: &str,
    tx_type: &str,
    category: &str,
    amount: i64,
    reference_type: Option<&str>,
    reference_id: Option<&str>,
    note: &str,
    tx_date: &str,
    created_by: Option<&str>,
    now: DateTime<Utc>,
) -> AppResult<bool> {
    if amount <= 0 {
        return Ok(false);
    }
    let acc: Option<String> = sqlx::query_scalar(
        "SELECT id FROM fund_accounts WHERE code = ? AND is_active = 1 LIMIT 1",
    )
    .bind(account_code)
    .fetch_optional(&mut **tx)
    .await?;
    let Some(fid) = acc else {
        return Ok(false);
    };
    record_fund_flow_by_id_sqlite(
        tx,
        &fid,
        tx_type,
        category,
        amount,
        reference_type,
        reference_id,
        note,
        tx_date,
        created_by,
        now,
    )
    .await?;
    Ok(true)
}

#[allow(clippy::too_many_arguments)]
pub async fn record_fund_flow_by_code_pg(
    tx: &mut Transaction<'_, Postgres>,
    account_code: &str,
    tx_type: &str,
    category: &str,
    amount: i64,
    reference_type: Option<&str>,
    reference_id: Option<&str>,
    note: &str,
    tx_date: &str,
    created_by: Option<&str>,
    now: DateTime<Utc>,
) -> AppResult<bool> {
    if amount <= 0 {
        return Ok(false);
    }
    let acc: Option<String> = sqlx::query_scalar(
        "SELECT id FROM fund_accounts WHERE code = $1 AND is_active = TRUE LIMIT 1",
    )
    .bind(account_code)
    .fetch_optional(&mut **tx)
    .await?;
    let Some(fid) = acc else {
        return Ok(false);
    };
    record_fund_flow_by_id_pg(
        tx,
        &fid,
        tx_type,
        category,
        amount,
        reference_type,
        reference_id,
        note,
        tx_date,
        created_by,
        now,
    )
    .await?;
    Ok(true)
}

/// Auto-syncs a shift cash drop transfer (`CASH_DRAWER -> MAIN_CASH`).
/// Silently skips accounts that don't exist (`SEED_DEMO_DATA=false`).
#[allow(clippy::too_many_arguments)]
pub async fn record_shift_cash_drop_sqlite(
    tx: &mut Transaction<'_, Sqlite>,
    amount: i64,
    reference_id: &str,
    note: &str,
    tx_date: &str,
    actor_id: &str,
    now: DateTime<Utc>,
) -> AppResult<()> {
    if amount <= 0 {
        return Ok(());
    }
    let drawer: Option<String> = sqlx::query_scalar(
        "SELECT id FROM fund_accounts WHERE code = 'CASH_DRAWER' AND is_active = 1 LIMIT 1",
    )
    .fetch_optional(&mut **tx)
    .await?;
    let main_cash: Option<String> = sqlx::query_scalar(
        "SELECT id FROM fund_accounts WHERE code = 'MAIN_CASH' AND is_active = 1 LIMIT 1",
    )
    .fetch_optional(&mut **tx)
    .await?;

    match (drawer, main_cash) {
        (Some(d_id), Some(m_id)) => {
            record_fund_flow_by_id_sqlite(
                tx,
                &d_id,
                "transfer_out",
                "shift_cash_drop",
                amount,
                Some("shift"),
                Some(reference_id),
                note,
                tx_date,
                Some(actor_id),
                now,
            )
            .await?;
            record_fund_flow_by_id_sqlite(
                tx,
                &m_id,
                "transfer_in",
                "shift_cash_drop",
                amount,
                Some("shift"),
                Some(reference_id),
                note,
                tx_date,
                Some(actor_id),
                now + chrono::Duration::milliseconds(1),
            )
            .await?;
        }
        (None, Some(m_id)) => {
            record_fund_flow_by_id_sqlite(
                tx,
                &m_id,
                "inflow",
                "shift_cash_drop",
                amount,
                Some("shift"),
                Some(reference_id),
                note,
                tx_date,
                Some(actor_id),
                now,
            )
            .await?;
        }
        _ => {}
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub async fn record_shift_cash_drop_pg(
    tx: &mut Transaction<'_, Postgres>,
    amount: i64,
    reference_id: &str,
    note: &str,
    tx_date: &str,
    actor_id: &str,
    now: DateTime<Utc>,
) -> AppResult<()> {
    if amount <= 0 {
        return Ok(());
    }
    let drawer: Option<String> = sqlx::query_scalar(
        "SELECT id FROM fund_accounts WHERE code = 'CASH_DRAWER' AND is_active = TRUE LIMIT 1",
    )
    .fetch_optional(&mut **tx)
    .await?;
    let main_cash: Option<String> = sqlx::query_scalar(
        "SELECT id FROM fund_accounts WHERE code = 'MAIN_CASH' AND is_active = TRUE LIMIT 1",
    )
    .fetch_optional(&mut **tx)
    .await?;

    match (drawer, main_cash) {
        (Some(d_id), Some(m_id)) => {
            record_fund_flow_by_id_pg(
                tx,
                &d_id,
                "transfer_out",
                "shift_cash_drop",
                amount,
                Some("shift"),
                Some(reference_id),
                note,
                tx_date,
                Some(actor_id),
                now,
            )
            .await?;
            record_fund_flow_by_id_pg(
                tx,
                &m_id,
                "transfer_in",
                "shift_cash_drop",
                amount,
                Some("shift"),
                Some(reference_id),
                note,
                tx_date,
                Some(actor_id),
                now + chrono::Duration::milliseconds(1),
            )
            .await?;
        }
        (None, Some(m_id)) => {
            record_fund_flow_by_id_pg(
                tx,
                &m_id,
                "inflow",
                "shift_cash_drop",
                amount,
                Some("shift"),
                Some(reference_id),
                note,
                tx_date,
                Some(actor_id),
                now,
            )
            .await?;
        }
        _ => {}
    }
    Ok(())
}
