use chrono::{DateTime, Utc};
use sqlx::{Postgres, QueryBuilder, Sqlite};

use crate::{
    db::{DbPool, time},
    error::{AppError, AppResult},
    models::{CashLedgerEntry, CashLedgerQuery, CashLedgerResponse, VALID_LEDGER_ENTRY_TYPES},
};

impl DbPool {
    pub async fn get_current_cash_balance(&self) -> AppResult<i64> {
        let bal: i64 = match self {
            Self::Sqlite(pool) => sqlx::query_scalar(
                "SELECT CAST(COALESCE(SUM(net_cash_delta), 0) AS BIGINT) FROM cash_ledger",
            )
            .fetch_one(pool)
            .await?,
            Self::Postgres(pool) => sqlx::query_scalar(
                "SELECT CAST(COALESCE(SUM(net_cash_delta), 0) AS BIGINT) FROM cash_ledger",
            )
            .fetch_one(pool)
            .await?,
        };
        Ok(bal)
    }

    pub async fn list_cash_ledger(
        &self,
        query: &CashLedgerQuery,
        default_timezone: &str,
    ) -> AppResult<CashLedgerResponse> {
        let page = query.page.unwrap_or(1).max(1);
        let page_size = query.page_size.unwrap_or(20).clamp(1, 100);
        let offset = (page - 1).saturating_mul(page_size);

        let entry_type_filter = match query
            .entry_type
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(et) => {
                let n = et.to_lowercase();
                if !VALID_LEDGER_ENTRY_TYPES.contains(&n.as_str()) {
                    return Err(AppError::BadRequest(
                        "Loại bút toán không hợp lệ. Chỉ chấp nhận: sale_cash, refund_cash, adjustment."
                            .to_string(),
                    ));
                }
                Some(n)
            }
            None => None,
        };

        let (start_utc, end_utc) = time::resolve_date_range_utc(
            query.date.as_deref(),
            query.from_date.as_deref(),
            query.to_date.as_deref(),
            default_timezone,
        )?;
        let current_balance = self.get_current_cash_balance().await?;

        let (items, total, total_cash_in, total_cash_refund, total_adjustment) = match self {
            Self::Sqlite(pool) => {
                let search_needle = query
                    .search
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_lowercase);
                let inv_needle = query
                    .invoice_number
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_lowercase);

                let mut qb: QueryBuilder<Sqlite> = QueryBuilder::new(
                    "SELECT c.id, c.order_id, c.invoice_number, c.payment_id, c.shift_id, c.entry_type,
                            c.cash_due, c.cash_received, c.change_given, c.net_cash_delta, c.running_balance,
                            c.cashier_id, u.full_name AS cashier_name, c.note, c.created_at
                     FROM cash_ledger c
                     LEFT JOIN users u ON u.id = c.cashier_id
                     WHERE 1=1",
                );
                push_ledger_filters_sqlite(
                    &mut qb,
                    entry_type_filter.as_deref(),
                    query.cashier_id.as_deref(),
                    start_utc,
                    end_utc,
                );
                qb.push(" ORDER BY c.created_at DESC, c.id DESC");

                let mut all_rows = qb.build_query_as::<CashLedgerEntry>().fetch_all(pool).await?;
                if let Some(ref inv) = inv_needle {
                    all_rows.retain(|r| r.invoice_number.to_lowercase().contains(inv));
                }
                if let Some(ref needle) = search_needle {
                    all_rows.retain(|r| {
                        r.invoice_number.to_lowercase().contains(needle)
                            || r.note.to_lowercase().contains(needle)
                            || r.cashier_name
                                .as_deref()
                                .map(|s| s.to_lowercase().contains(needle))
                                .unwrap_or(false)
                    });
                }

                let (mut cash_in, mut cash_refund, mut adj) = (0i64, 0i64, 0i64);
                for r in &all_rows {
                    match r.entry_type.as_str() {
                        "sale_cash" => cash_in += r.net_cash_delta,
                        "refund_cash" => cash_refund += r.net_cash_delta.abs(),
                        "adjustment" => adj += r.net_cash_delta,
                        _ => {}
                    }
                }
                let total = all_rows.len() as i64;
                let start = usize::try_from(offset).unwrap_or(usize::MAX);
                let limit = usize::try_from(page_size).unwrap_or(0);
                let page_rows = all_rows.into_iter().skip(start).take(limit).collect();
                (page_rows, total, cash_in, cash_refund, adj)
            }
            Self::Postgres(pool) => {
                let mut sum_qb: QueryBuilder<Postgres> = QueryBuilder::new(
                    "SELECT
                        CAST(COUNT(*) AS BIGINT),
                        CAST(COALESCE(SUM(CASE WHEN c.entry_type = 'sale_cash' THEN c.net_cash_delta ELSE 0 END), 0) AS BIGINT),
                        CAST(COALESCE(SUM(CASE WHEN c.entry_type = 'refund_cash' THEN ABS(c.net_cash_delta) ELSE 0 END), 0) AS BIGINT),
                        CAST(COALESCE(SUM(CASE WHEN c.entry_type = 'adjustment' THEN c.net_cash_delta ELSE 0 END), 0) AS BIGINT)
                     FROM cash_ledger c
                     LEFT JOIN users u ON u.id = c.cashier_id
                     WHERE 1=1",
                );
                push_ledger_filters_pg(
                    &mut sum_qb,
                    entry_type_filter.as_deref(),
                    query.cashier_id.as_deref(),
                    query.invoice_number.as_deref(),
                    start_utc,
                    end_utc,
                    query.search.as_deref(),
                );
                let (total, cash_in, cash_refund, adj): (i64, i64, i64, i64) =
                    sum_qb.build_query_as().fetch_one(pool).await?;

                let mut qb: QueryBuilder<Postgres> = QueryBuilder::new(
                    "SELECT c.id, c.order_id, c.invoice_number, c.payment_id, c.shift_id, c.entry_type,
                            c.cash_due, c.cash_received, c.change_given, c.net_cash_delta, c.running_balance,
                            c.cashier_id, u.full_name AS cashier_name, c.note, c.created_at
                     FROM cash_ledger c
                     LEFT JOIN users u ON u.id = c.cashier_id
                     WHERE 1=1",
                );
                push_ledger_filters_pg(
                    &mut qb,
                    entry_type_filter.as_deref(),
                    query.cashier_id.as_deref(),
                    query.invoice_number.as_deref(),
                    start_utc,
                    end_utc,
                    query.search.as_deref(),
                );
                qb.push(" ORDER BY c.created_at DESC, c.id DESC LIMIT ")
                    .push_bind(page_size)
                    .push(" OFFSET ")
                    .push_bind(offset);
                let page_rows = qb.build_query_as::<CashLedgerEntry>().fetch_all(pool).await?;
                (page_rows, total, cash_in, cash_refund, adj)
            }
        };

        let total_pages = if total == 0 {
            1
        } else {
            (total + page_size - 1) / page_size
        };
        let period_net_delta = total_cash_in - total_cash_refund + total_adjustment;

        Ok(CashLedgerResponse {
            items,
            total,
            page,
            page_size,
            total_pages,
            total_cash_in,
            total_cash_refund,
            total_adjustment,
            period_net_delta,
            current_balance,
        })
    }
}

fn push_ledger_filters_sqlite<'a>(
    qb: &mut QueryBuilder<'a, Sqlite>,
    entry_type: Option<&'a str>,
    cashier_id: Option<&'a str>,
    start_utc: Option<DateTime<Utc>>,
    end_utc: Option<DateTime<Utc>>,
) {
    if let Some(et) = entry_type {
        qb.push(" AND c.entry_type = ").push_bind(et);
    }
    if let Some(cid) = cashier_id.map(str::trim).filter(|s| !s.is_empty()) {
        qb.push(" AND c.cashier_id = ").push_bind(cid);
    }
    if let Some(s) = start_utc {
        qb.push(" AND c.created_at >= ").push_bind(s);
    }
    if let Some(e) = end_utc {
        qb.push(" AND c.created_at < ").push_bind(e);
    }
}

fn push_ledger_filters_pg<'a>(
    qb: &mut QueryBuilder<'a, Postgres>,
    entry_type: Option<&'a str>,
    cashier_id: Option<&'a str>,
    invoice_number: Option<&'a str>,
    start_utc: Option<DateTime<Utc>>,
    end_utc: Option<DateTime<Utc>>,
    search: Option<&'a str>,
) {
    if let Some(et) = entry_type {
        qb.push(" AND c.entry_type = ").push_bind(et);
    }
    if let Some(cid) = cashier_id.map(str::trim).filter(|s| !s.is_empty()) {
        qb.push(" AND c.cashier_id = ").push_bind(cid);
    }
    if let Some(inv) = invoice_number.map(str::trim).filter(|s| !s.is_empty()) {
        qb.push(" AND c.invoice_number ILIKE ")
            .push_bind(format!("%{}%", inv));
    }
    if let Some(s) = start_utc {
        qb.push(" AND c.created_at >= ").push_bind(s);
    }
    if let Some(e) = end_utc {
        qb.push(" AND c.created_at < ").push_bind(e);
    }
    if let Some(term) = search.map(str::trim).filter(|s| !s.is_empty()) {
        let pattern = format!("%{}%", term);
        qb.push(" AND (c.invoice_number ILIKE ")
            .push_bind(pattern.clone())
            .push(" OR c.note ILIKE ")
            .push_bind(pattern.clone())
            .push(" OR COALESCE(u.full_name, '') ILIKE ")
            .push_bind(pattern)
            .push(")");
    }
}
