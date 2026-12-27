use std::collections::HashMap;

use chrono::{DateTime, Utc};
use sqlx::FromRow;

use crate::{
    db::{DbPool, time},
    error::{AppError, AppResult},
    models::{
        CashLedgerQuery, HourlySalesPoint, HourlySalesResponse, ListOrdersQuery,
        MenuEngineeringItem, MenuEngineeringResponse, StaffPerformanceItem,
        StaffPerformanceResponse, csv_row, round_pct_1dp,
    },
};

#[derive(Debug, FromRow)]
struct MenuAggRow {
    product_id: Option<String>,
    product_name: String,
    category_name: String,
    quantity_sold: i64,
    revenue: i64,
    total_cogs: i64,
}

#[derive(Debug, FromRow)]
struct PaidOrderBriefHour {
    paid_at: DateTime<Utc>,
    total_amount: i64,
}

#[derive(Debug, FromRow)]
struct StaffOrderAggRow {
    user_id: Option<String>,
    full_name: String,
    role: String,
    paid_orders_count: i64,
    total_revenue: i64,
    cancelled_orders_count: i64,
    refunded_orders_count: i64,
    refunded_amount: i64,
}

impl DbPool {
    pub async fn get_menu_engineering(
        &self,
        from_param: Option<&str>,
        to_param: Option<&str>,
        default_timezone: &str,
    ) -> AppResult<MenuEngineeringResponse> {
        let settings = self.get_store_settings(default_timezone).await?;
        let (from_date, to_date, start_utc, end_utc) =
            time::resolve_period_dates(from_param, to_param, &settings.timezone)?;
        let from_str = from_date.format("%Y-%m-%d").to_string();
        let to_str = to_date.format("%Y-%m-%d").to_string();

        let rows = match self {
            Self::Sqlite(pool) => {
                sqlx::query_as::<_, MenuAggRow>(
                    "SELECT oi.product_id,
                            oi.product_name_snapshot AS product_name,
                            COALESCE(c.name, 'Khác') AS category_name,
                            CAST(COALESCE(SUM(oi.quantity), 0) AS BIGINT) AS quantity_sold,
                            CAST(COALESCE(SUM(oi.line_total), 0) AS BIGINT) AS revenue,
                            CAST(COALESCE(SUM(oi.unit_cost_snapshot * oi.quantity), 0) AS BIGINT) AS total_cogs
                     FROM order_items oi
                     INNER JOIN orders o ON o.id = oi.order_id
                     LEFT JOIN products p ON p.id = oi.product_id
                     LEFT JOIN categories c ON c.id = p.category_id
                     WHERE o.status = 'paid' AND o.paid_at IS NOT NULL
                       AND o.paid_at >= ? AND o.paid_at < ?
                     GROUP BY oi.product_id, oi.product_name_snapshot, COALESCE(c.name, 'Khác')
                     ORDER BY revenue DESC, quantity_sold DESC",
                )
                .bind(start_utc)
                .bind(end_utc)
                .fetch_all(pool)
                .await?
            }
            Self::Postgres(pool) => {
                sqlx::query_as::<_, MenuAggRow>(
                    "SELECT oi.product_id,
                            oi.product_name_snapshot AS product_name,
                            COALESCE(c.name, 'Khác') AS category_name,
                            CAST(COALESCE(SUM(oi.quantity), 0) AS BIGINT) AS quantity_sold,
                            CAST(COALESCE(SUM(oi.line_total), 0) AS BIGINT) AS revenue,
                            CAST(COALESCE(SUM(oi.unit_cost_snapshot * oi.quantity), 0) AS BIGINT) AS total_cogs
                     FROM order_items oi
                     INNER JOIN orders o ON o.id = oi.order_id
                     LEFT JOIN products p ON p.id = oi.product_id
                     LEFT JOIN categories c ON c.id = p.category_id
                     WHERE o.status = 'paid' AND o.paid_at IS NOT NULL
                       AND o.paid_at >= $1 AND o.paid_at < $2
                     GROUP BY oi.product_id, oi.product_name_snapshot, COALESCE(c.name, 'Khác')
                     ORDER BY revenue DESC, quantity_sold DESC",
                )
                .bind(start_utc)
                .bind(end_utc)
                .fetch_all(pool)
                .await?
            }
        };

        let total_quantity_sold: i64 = rows.iter().map(|r| r.quantity_sold).sum();
        let total_revenue: i64 = rows.iter().map(|r| r.revenue).sum();
        let total_gross_profit: i64 = rows
            .iter()
            .map(|r| r.revenue.saturating_sub(r.total_cogs))
            .sum();

        let item_count = rows.len() as f64;
        let avg_quantity_threshold = if item_count > 0.0 {
            (total_quantity_sold as f64 / item_count * 100.0).round() / 100.0
        } else {
            0.0
        };
        let avg_unit_margin_threshold = if total_quantity_sold > 0 {
            (total_gross_profit as f64 / total_quantity_sold as f64).round()
        } else {
            0.0
        };

        let mut stars_count = 0i64;
        let mut plowhorses_count = 0i64;
        let mut puzzles_count = 0i64;
        let mut dogs_count = 0i64;

        let items = rows
            .into_iter()
            .map(|r| {
                let qty = r.quantity_sold.max(0);
                let gross_profit = r.revenue.saturating_sub(r.total_cogs);
                let avg_unit_price = if qty > 0 {
                    (r.revenue as f64 / qty as f64).round() as i64
                } else {
                    0
                };
                let avg_unit_cost = if qty > 0 {
                    (r.total_cogs as f64 / qty as f64).round() as i64
                } else {
                    0
                };
                let unit_margin = avg_unit_price.saturating_sub(avg_unit_cost);
                let margin_percent = if r.revenue > 0 {
                    round_pct_1dp(gross_profit as f64 * 100.0 / r.revenue as f64)
                } else {
                    0.0
                };
                let high_pop = qty as f64 >= avg_quantity_threshold;
                let high_profit = (unit_margin as f64) >= avg_unit_margin_threshold;
                let quadrant = match (high_pop, high_profit) {
                    (true, true) => {
                        stars_count += 1;
                        "star"
                    }
                    (true, false) => {
                        plowhorses_count += 1;
                        "plowhorse"
                    }
                    (false, true) => {
                        puzzles_count += 1;
                        "puzzle"
                    }
                    (false, false) => {
                        dogs_count += 1;
                        "dog"
                    }
                }
                .to_string();

                MenuEngineeringItem {
                    product_id: r.product_id,
                    product_name: r.product_name,
                    category_name: r.category_name,
                    quantity_sold: qty,
                    revenue: r.revenue,
                    total_cogs: r.total_cogs,
                    gross_profit,
                    avg_unit_price,
                    avg_unit_cost,
                    unit_margin,
                    margin_percent,
                    quadrant,
                }
            })
            .collect();

        Ok(MenuEngineeringResponse {
            from: from_str,
            to: to_str,
            total_quantity_sold,
            total_revenue,
            total_gross_profit,
            avg_quantity_threshold,
            avg_unit_margin_threshold,
            stars_count,
            plowhorses_count,
            puzzles_count,
            dogs_count,
            items,
        })
    }

    pub async fn get_hourly_sales(
        &self,
        from_param: Option<&str>,
        to_param: Option<&str>,
        default_timezone: &str,
    ) -> AppResult<HourlySalesResponse> {
        let settings = self.get_store_settings(default_timezone).await?;
        let tz = settings.timezone.as_str();
        let (from_date, to_date, start_utc, end_utc) =
            time::resolve_period_dates(from_param, to_param, tz)?;
        let from_str = from_date.format("%Y-%m-%d").to_string();
        let to_str = to_date.format("%Y-%m-%d").to_string();

        let rows = match self {
            Self::Sqlite(pool) => {
                sqlx::query_as::<_, PaidOrderBriefHour>(
                    "SELECT paid_at, total_amount
                     FROM orders
                     WHERE status = 'paid' AND paid_at IS NOT NULL
                       AND paid_at >= ? AND paid_at < ?",
                )
                .bind(start_utc)
                .bind(end_utc)
                .fetch_all(pool)
                .await?
            }
            Self::Postgres(pool) => {
                sqlx::query_as::<_, PaidOrderBriefHour>(
                    "SELECT paid_at, total_amount
                     FROM orders
                     WHERE status = 'paid' AND paid_at IS NOT NULL
                       AND paid_at >= $1 AND paid_at < $2",
                )
                .bind(start_utc)
                .bind(end_utc)
                .fetch_all(pool)
                .await?
            }
        };

        let mut buckets: [(i64, i64); 24] = [(0, 0); 24];
        let mut total_orders = 0i64;
        let mut total_revenue = 0i64;
        for r in rows {
            let h = time::local_hour_from_utc(r.paid_at, tz) as usize;
            if h < 24 {
                buckets[h].0 += 1;
                buckets[h].1 = buckets[h].1.saturating_add(r.total_amount);
            }
            total_orders += 1;
            total_revenue = total_revenue.saturating_add(r.total_amount);
        }

        let mut peak_hour: Option<i32> = None;
        let mut peak_rev: i64 = 0;
        let hours: Vec<HourlySalesPoint> = buckets
            .iter()
            .enumerate()
            .map(|(h, &(order_count, revenue))| {
                if revenue > peak_rev {
                    peak_rev = revenue;
                    peak_hour = Some(h as i32);
                }
                HourlySalesPoint {
                    hour: h as i32,
                    label: format!("{:02}:00", h),
                    order_count,
                    revenue,
                }
            })
            .collect();

        Ok(HourlySalesResponse {
            from: from_str,
            to: to_str,
            total_orders,
            total_revenue,
            peak_hour,
            hours,
        })
    }

    pub async fn get_staff_performance(
        &self,
        from_param: Option<&str>,
        to_param: Option<&str>,
        default_timezone: &str,
    ) -> AppResult<StaffPerformanceResponse> {
        let settings = self.get_store_settings(default_timezone).await?;
        let tz = settings.timezone.as_str();
        let (from_date, to_date, start_utc, end_utc) =
            time::resolve_period_dates(from_param, to_param, tz)?;
        let from_str = from_date.format("%Y-%m-%d").to_string();
        let to_str = to_date.format("%Y-%m-%d").to_string();

        // Fetch paid and cancelled/refunded separately for clean portable attribution
        let (paid_rows, bad_rows): (Vec<(Option<String>, String, String, i64, i64)>, Vec<(Option<String>, String, String, String, i64, i64)>) = match self {
            Self::Sqlite(pool) => {
                let paid = sqlx::query_as(
                    "SELECT o.created_by, COALESCE(u.full_name, 'Không xác định'), COALESCE(u.role, 'cashier'),
                            CAST(COUNT(*) AS BIGINT),
                            CAST(COALESCE(SUM(o.total_amount), 0) AS BIGINT)
                     FROM orders o
                     LEFT JOIN users u ON u.id = o.created_by
                     WHERE o.status = 'paid' AND o.paid_at IS NOT NULL
                       AND o.paid_at >= ? AND o.paid_at < ?
                     GROUP BY o.created_by, COALESCE(u.full_name, 'Không xác định'), COALESCE(u.role, 'cashier')",
                )
                .bind(start_utc)
                .bind(end_utc)
                .fetch_all(pool)
                .await?;

                let bad = sqlx::query_as(
                    "SELECT COALESCE(o.cancelled_by, o.created_by),
                            COALESCE(u.full_name, 'Không xác định'),
                            COALESCE(u.role, 'cashier'),
                            o.status,
                            CAST(COUNT(*) AS BIGINT),
                            CAST(COALESCE(SUM(o.total_amount), 0) AS BIGINT)
                     FROM orders o
                     LEFT JOIN users u ON u.id = COALESCE(o.cancelled_by, o.created_by)
                     WHERE o.status IN ('cancelled', 'refunded')
                       AND COALESCE(o.cancelled_at, o.updated_at) >= ?
                       AND COALESCE(o.cancelled_at, o.updated_at) < ?
                     GROUP BY COALESCE(o.cancelled_by, o.created_by), COALESCE(u.full_name, 'Không xác định'), COALESCE(u.role, 'cashier'), o.status",
                )
                .bind(start_utc)
                .bind(end_utc)
                .fetch_all(pool)
                .await?;
                (paid, bad)
            }
            Self::Postgres(pool) => {
                let paid = sqlx::query_as(
                    "SELECT o.created_by, COALESCE(u.full_name, 'Không xác định'), COALESCE(u.role, 'cashier'),
                            CAST(COUNT(*) AS BIGINT),
                            CAST(COALESCE(SUM(o.total_amount), 0) AS BIGINT)
                     FROM orders o
                     LEFT JOIN users u ON u.id = o.created_by
                     WHERE o.status = 'paid' AND o.paid_at IS NOT NULL
                       AND o.paid_at >= $1 AND o.paid_at < $2
                     GROUP BY o.created_by, COALESCE(u.full_name, 'Không xác định'), COALESCE(u.role, 'cashier')",
                )
                .bind(start_utc)
                .bind(end_utc)
                .fetch_all(pool)
                .await?;

                let bad = sqlx::query_as(
                    "SELECT COALESCE(o.cancelled_by, o.created_by),
                            COALESCE(u.full_name, 'Không xác định'),
                            COALESCE(u.role, 'cashier'),
                            o.status,
                            CAST(COUNT(*) AS BIGINT),
                            CAST(COALESCE(SUM(o.total_amount), 0) AS BIGINT)
                     FROM orders o
                     LEFT JOIN users u ON u.id = COALESCE(o.cancelled_by, o.created_by)
                     WHERE o.status IN ('cancelled', 'refunded')
                       AND COALESCE(o.cancelled_at, o.updated_at) >= $1
                       AND COALESCE(o.cancelled_at, o.updated_at) < $2
                     GROUP BY COALESCE(o.cancelled_by, o.created_by), COALESCE(u.full_name, 'Không xác định'), COALESCE(u.role, 'cashier'), o.status",
                )
                .bind(start_utc)
                .bind(end_utc)
                .fetch_all(pool)
                .await?;
                (paid, bad)
            }
        };

        let mut map: HashMap<Option<String>, StaffOrderAggRow> = HashMap::new();
        for (uid, name, role, cnt, rev) in paid_rows {
            let e = map.entry(uid.clone()).or_insert_with(|| StaffOrderAggRow {
                user_id: uid,
                full_name: name,
                role,
                paid_orders_count: 0,
                total_revenue: 0,
                cancelled_orders_count: 0,
                refunded_orders_count: 0,
                refunded_amount: 0,
            });
            e.paid_orders_count += cnt;
            e.total_revenue = e.total_revenue.saturating_add(rev);
        }
        for (uid, name, role, status, cnt, amt) in bad_rows {
            let e = map.entry(uid.clone()).or_insert_with(|| StaffOrderAggRow {
                user_id: uid,
                full_name: name,
                role,
                paid_orders_count: 0,
                total_revenue: 0,
                cancelled_orders_count: 0,
                refunded_orders_count: 0,
                refunded_amount: 0,
            });
            if status == "cancelled" {
                e.cancelled_orders_count += cnt;
            } else {
                e.refunded_orders_count += cnt;
                e.refunded_amount = e.refunded_amount.saturating_add(amt);
            }
        }

        let mut items: Vec<StaffPerformanceItem> = map
            .into_values()
            .map(|r| {
                let avg_order_value = if r.paid_orders_count > 0 {
                    (r.total_revenue as f64 / r.paid_orders_count as f64).round() as i64
                } else {
                    0
                };
                StaffPerformanceItem {
                    user_id: r.user_id,
                    full_name: r.full_name,
                    role: r.role,
                    paid_orders_count: r.paid_orders_count,
                    total_revenue: r.total_revenue,
                    avg_order_value,
                    cancelled_orders_count: r.cancelled_orders_count,
                    refunded_orders_count: r.refunded_orders_count,
                    refunded_amount: r.refunded_amount,
                }
            })
            .collect();
        items.sort_by(|a, b| b.total_revenue.cmp(&a.total_revenue).then(a.full_name.cmp(&b.full_name)));

        Ok(StaffPerformanceResponse {
            from: from_str,
            to: to_str,
            items,
        })
    }

    pub async fn export_report_csv(
        &self,
        report: &str,
        from_param: Option<&str>,
        to_param: Option<&str>,
        default_timezone: &str,
    ) -> AppResult<(String, String)> {
        let report_key = report.trim().to_ascii_lowercase();
        let settings = self.get_store_settings(default_timezone).await?;
        let tz = settings.timezone.as_str();
        let (from_date, to_date, _, _) =
            time::resolve_period_dates(from_param, to_param, tz)?;
        let from_str = from_date.format("%Y-%m-%d").to_string();
        let to_str = to_date.format("%Y-%m-%d").to_string();

        // Always prepend UTF-8 BOM for Microsoft Excel compatibility with Vietnamese diacritics.
        let mut csv = String::from("\u{FEFF}");

        match report_key.as_str() {
            "pnl" => {
                let pnl = self.get_pnl_statement(Some(&from_str), Some(&to_str), tz).await?;
                csv.push_str(&csv_row(&["Chỉ tiêu".into(), "Giá trị (VNĐ / %)".into(), "Ghi chú".into()]));
                csv.push_str(&csv_row(&["Kỳ báo cáo".into(), format!("{} đến {}", pnl.from, pnl.to), format!("{} ngày", pnl.days_count)]));
                csv.push_str(&csv_row(&["Doanh thu gộp (Gross Sales)".into(), pnl.gross_sales.to_string(), format!("{} đơn đã thanh toán", pnl.paid_orders_count)]));
                csv.push_str(&csv_row(&["Giảm giá thủ công".into(), (-pnl.manual_discounts).to_string(), "".into()]));
                csv.push_str(&csv_row(&["Giảm giá khuyến mãi".into(), (-pnl.promotion_discounts).to_string(), "".into()]));
                csv.push_str(&csv_row(&["Giảm giá đổi điểm".into(), (-pnl.points_discounts).to_string(), "".into()]));
                csv.push_str(&csv_row(&["Tổng giảm giá".into(), (-pnl.total_discounts).to_string(), "".into()]));
                csv.push_str(&csv_row(&["Doanh thu thuần (Net Revenue)".into(), pnl.net_revenue.to_string(), "".into()]));
                csv.push_str(&csv_row(&["Giá vốn bán hàng (COGS Snapshot)".into(), (-pnl.cogs_from_sales).to_string(), "".into()]));
                csv.push_str(&csv_row(&["Hao hụt / Kiểm kho âm".into(), (-pnl.inventory_waste_cost).to_string(), "".into()]));
                csv.push_str(&csv_row(&["Tổng giá vốn (Total COGS)".into(), (-pnl.total_cogs).to_string(), "".into()]));
                csv.push_str(&csv_row(&["Lợi nhuận gộp (Gross Profit)".into(), pnl.gross_profit.to_string(), format!("Biên {:.1}%", pnl.gross_margin_percent)]));
                csv.push_str(&csv_row(&["Định phí (Fixed OPEX)".into(), (-pnl.fixed_expenses).to_string(), "".into()]));
                csv.push_str(&csv_row(&["Biến phí (Variable OPEX)".into(), (-pnl.variable_expenses).to_string(), "".into()]));
                for b in &pnl.expense_breakdown {
                    let ct = if b.cost_type == "fixed" { "Định phí" } else { "Biến phí" };
                    csv.push_str(&csv_row(&[format!("  - {}", b.category_name), (-b.amount).to_string(), format!("{} ({} khoản)", ct, b.expense_count)]));
                }
                csv.push_str(&csv_row(&["Tổng chi phí vận hành (OPEX)".into(), (-pnl.total_opex).to_string(), "".into()]));
                csv.push_str(&csv_row(&["Lợi nhuận ròng (Net Profit)".into(), pnl.net_profit.to_string(), format!("Tỷ suất {:.1}%", pnl.net_margin_percent)]));
                csv.push_str(&csv_row(&["Điểm hòa vốn kỳ (Break-even Revenue)".into(), pnl.break_even_revenue.to_string(), format!("Hòa vốn/ngày: {} VNĐ", pnl.daily_break_even_revenue)]));
                csv.push_str(&csv_row(&["Hoàn tiền trong kỳ (tham chiếu)".into(), pnl.refunded_amount.to_string(), format!("{} đơn hoàn", pnl.refunded_orders_count)]));
                csv.push_str(&csv_row(&["Thuế VAT đã thu (tham chiếu)".into(), pnl.vat_collected.to_string(), "".into()]));
                csv.push_str(&csv_row(&["Quỹ lương ước tính theo chấm công (tham chiếu)".into(), pnl.estimated_payroll.to_string(), "".into()]));
            }
            "orders" => {
                let res = self
                    .list_orders(
                        &ListOrdersQuery {
                            status: None,
                            channel: None,
                            table_id: None,
                            search: None,
                            date: None,
                            from_date: Some(from_str.clone()),
                            to_date: Some(to_str.clone()),
                            page: Some(1),
                            page_size: Some(5000),
                        },
                        tz,
                    )
                    .await?;
                csv.push_str(&csv_row(&[
                    "Mã HĐ".into(),
                    "Kênh".into(),
                    "Trạng thái".into(),
                    "Tạm tính".into(),
                    "Giảm giá tay".into(),
                    "Giảm KM".into(),
                    "Giảm điểm".into(),
                    "VAT".into(),
                    "Tổng tiền".into(),
                    "Thu ngân".into(),
                    "Thời gian tạo".into(),
                    "Thời gian thanh toán".into(),
                ]));
                for item in res.items {
                    let o = item.order;
                    csv.push_str(&csv_row(&[
                        o.invoice_number,
                        o.channel,
                        o.status,
                        o.subtotal.to_string(),
                        o.discount_amount.to_string(),
                        o.promotion_discount_amount.to_string(),
                        o.points_discount_amount.to_string(),
                        o.vat_amount.to_string(),
                        o.total_amount.to_string(),
                        o.created_by_name.unwrap_or_default(),
                        o.created_at.to_rfc3339(),
                        o.paid_at.map(|d| d.to_rfc3339()).unwrap_or_default(),
                    ]));
                }
            }
            "cash_ledger" => {
                let res = self
                    .list_cash_ledger(
                        &CashLedgerQuery {
                            invoice_number: None,
                            cashier_id: None,
                            entry_type: None,
                            search: None,
                            date: None,
                            from_date: Some(from_str.clone()),
                            to_date: Some(to_str.clone()),
                            page: Some(1),
                            page_size: Some(5000),
                        },
                        tz,
                    )
                    .await?;
                csv.push_str(&csv_row(&[
                    "Thời gian".into(),
                    "Mã HĐ".into(),
                    "Loại bút toán".into(),
                    "Phải thu".into(),
                    "Khách đưa".into(),
                    "Tiền thối".into(),
                    "Biến động két".into(),
                    "Số dư sau GD".into(),
                    "Thu ngân".into(),
                    "Ghi chú".into(),
                ]));
                for e in res.items {
                    csv.push_str(&csv_row(&[
                        e.created_at.to_rfc3339(),
                        e.invoice_number,
                        e.entry_type,
                        e.cash_due.to_string(),
                        e.cash_received.to_string(),
                        e.change_given.to_string(),
                        e.net_cash_delta.to_string(),
                        e.running_balance.to_string(),
                        e.cashier_name.unwrap_or_default(),
                        e.note,
                    ]));
                }
            }
            "menu_engineering" => {
                let res = self
                    .get_menu_engineering(Some(&from_str), Some(&to_str), tz)
                    .await?;
                csv.push_str(&csv_row(&[
                    "Tên món".into(),
                    "Danh mục".into(),
                    "Số lượng bán".into(),
                    "Doanh thu".into(),
                    "Tổng giá vốn".into(),
                    "Lợi nhuận gộp".into(),
                    "Giá bán TB".into(),
                    "Giá vốn TB".into(),
                    "Lãi gộp/ly".into(),
                    "Biên LN (%)".into(),
                    "Phân nhóm".into(),
                ]));
                for item in res.items {
                    csv.push_str(&csv_row(&[
                        item.product_name,
                        item.category_name,
                        item.quantity_sold.to_string(),
                        item.revenue.to_string(),
                        item.total_cogs.to_string(),
                        item.gross_profit.to_string(),
                        item.avg_unit_price.to_string(),
                        item.avg_unit_cost.to_string(),
                        item.unit_margin.to_string(),
                        format!("{:.1}", item.margin_percent),
                        item.quadrant,
                    ]));
                }
            }
            "payables" => {
                let res = self.get_payables_summary(tz).await?;
                csv.push_str(&csv_row(&[
                    "Mã NCC".into(),
                    "Tên nhà cung cấp".into(),
                    "Số phiếu chưa trả".into(),
                    "Số phiếu quá hạn".into(),
                    "Tổng nợ phải trả".into(),
                    "Nợ quá hạn".into(),
                    "Hạn gần nhất".into(),
                ]));
                for item in res.suppliers {
                    csv.push_str(&csv_row(&[
                        item.supplier_code,
                        item.supplier_name,
                        item.unpaid_po_count.to_string(),
                        item.overdue_po_count.to_string(),
                        item.outstanding_balance.to_string(),
                        item.overdue_amount.to_string(),
                        item.earliest_due_date.unwrap_or_default(),
                    ]));
                }
            }
            "payroll" => {
                let res = self
                    .get_payroll_summary(Some(&from_str), Some(&to_str), tz)
                    .await?;
                csv.push_str(&csv_row(&[
                    "Tài khoản".into(),
                    "Họ tên".into(),
                    "Vai trò".into(),
                    "Loại hình".into(),
                    "Số buổi".into(),
                    "Số ngày công".into(),
                    "Tổng phút".into(),
                    "Tổng giờ".into(),
                    "Lương cơ bản (ước tính)".into(),
                    "Phụ cấp (ước tính)".into(),
                    "Tổng lương ước tính".into(),
                ]));
                for item in res.items {
                    csv.push_str(&csv_row(&[
                        item.username,
                        item.full_name,
                        item.role,
                        item.employment_type,
                        item.session_count.to_string(),
                        item.attendance_days.to_string(),
                        item.worked_minutes.to_string(),
                        format!("{:.2}", item.worked_hours),
                        item.base_pay.to_string(),
                        item.allowance_pay.to_string(),
                        item.estimated_wage.to_string(),
                    ]));
                }
            }
            other => {
                return Err(AppError::BadRequest(format!(
                    "Loại báo cáo CSV '{}' không hợp lệ. Chỉ chấp nhận: pnl, orders, cash_ledger, menu_engineering, payables, payroll.",
                    other
                )));
            }
        }

        let filename = format!("cafe-{}-{}-{}.csv", report_key, from_str, to_str);
        Ok((filename, csv))
    }
}
