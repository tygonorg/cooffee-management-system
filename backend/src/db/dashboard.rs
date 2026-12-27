use std::collections::HashMap;

use chrono::{DateTime, Duration, Utc};
use sqlx::FromRow;

use crate::{
    db::{DbPool, time},
    error::AppResult,
    models::{
        DailyRevenuePoint, PaymentMethodBreakdown, SalesSummaryResponse, TopProductSummary,
    },
};

#[derive(Debug, FromRow)]
struct PaidOrderBrief {
    paid_at: DateTime<Utc>,
    total_amount: i64,
}

impl DbPool {
    pub async fn get_sales_summary(&self, default_timezone: &str) -> AppResult<SalesSummaryResponse> {
        let settings = self.get_store_settings(default_timezone).await?;
        let tz = settings.timezone.as_str();
        let today = time::local_today(tz);
        let (today_start, today_end) = time::local_date_bounds_utc(today, tz);
        let seven_days_ago = today - Duration::days(6);
        let (range_start, _) = time::local_date_bounds_utc(seven_days_ago, tz);

        let (open_tables_count, total_tables_count) = self.count_open_tables().await?;
        let current_cash_balance = self.get_current_cash_balance().await?;

        let (
            open_orders_count,
            paid_last_7,
            payment_rows,
            top_rows,
        ) = match self {
            Self::Sqlite(pool) => {
                let open_cnt: i64 = sqlx::query_scalar(
                    "SELECT CAST(COUNT(*) AS BIGINT) FROM orders WHERE status = 'open'",
                )
                .fetch_one(pool)
                .await?;

                let paid_7 = sqlx::query_as::<_, PaidOrderBrief>(
                    "SELECT paid_at, total_amount FROM orders
                     WHERE status = 'paid' AND paid_at IS NOT NULL AND paid_at >= ? AND paid_at < ?",
                )
                .bind(range_start)
                .bind(today_end)
                .fetch_all(pool)
                .await?;

                let pay_rows: Vec<(String, i64, i64)> = sqlx::query_as(
                    "SELECT p.method,
                            CAST(COALESCE(SUM(p.amount), 0) AS BIGINT),
                            CAST(COUNT(*) AS BIGINT)
                     FROM payments p
                     INNER JOIN orders o ON o.id = p.order_id
                     WHERE o.status = 'paid' AND o.paid_at >= ? AND o.paid_at < ?
                     GROUP BY p.method
                     ORDER BY SUM(p.amount) DESC",
                )
                .bind(today_start)
                .bind(today_end)
                .fetch_all(pool)
                .await?;

                let top: Vec<(Option<String>, String, i64, i64)> = sqlx::query_as(
                    "SELECT oi.product_id,
                            oi.product_name_snapshot,
                            CAST(COALESCE(SUM(oi.quantity), 0) AS BIGINT) AS qty,
                            CAST(COALESCE(SUM(oi.line_total), 0) AS BIGINT) AS rev
                     FROM order_items oi
                     INNER JOIN orders o ON o.id = oi.order_id
                     WHERE o.status = 'paid' AND o.paid_at >= ? AND o.paid_at < ?
                     GROUP BY oi.product_id, oi.product_name_snapshot
                     ORDER BY rev DESC, qty DESC
                     LIMIT 8",
                )
                .bind(today_start)
                .bind(today_end)
                .fetch_all(pool)
                .await?;

                (open_cnt, paid_7, pay_rows, top)
            }
            Self::Postgres(pool) => {
                let open_cnt: i64 = sqlx::query_scalar(
                    "SELECT CAST(COUNT(*) AS BIGINT) FROM orders WHERE status = 'open'",
                )
                .fetch_one(pool)
                .await?;

                let paid_7 = sqlx::query_as::<_, PaidOrderBrief>(
                    "SELECT paid_at, total_amount FROM orders
                     WHERE status = 'paid' AND paid_at IS NOT NULL AND paid_at >= $1 AND paid_at < $2",
                )
                .bind(range_start)
                .bind(today_end)
                .fetch_all(pool)
                .await?;

                let pay_rows: Vec<(String, i64, i64)> = sqlx::query_as(
                    "SELECT p.method,
                            CAST(COALESCE(SUM(p.amount), 0) AS BIGINT),
                            CAST(COUNT(*) AS BIGINT)
                     FROM payments p
                     INNER JOIN orders o ON o.id = p.order_id
                     WHERE o.status = 'paid' AND o.paid_at >= $1 AND o.paid_at < $2
                     GROUP BY p.method
                     ORDER BY SUM(p.amount) DESC",
                )
                .bind(today_start)
                .bind(today_end)
                .fetch_all(pool)
                .await?;

                let top: Vec<(Option<String>, String, i64, i64)> = sqlx::query_as(
                    "SELECT oi.product_id,
                            oi.product_name_snapshot,
                            CAST(COALESCE(SUM(oi.quantity), 0) AS BIGINT) AS qty,
                            CAST(COALESCE(SUM(oi.line_total), 0) AS BIGINT) AS rev
                     FROM order_items oi
                     INNER JOIN orders o ON o.id = oi.order_id
                     WHERE o.status = 'paid' AND o.paid_at >= $1 AND o.paid_at < $2
                     GROUP BY oi.product_id, oi.product_name_snapshot
                     ORDER BY rev DESC, qty DESC
                     LIMIT 8",
                )
                .bind(today_start)
                .bind(today_end)
                .fetch_all(pool)
                .await?;

                (open_cnt, paid_7, pay_rows, top)
            }
        };

        let today_key = today.format("%Y-%m-%d").to_string();
        let mut daily_map: HashMap<String, (i64, i64)> = HashMap::new();
        for offset in 0..=6 {
            let d = (seven_days_ago + Duration::days(offset))
                .format("%Y-%m-%d")
                .to_string();
            daily_map.insert(d, (0, 0));
        }

        let mut today_revenue: i64 = 0;
        let mut paid_orders_count: i64 = 0;
        for row in paid_last_7 {
            let key = time::local_date_key(row.paid_at, tz);
            if let Some(entry) = daily_map.get_mut(&key) {
                entry.0 += row.total_amount;
                entry.1 += 1;
            }
            if key == today_key {
                today_revenue += row.total_amount;
                paid_orders_count += 1;
            }
        }

        let revenue_last_7_days: Vec<DailyRevenuePoint> = (0..=6)
            .map(|offset| {
                let date = (seven_days_ago + Duration::days(offset))
                    .format("%Y-%m-%d")
                    .to_string();
                let (revenue, order_count) = daily_map.get(&date).copied().unwrap_or((0, 0));
                DailyRevenuePoint {
                    date,
                    revenue,
                    order_count,
                }
            })
            .collect();

        let average_order_value = if paid_orders_count > 0 {
            (today_revenue + paid_orders_count / 2) / paid_orders_count
        } else {
            0
        };

        let payment_breakdown = payment_rows
            .into_iter()
            .map(|(method, total_amount, transaction_count)| PaymentMethodBreakdown {
                method,
                total_amount,
                transaction_count,
            })
            .collect();

        let top_products = top_rows
            .into_iter()
            .map(|(product_id, product_name, quantity_sold, revenue)| TopProductSummary {
                product_id,
                product_name,
                quantity_sold,
                revenue,
            })
            .collect();

        Ok(SalesSummaryResponse {
            date: today_key,
            today_revenue,
            paid_orders_count,
            open_orders_count,
            average_order_value,
            open_tables_count,
            total_tables_count,
            current_cash_balance,
            payment_breakdown,
            top_products,
            revenue_last_7_days,
        })
    }
}
