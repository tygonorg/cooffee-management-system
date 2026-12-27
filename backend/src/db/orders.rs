use std::collections::{HashMap, HashSet};

use chrono::{DateTime, Duration, Utc};
use sqlx::{Postgres, QueryBuilder, Sqlite, Transaction};
use uuid::Uuid;

use crate::{
    db::{DbPool, crm, finance, promotions, recipes, time},
    error::{AppError, AppResult},
    models::{
        AddOrderItemsRequest, CancelOrderRequest, CashLedgerEntry, CreateOrderRequest,
        ListOrdersQuery, OrderDetail, OrderItemDetail, OrderItemInput, OrderItemModifier,
        OrderItemRow, OrderListItem, OrderListResponse, OrderRow, PayOrderRequest, PaymentInput,
        PaymentRecord, RefundOrderRequest, SplitOrderRequest, SplitOrderResponse,
        UpdateOrderItemRequest, UpdateOrderRequest, compute_order_totals_with_crm,
        compute_promotion_discount, parse_combo_items_json, payment_method_to_fund_info,
        validate_channel, validate_discount, validate_order_status, validate_payment_method,
    },
};

pub(crate) struct PreparedOrderItem {
    pub(crate) product_id: String,
    pub(crate) variant_id: Option<String>,
    pub(crate) product_name_snapshot: String,
    pub(crate) variant_name_snapshot: String,
    pub(crate) unit_price: i64,
    pub(crate) quantity: i32,
    pub(crate) line_total: i64,
    pub(crate) notes: String,
    pub(crate) modifiers: Vec<PreparedModifier>,
}

pub(crate) struct PreparedModifier {
    pub(crate) modifier_option_id: String,
    pub(crate) group_name_snapshot: String,
    pub(crate) option_name_snapshot: String,
    pub(crate) price_adjustment: i64,
}

struct ValidatedPayment {
    method: String,
    amount: i64,
    cash_received: Option<i64>,
    change_given: Option<i64>,
    reference_code: Option<String>,
}

impl DbPool {
    // ------------------------------------------------------------------
    // Prepare order item snapshots from live menu
    // ------------------------------------------------------------------
    pub(crate) async fn prepare_order_items(&self, inputs: &[OrderItemInput]) -> AppResult<Vec<PreparedOrderItem>> {
        if inputs.is_empty() {
            return Ok(Vec::new());
        }
        let mod_groups = self.list_modifier_groups().await?;
        let mut opt_lookup = HashMap::new();
        let mut group_lookup = HashMap::new();
        for g in &mod_groups {
            group_lookup.insert(g.id.clone(), g);
            for o in &g.options {
                opt_lookup.insert(o.id.clone(), (g, o));
            }
        }

        let mut prepared = Vec::with_capacity(inputs.len());
        for input in inputs {
            if input.quantity <= 0 {
                return Err(AppError::BadRequest(
                    "Số lượng món phải lớn hơn 0.".to_string(),
                ));
            }
            let product = self.get_product_by_id(&input.product_id).await.map_err(|_| {
                AppError::BadRequest(format!("Không tìm thấy món '{}'.", input.product_id))
            })?;
            if product.status != "available" {
                return Err(AppError::BadRequest(format!(
                    "Món '{}' hiện đang tạm hết hoặc ngừng bán.",
                    product.name
                )));
            }

            // Variant resolution
            let (variant_id, variant_name, variant_adj) = if let Some(ref vid) =
                input.variant_id.as_deref().map(str::trim).filter(|s| !s.is_empty())
            {
                let v = product
                    .variants
                    .iter()
                    .find(|v| v.id == *vid)
                    .ok_or_else(|| {
                        AppError::BadRequest(format!(
                            "Size/biến thể không hợp lệ cho món '{}'.",
                            product.name
                        ))
                    })?;
                (Some(v.id.clone()), v.name.clone(), v.price_adjustment)
            } else if let Some(default_v) = product
                .variants
                .iter()
                .find(|v| v.is_default)
                .or_else(|| product.variants.first())
            {
                (
                    Some(default_v.id.clone()),
                    default_v.name.clone(),
                    default_v.price_adjustment,
                )
            } else {
                (None, String::new(), 0)
            };

            // Modifier resolution & validation
            let allowed_groups: HashSet<&str> =
                product.modifier_group_ids.iter().map(String::as_str).collect();
            let mut seen_opts = HashSet::new();
            let mut count_by_group: HashMap<String, usize> = HashMap::new();
            let mut mods = Vec::new();
            let mut mod_adj_sum: i64 = 0;

            for opt_id in &input.modifier_option_ids {
                let oid = opt_id.trim();
                if oid.is_empty() || !seen_opts.insert(oid.to_string()) {
                    continue;
                }
                let (group, opt) = opt_lookup.get(oid).ok_or_else(|| {
                    AppError::BadRequest(format!("Tùy chọn '{}' không tồn tại.", oid))
                })?;
                if !allowed_groups.is_empty() && !allowed_groups.contains(group.id.as_str()) {
                    return Err(AppError::BadRequest(format!(
                        "Tùy chọn '{}' không áp dụng cho món '{}'.",
                        opt.name, product.name
                    )));
                }
                if !opt.is_available {
                    return Err(AppError::BadRequest(format!(
                        "Tùy chọn '{}' hiện đang tạm hết.",
                        opt.name
                    )));
                }
                let entry = count_by_group.entry(group.id.clone()).or_insert(0);
                *entry += 1;
                if group.selection_type == "single" && *entry > 1 {
                    return Err(AppError::BadRequest(format!(
                        "Nhóm '{}' chỉ được chọn tối đa 1 lựa chọn.",
                        group.name
                    )));
                }
                mod_adj_sum = mod_adj_sum.saturating_add(opt.price_adjustment);
                mods.push(PreparedModifier {
                    modifier_option_id: opt.id.clone(),
                    group_name_snapshot: group.name.clone(),
                    option_name_snapshot: opt.name.clone(),
                    price_adjustment: opt.price_adjustment,
                });
            }

            for gid in &product.modifier_group_ids {
                if let Some(group) = group_lookup.get(gid) {
                    if group.is_required && count_by_group.get(gid).copied().unwrap_or(0) == 0 {
                        return Err(AppError::BadRequest(format!(
                            "Món '{}' yêu cầu chọn '{}'.",
                            product.name, group.name
                        )));
                    }
                }
            }

            let unit_price = product
                .base_price
                .saturating_add(variant_adj)
                .saturating_add(mod_adj_sum)
                .max(0);
            let line_total = unit_price.saturating_mul(i64::from(input.quantity));

            prepared.push(PreparedOrderItem {
                product_id: product.id,
                variant_id,
                product_name_snapshot: product.name,
                variant_name_snapshot: variant_name,
                unit_price,
                quantity: input.quantity,
                line_total,
                notes: input.notes.trim().to_string(),
                modifiers: mods,
            });
        }

        Ok(prepared)
    }

    // ------------------------------------------------------------------
    // Create order (draft or instant pay)
    // ------------------------------------------------------------------
    pub async fn create_order(
        &self,
        req: CreateOrderRequest,
        actor_id: &str,
        default_timezone: &str,
    ) -> AppResult<OrderDetail> {
        let channel = validate_channel(&req.channel)?;
        let (discount_type, discount_value) = validate_discount(&req.discount_type, req.discount_value)?;
        let delivery_source = if channel == "delivery" {
            req.delivery_source
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned)
        } else {
            None
        };

        let table_id = if channel == "dine_in" {
            req.table_id
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned)
        } else {
            None
        };

        if let Some(ref tid) = table_id {
            let table = self
                .get_table_row(tid)
                .await
                .map_err(|_| AppError::BadRequest("Bàn được chọn không tồn tại.".to_string()))?;
            if !table.is_active {
                return Err(AppError::BadRequest(
                    "Bàn được chọn đang tạm ngưng hoạt động.".to_string(),
                ));
            }
        }

        let prepared_items = self.prepare_order_items(&req.items).await?;
        let settings = self.get_store_settings(default_timezone).await?;
        let vat_percent = settings.vat_percent;

        let req_customer_id = req
            .customer_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);
        let req_promo_id = req
            .promotion_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);
        let req_promo_code = req
            .promotion_code
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);
        let points_to_redeem = req.points_to_redeem.unwrap_or(0);
        if points_to_redeem < 0 {
            return Err(AppError::BadRequest(
                "Số điểm đổi không được âm.".to_string(),
            ));
        }
        if points_to_redeem > 0 && req_customer_id.is_none() {
            return Err(AppError::BadRequest(
                "Vui lòng gắn khách hàng trước khi đổi điểm tích lũy.".to_string(),
            ));
        }

        let subtotal: i64 = prepared_items.iter().map(|i| i.line_total).sum();
        let mut item_qty: HashMap<String, i32> = HashMap::new();
        for it in &prepared_items {
            *item_qty.entry(it.product_id.clone()).or_insert(0) += it.quantity;
        }

        let pay_now = !req.payments.is_empty();
        if pay_now && prepared_items.is_empty() {
            return Err(AppError::BadRequest(
                "Không thể thanh toán đơn hàng chưa có món.".to_string(),
            ));
        }

        let now = Utc::now();
        let prefix = time::format_invoice_date_prefix(now, &settings.timezone);
        let order_id = Uuid::new_v4().to_string();
        let initial_status = if pay_now { "paid" } else { "open" };
        let paid_at = if pay_now { Some(now) } else { None };
        let needs_crm_lock = req_customer_id.is_some()
            || req_promo_id.is_some()
            || req_promo_code.is_some();

        match self {
            Self::Sqlite(pool) => {
                let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
                let invoice_number = next_invoice_number_sqlite(&mut tx, &prefix).await?;

                let points_discount_amount = if let Some(ref cid) = req_customer_id {
                    crm::check_customer_for_order_sqlite(
                        &mut tx,
                        cid,
                        points_to_redeem,
                        settings.loyalty_redeem_vnd_per_point,
                    )
                    .await?
                } else {
                    0
                };

                let (resolved_promo_id, resolved_promo_code, promo_discount_amount) =
                    match promotions::resolve_and_validate_promo_sqlite(
                        &mut tx,
                        req_promo_id.as_deref(),
                        req_promo_code.as_deref(),
                        &item_qty,
                        subtotal,
                        now,
                        &settings.timezone,
                    )
                    .await?
                    {
                        Some((p, disc)) => (Some(p.id), p.code.or(Some(p.name)), disc),
                        None => (None, None, 0),
                    };

                let (discount_amount, vat_amount, total_amount) = compute_order_totals_with_crm(
                    subtotal,
                    &discount_type,
                    discount_value,
                    promo_discount_amount,
                    points_discount_amount,
                    vat_percent,
                );

                let validated_payments = if pay_now {
                    validate_payments(&req.payments, total_amount)?
                } else {
                    Vec::new()
                };

                sqlx::query(
                    "INSERT INTO orders (
                        id, invoice_number, channel, delivery_source, table_id, status,
                        subtotal, discount_type, discount_value, discount_amount,
                        vat_percent, vat_amount, total_amount,
                        customer_id, promotion_id, promotion_code_snapshot,
                        promotion_discount_amount, points_redeemed, points_discount_amount, points_earned,
                        notes, created_by, paid_at, created_at, updated_at
                    ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 0, ?, ?, ?, ?, ?)",
                )
                .bind(&order_id)
                .bind(&invoice_number)
                .bind(&channel)
                .bind(&delivery_source)
                .bind(&table_id)
                .bind(initial_status)
                .bind(subtotal)
                .bind(&discount_type)
                .bind(discount_value)
                .bind(discount_amount)
                .bind(vat_percent)
                .bind(vat_amount)
                .bind(total_amount)
                .bind(&req_customer_id)
                .bind(&resolved_promo_id)
                .bind(&resolved_promo_code)
                .bind(promo_discount_amount)
                .bind(points_to_redeem)
                .bind(points_discount_amount)
                .bind(req.notes.trim())
                .bind(actor_id)
                .bind(paid_at)
                .bind(now)
                .bind(now)
                .execute(&mut *tx)
                .await?;

                insert_prepared_items_sqlite(&mut tx, &order_id, &prepared_items, now).await?;

                if pay_now {
                    apply_payments_sqlite(
                        &mut tx,
                        &order_id,
                        &invoice_number,
                        &validated_payments,
                        actor_id,
                        &settings.timezone,
                        now,
                    )
                    .await?;
                    recipes::deduct_inventory_and_snapshot_cogs_sqlite(
                        &mut tx,
                        &order_id,
                        &invoice_number,
                        actor_id,
                        now,
                    )
                    .await?;
                    if let Some(ref pid) = resolved_promo_id {
                        promotions::increment_promo_usage_sqlite(&mut tx, pid, now).await?;
                    }
                    if let Some(ref cid) = req_customer_id {
                        crm::apply_loyalty_on_pay_sqlite(
                            &mut tx,
                            &order_id,
                            &invoice_number,
                            cid,
                            points_to_redeem,
                            total_amount,
                            &settings,
                            actor_id,
                            now,
                        )
                        .await?;
                    }
                    if let Some(ref tid) = table_id {
                        sync_table_status_sqlite(&mut tx, tid, now).await?;
                    }
                } else if let Some(ref tid) = table_id {
                    sqlx::query("UPDATE cafe_tables SET status = 'occupied', updated_at = ? WHERE id = ?")
                        .bind(now)
                        .bind(tid)
                        .execute(&mut *tx)
                        .await?;
                }

                tx.commit().await?;
            }
            Self::Postgres(pool) => {
                let mut tx = pool.begin().await?;
                // Strict global lock order: 71001 < 71002 < 71003 < 71004 < 71005 < row locks
                let invoice_number = next_invoice_number_pg(&mut tx, &prefix).await?;
                if pay_now {
                    if req
                        .payments
                        .iter()
                        .any(|p| p.method.trim().eq_ignore_ascii_case("cash"))
                    {
                        sqlx::query("SELECT pg_advisory_xact_lock(71002)")
                            .execute(&mut *tx)
                            .await?;
                    }
                    sqlx::query("SELECT pg_advisory_xact_lock(71003)")
                        .execute(&mut *tx)
                        .await?;
                    sqlx::query("SELECT pg_advisory_xact_lock(71004)")
                        .execute(&mut *tx)
                        .await?;
                }
                if needs_crm_lock {
                    sqlx::query("SELECT pg_advisory_xact_lock(71005)")
                        .execute(&mut *tx)
                        .await?;
                }
                if pay_now {
                    sqlx::query("SELECT pg_advisory_xact_lock(71006)")
                        .execute(&mut *tx)
                        .await?;
                }

                let points_discount_amount = if let Some(ref cid) = req_customer_id {
                    crm::check_customer_for_order_pg(
                        &mut tx,
                        cid,
                        points_to_redeem,
                        settings.loyalty_redeem_vnd_per_point,
                    )
                    .await?
                } else {
                    0
                };

                let (resolved_promo_id, resolved_promo_code, promo_discount_amount) =
                    match promotions::resolve_and_validate_promo_pg(
                        &mut tx,
                        req_promo_id.as_deref(),
                        req_promo_code.as_deref(),
                        &item_qty,
                        subtotal,
                        now,
                        &settings.timezone,
                    )
                    .await?
                    {
                        Some((p, disc)) => (Some(p.id), p.code.or(Some(p.name)), disc),
                        None => (None, None, 0),
                    };

                let (discount_amount, vat_amount, total_amount) = compute_order_totals_with_crm(
                    subtotal,
                    &discount_type,
                    discount_value,
                    promo_discount_amount,
                    points_discount_amount,
                    vat_percent,
                );

                let validated_payments = if pay_now {
                    validate_payments(&req.payments, total_amount)?
                } else {
                    Vec::new()
                };

                sqlx::query(
                    "INSERT INTO orders (
                        id, invoice_number, channel, delivery_source, table_id, status,
                        subtotal, discount_type, discount_value, discount_amount,
                        vat_percent, vat_amount, total_amount,
                        customer_id, promotion_id, promotion_code_snapshot,
                        promotion_discount_amount, points_redeemed, points_discount_amount, points_earned,
                        notes, created_by, paid_at, created_at, updated_at
                    ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18, $19, 0, $20, $21, $22, $23, $24)",
                )
                .bind(&order_id)
                .bind(&invoice_number)
                .bind(&channel)
                .bind(&delivery_source)
                .bind(&table_id)
                .bind(initial_status)
                .bind(subtotal)
                .bind(&discount_type)
                .bind(discount_value)
                .bind(discount_amount)
                .bind(vat_percent)
                .bind(vat_amount)
                .bind(total_amount)
                .bind(&req_customer_id)
                .bind(&resolved_promo_id)
                .bind(&resolved_promo_code)
                .bind(promo_discount_amount)
                .bind(points_to_redeem)
                .bind(points_discount_amount)
                .bind(req.notes.trim())
                .bind(actor_id)
                .bind(paid_at)
                .bind(now)
                .bind(now)
                .execute(&mut *tx)
                .await?;

                insert_prepared_items_pg(&mut tx, &order_id, &prepared_items, now).await?;

                if pay_now {
                    apply_payments_pg(
                        &mut tx,
                        &order_id,
                        &invoice_number,
                        &validated_payments,
                        actor_id,
                        &settings.timezone,
                        now,
                    )
                    .await?;
                    recipes::deduct_inventory_and_snapshot_cogs_pg(
                        &mut tx,
                        &order_id,
                        &invoice_number,
                        actor_id,
                        now,
                    )
                    .await?;
                    if let Some(ref pid) = resolved_promo_id {
                        promotions::increment_promo_usage_pg(&mut tx, pid, now).await?;
                    }
                    if let Some(ref cid) = req_customer_id {
                        crm::apply_loyalty_on_pay_pg(
                            &mut tx,
                            &order_id,
                            &invoice_number,
                            cid,
                            points_to_redeem,
                            total_amount,
                            &settings,
                            actor_id,
                            now,
                        )
                        .await?;
                    }
                    if let Some(ref tid) = table_id {
                        sync_table_status_pg(&mut tx, tid, now).await?;
                    }
                } else if let Some(ref tid) = table_id {
                    sqlx::query("UPDATE cafe_tables SET status = 'occupied', updated_at = $1 WHERE id = $2")
                        .bind(now)
                        .bind(tid)
                        .execute(&mut *tx)
                        .await?;
                }

                tx.commit().await?;
            }
        }

        self.get_order_detail(&order_id).await
    }

    // ------------------------------------------------------------------
    // Read orders & order detail
    // ------------------------------------------------------------------
    pub async fn get_order_detail(&self, id: &str) -> AppResult<OrderDetail> {
        let (order, items, modifiers, payments, ledger_entries) = match self {
            Self::Sqlite(pool) => {
                let order = sqlx::query_as::<_, OrderRow>(
                    "SELECT o.id, o.invoice_number, o.channel, o.delivery_source, o.table_id,
                            t.name AS table_name, z.name AS zone_name, o.status,
                            o.subtotal, o.discount_type, o.discount_value, o.discount_amount,
                            o.vat_percent, o.vat_amount, o.total_amount,
                            o.customer_id, c.full_name AS customer_name, c.phone AS customer_phone, c.tier AS customer_tier,
                            o.promotion_id, o.promotion_code_snapshot, pr.name AS promotion_name,
                            o.promotion_discount_amount, o.points_redeemed, o.points_discount_amount, o.points_earned,
                            o.notes, o.created_by, u1.full_name AS created_by_name,
                            o.paid_at, o.cancelled_at, o.cancelled_by, u2.full_name AS cancelled_by_name,
                            o.cancelled_reason, o.created_at, o.updated_at
                     FROM orders o
                     LEFT JOIN cafe_tables t ON t.id = o.table_id
                     LEFT JOIN zones z ON z.id = t.zone_id
                     LEFT JOIN customers c ON c.id = o.customer_id
                     LEFT JOIN promotions pr ON pr.id = o.promotion_id
                     LEFT JOIN users u1 ON u1.id = o.created_by
                     LEFT JOIN users u2 ON u2.id = o.cancelled_by
                     WHERE o.id = ?",
                )
                .bind(id)
                .fetch_optional(pool)
                .await?
                .ok_or(AppError::NotFound)?;

                let items = sqlx::query_as::<_, OrderItemRow>(
                    "SELECT id, order_id, product_id, variant_id, product_name_snapshot, variant_name_snapshot,
                            unit_price, unit_cost_snapshot, quantity, line_total, notes, kitchen_status, created_at
                     FROM order_items WHERE order_id = ? ORDER BY created_at ASC, id ASC",
                )
                .bind(id)
                .fetch_all(pool)
                .await?;

                let modifiers = sqlx::query_as::<_, OrderItemModifier>(
                    "SELECT m.id, m.order_item_id, m.modifier_option_id, m.group_name_snapshot, m.option_name_snapshot, m.price_adjustment
                     FROM order_item_modifiers m
                     INNER JOIN order_items oi ON oi.id = m.order_item_id
                     WHERE oi.order_id = ?
                     ORDER BY m.group_name_snapshot ASC, m.option_name_snapshot ASC",
                )
                .bind(id)
                .fetch_all(pool)
                .await?;

                let payments = sqlx::query_as::<_, PaymentRecord>(
                    "SELECT p.id, p.order_id, p.method, p.amount, p.cash_received, p.change_given,
                            p.reference_code, p.shift_id, p.cashier_id, u.full_name AS cashier_name, p.paid_at
                     FROM payments p
                     LEFT JOIN users u ON u.id = p.cashier_id
                     WHERE p.order_id = ?
                     ORDER BY p.paid_at ASC, p.id ASC",
                )
                .bind(id)
                .fetch_all(pool)
                .await?;

                let ledger = sqlx::query_as::<_, CashLedgerEntry>(
                    "SELECT c.id, c.order_id, c.invoice_number, c.payment_id, c.shift_id, c.entry_type,
                            c.cash_due, c.cash_received, c.change_given, c.net_cash_delta, c.running_balance,
                            c.cashier_id, u.full_name AS cashier_name, c.note, c.created_at
                     FROM cash_ledger c
                     LEFT JOIN users u ON u.id = c.cashier_id
                     WHERE c.order_id = ?
                     ORDER BY c.created_at ASC, c.id ASC",
                )
                .bind(id)
                .fetch_all(pool)
                .await?;

                (order, items, modifiers, payments, ledger)
            }
            Self::Postgres(pool) => {
                let order = sqlx::query_as::<_, OrderRow>(
                    "SELECT o.id, o.invoice_number, o.channel, o.delivery_source, o.table_id,
                            t.name AS table_name, z.name AS zone_name, o.status,
                            o.subtotal, o.discount_type, o.discount_value, o.discount_amount,
                            o.vat_percent, o.vat_amount, o.total_amount,
                            o.customer_id, c.full_name AS customer_name, c.phone AS customer_phone, c.tier AS customer_tier,
                            o.promotion_id, o.promotion_code_snapshot, pr.name AS promotion_name,
                            o.promotion_discount_amount, o.points_redeemed, o.points_discount_amount, o.points_earned,
                            o.notes, o.created_by, u1.full_name AS created_by_name,
                            o.paid_at, o.cancelled_at, o.cancelled_by, u2.full_name AS cancelled_by_name,
                            o.cancelled_reason, o.created_at, o.updated_at
                     FROM orders o
                     LEFT JOIN cafe_tables t ON t.id = o.table_id
                     LEFT JOIN zones z ON z.id = t.zone_id
                     LEFT JOIN customers c ON c.id = o.customer_id
                     LEFT JOIN promotions pr ON pr.id = o.promotion_id
                     LEFT JOIN users u1 ON u1.id = o.created_by
                     LEFT JOIN users u2 ON u2.id = o.cancelled_by
                     WHERE o.id = $1",
                )
                .bind(id)
                .fetch_optional(pool)
                .await?
                .ok_or(AppError::NotFound)?;

                let items = sqlx::query_as::<_, OrderItemRow>(
                    "SELECT id, order_id, product_id, variant_id, product_name_snapshot, variant_name_snapshot,
                            unit_price, unit_cost_snapshot, quantity, line_total, notes, kitchen_status, created_at
                     FROM order_items WHERE order_id = $1 ORDER BY created_at ASC, id ASC",
                )
                .bind(id)
                .fetch_all(pool)
                .await?;

                let modifiers = sqlx::query_as::<_, OrderItemModifier>(
                    "SELECT m.id, m.order_item_id, m.modifier_option_id, m.group_name_snapshot, m.option_name_snapshot, m.price_adjustment
                     FROM order_item_modifiers m
                     INNER JOIN order_items oi ON oi.id = m.order_item_id
                     WHERE oi.order_id = $1
                     ORDER BY m.group_name_snapshot ASC, m.option_name_snapshot ASC",
                )
                .bind(id)
                .fetch_all(pool)
                .await?;

                let payments = sqlx::query_as::<_, PaymentRecord>(
                    "SELECT p.id, p.order_id, p.method, p.amount, p.cash_received, p.change_given,
                            p.reference_code, p.shift_id, p.cashier_id, u.full_name AS cashier_name, p.paid_at
                     FROM payments p
                     LEFT JOIN users u ON u.id = p.cashier_id
                     WHERE p.order_id = $1
                     ORDER BY p.paid_at ASC, p.id ASC",
                )
                .bind(id)
                .fetch_all(pool)
                .await?;

                let ledger = sqlx::query_as::<_, CashLedgerEntry>(
                    "SELECT c.id, c.order_id, c.invoice_number, c.payment_id, c.shift_id, c.entry_type,
                            c.cash_due, c.cash_received, c.change_given, c.net_cash_delta, c.running_balance,
                            c.cashier_id, u.full_name AS cashier_name, c.note, c.created_at
                     FROM cash_ledger c
                     LEFT JOIN users u ON u.id = c.cashier_id
                     WHERE c.order_id = $1
                     ORDER BY c.created_at ASC, c.id ASC",
                )
                .bind(id)
                .fetch_all(pool)
                .await?;

                (order, items, modifiers, payments, ledger)
            }
        };

        let mut mod_map: HashMap<String, Vec<OrderItemModifier>> = HashMap::new();
        for m in modifiers {
            mod_map.entry(m.order_item_id.clone()).or_default().push(m);
        }

        let detailed_items = items
            .into_iter()
            .map(|i| OrderItemDetail {
                modifiers: mod_map.remove(&i.id).unwrap_or_default(),
                id: i.id,
                order_id: i.order_id,
                product_id: i.product_id,
                variant_id: i.variant_id,
                product_name_snapshot: i.product_name_snapshot,
                variant_name_snapshot: i.variant_name_snapshot,
                unit_price: i.unit_price,
                unit_cost_snapshot: i.unit_cost_snapshot,
                quantity: i.quantity,
                line_total: i.line_total,
                notes: i.notes,
                kitchen_status: i.kitchen_status,
                created_at: i.created_at,
            })
            .collect();

        Ok(OrderDetail {
            order,
            items: detailed_items,
            payments,
            cash_ledger_entries: ledger_entries,
        })
    }

    pub async fn list_orders(
        &self,
        query: &ListOrdersQuery,
        default_timezone: &str,
    ) -> AppResult<OrderListResponse> {
        let page = query.page.unwrap_or(1).max(1);
        let page_size = query.page_size.unwrap_or(20).clamp(1, 100);
        let offset = (page - 1).saturating_mul(page_size);

        let status_filter = match query.status.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(s) => Some(validate_order_status(s)?),
            None => None,
        };
        let channel_filter = match query.channel.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(c) => Some(validate_channel(c)?),
            None => None,
        };
        let (start_utc, end_utc) = time::resolve_date_range_utc(
            query.date.as_deref(),
            query.from_date.as_deref(),
            query.to_date.as_deref(),
            default_timezone,
        )?;

        let (rows, total) = match self {
            Self::Sqlite(pool) => {
                let search_needle = query
                    .search
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_lowercase);

                let mut qb: QueryBuilder<Sqlite> = QueryBuilder::new(
                    "SELECT o.id, o.invoice_number, o.channel, o.delivery_source, o.table_id,
                            t.name AS table_name, z.name AS zone_name, o.status,
                            o.subtotal, o.discount_type, o.discount_value, o.discount_amount,
                            o.vat_percent, o.vat_amount, o.total_amount,
                            o.customer_id, c.full_name AS customer_name, c.phone AS customer_phone, c.tier AS customer_tier,
                            o.promotion_id, o.promotion_code_snapshot, pr.name AS promotion_name,
                            o.promotion_discount_amount, o.points_redeemed, o.points_discount_amount, o.points_earned,
                            o.notes, o.created_by, u1.full_name AS created_by_name,
                            o.paid_at, o.cancelled_at, o.cancelled_by, u2.full_name AS cancelled_by_name,
                            o.cancelled_reason, o.created_at, o.updated_at
                     FROM orders o
                     LEFT JOIN cafe_tables t ON t.id = o.table_id
                     LEFT JOIN zones z ON z.id = t.zone_id
                     LEFT JOIN customers c ON c.id = o.customer_id
                     LEFT JOIN promotions pr ON pr.id = o.promotion_id
                     LEFT JOIN users u1 ON u1.id = o.created_by
                     LEFT JOIN users u2 ON u2.id = o.cancelled_by
                     WHERE 1=1",
                );
                push_order_filters_sqlite(&mut qb, status_filter.as_deref(), channel_filter.as_deref(), query.table_id.as_deref(), start_utc, end_utc);
                qb.push(" ORDER BY o.created_at DESC, o.invoice_number DESC");

                if let Some(needle) = search_needle {
                    let all_rows = qb.build_query_as::<OrderRow>().fetch_all(pool).await?;
                    let filtered: Vec<OrderRow> = all_rows
                        .into_iter()
                        .filter(|o| matches_order_search(o, &needle))
                        .collect();
                    let total = filtered.len() as i64;
                    let start = usize::try_from(offset).unwrap_or(usize::MAX);
                    let limit = usize::try_from(page_size).unwrap_or(0);
                    let page_rows = filtered.into_iter().skip(start).take(limit).collect();
                    (page_rows, total)
                } else {
                    let mut count_qb: QueryBuilder<Sqlite> =
                        QueryBuilder::new("SELECT CAST(COUNT(*) AS BIGINT) FROM orders o WHERE 1=1");
                    push_order_filters_sqlite(&mut count_qb, status_filter.as_deref(), channel_filter.as_deref(), query.table_id.as_deref(), start_utc, end_utc);
                    let total: i64 = count_qb.build_query_scalar().fetch_one(pool).await?;

                    qb.push(" LIMIT ")
                        .push_bind(page_size)
                        .push(" OFFSET ")
                        .push_bind(offset);
                    let page_rows = qb.build_query_as::<OrderRow>().fetch_all(pool).await?;
                    (page_rows, total)
                }
            }
            Self::Postgres(pool) => {
                let mut count_qb: QueryBuilder<Postgres> = QueryBuilder::new(
                    "SELECT CAST(COUNT(*) AS BIGINT)
                     FROM orders o
                     LEFT JOIN cafe_tables t ON t.id = o.table_id
                     LEFT JOIN customers c ON c.id = o.customer_id
                     LEFT JOIN users u1 ON u1.id = o.created_by
                     WHERE 1=1",
                );
                push_order_filters_pg(&mut count_qb, status_filter.as_deref(), channel_filter.as_deref(), query.table_id.as_deref(), start_utc, end_utc, query.search.as_deref());
                let total: i64 = count_qb.build_query_scalar().fetch_one(pool).await?;

                let mut qb: QueryBuilder<Postgres> = QueryBuilder::new(
                    "SELECT o.id, o.invoice_number, o.channel, o.delivery_source, o.table_id,
                            t.name AS table_name, z.name AS zone_name, o.status,
                            o.subtotal, o.discount_type, o.discount_value, o.discount_amount,
                            o.vat_percent, o.vat_amount, o.total_amount,
                            o.customer_id, c.full_name AS customer_name, c.phone AS customer_phone, c.tier AS customer_tier,
                            o.promotion_id, o.promotion_code_snapshot, pr.name AS promotion_name,
                            o.promotion_discount_amount, o.points_redeemed, o.points_discount_amount, o.points_earned,
                            o.notes, o.created_by, u1.full_name AS created_by_name,
                            o.paid_at, o.cancelled_at, o.cancelled_by, u2.full_name AS cancelled_by_name,
                            o.cancelled_reason, o.created_at, o.updated_at
                     FROM orders o
                     LEFT JOIN cafe_tables t ON t.id = o.table_id
                     LEFT JOIN zones z ON z.id = t.zone_id
                     LEFT JOIN customers c ON c.id = o.customer_id
                     LEFT JOIN promotions pr ON pr.id = o.promotion_id
                     LEFT JOIN users u1 ON u1.id = o.created_by
                     LEFT JOIN users u2 ON u2.id = o.cancelled_by
                     WHERE 1=1",
                );
                push_order_filters_pg(&mut qb, status_filter.as_deref(), channel_filter.as_deref(), query.table_id.as_deref(), start_utc, end_utc, query.search.as_deref());
                qb.push(" ORDER BY o.created_at DESC, o.invoice_number DESC LIMIT ")
                    .push_bind(page_size)
                    .push(" OFFSET ")
                    .push_bind(offset);
                let page_rows = qb.build_query_as::<OrderRow>().fetch_all(pool).await?;
                (page_rows, total)
            }
        };

        // Enrich item counts and payment methods for this page
        let mut item_counts: HashMap<String, i64> = HashMap::new();
        let mut methods_map: HashMap<String, Vec<String>> = HashMap::new();

        if !rows.is_empty() {
            let ids: Vec<String> = rows.iter().map(|r| r.id.clone()).collect();
            match self {
                Self::Sqlite(pool) => {
                    let mut cqb: QueryBuilder<Sqlite> = QueryBuilder::new(
                        "SELECT order_id, CAST(COALESCE(SUM(quantity), 0) AS BIGINT) FROM order_items WHERE order_id IN (",
                    );
                    let mut sep = cqb.separated(", ");
                    for id in &ids {
                        sep.push_bind(id);
                    }
                    sep.push_unseparated(") GROUP BY order_id");
                    for (oid, cnt) in cqb.build_query_as::<(String, i64)>().fetch_all(pool).await? {
                        item_counts.insert(oid, cnt);
                    }

                    let mut pqb: QueryBuilder<Sqlite> = QueryBuilder::new(
                        "SELECT DISTINCT order_id, method FROM payments WHERE order_id IN (",
                    );
                    let mut psep = pqb.separated(", ");
                    for id in &ids {
                        psep.push_bind(id);
                    }
                    psep.push_unseparated(")");
                    for (oid, method) in pqb.build_query_as::<(String, String)>().fetch_all(pool).await? {
                        methods_map.entry(oid).or_default().push(method);
                    }
                }
                Self::Postgres(pool) => {
                    let mut cqb: QueryBuilder<Postgres> = QueryBuilder::new(
                        "SELECT order_id, CAST(COALESCE(SUM(quantity), 0) AS BIGINT) FROM order_items WHERE order_id IN (",
                    );
                    let mut sep = cqb.separated(", ");
                    for id in &ids {
                        sep.push_bind(id);
                    }
                    sep.push_unseparated(") GROUP BY order_id");
                    for (oid, cnt) in cqb.build_query_as::<(String, i64)>().fetch_all(pool).await? {
                        item_counts.insert(oid, cnt);
                    }

                    let mut pqb: QueryBuilder<Postgres> = QueryBuilder::new(
                        "SELECT DISTINCT order_id, method FROM payments WHERE order_id IN (",
                    );
                    let mut psep = pqb.separated(", ");
                    for id in &ids {
                        psep.push_bind(id);
                    }
                    psep.push_unseparated(")");
                    for (oid, method) in pqb.build_query_as::<(String, String)>().fetch_all(pool).await? {
                        methods_map.entry(oid).or_default().push(method);
                    }
                }
            }
        }

        let items = rows
            .into_iter()
            .map(|order| {
                let item_count = item_counts.get(&order.id).copied().unwrap_or(0);
                let payment_methods = methods_map.remove(&order.id).unwrap_or_default();
                OrderListItem {
                    order,
                    item_count,
                    payment_methods,
                }
            })
            .collect();

        let total_pages = if total == 0 {
            1
        } else {
            (total + page_size - 1) / page_size
        };

        Ok(OrderListResponse {
            items,
            total,
            page,
            page_size,
            total_pages,
        })
    }

    // ------------------------------------------------------------------
    // Update open order header (discount/notes/table/channel)
    // ------------------------------------------------------------------
    pub async fn update_order(
        &self,
        order_id: &str,
        req: UpdateOrderRequest,
        default_timezone: &str,
    ) -> AppResult<OrderDetail> {
        let existing = self.get_order_detail(order_id).await?;
        if existing.order.status != "open" {
            return Err(AppError::BadRequest(
                "Chỉ có thể chỉnh sửa đơn hàng đang mở.".to_string(),
            ));
        }

        let settings = self.get_store_settings(default_timezone).await?;
        let channel = match req.channel {
            Some(c) => validate_channel(&c)?,
            None => existing.order.channel.clone(),
        };
        let delivery_source = if channel == "delivery" {
            req.delivery_source.or(existing.order.delivery_source)
        } else {
            None
        };
        let new_table_id = if req.clear_table.unwrap_or(false) || channel != "dine_in" {
            None
        } else if let Some(tid) = req.table_id {
            let trimmed = tid.trim().to_string();
            if trimmed.is_empty() {
                None
            } else {
                let _ = self.get_table_row(&trimmed).await.map_err(|_| {
                    AppError::BadRequest("Bàn được chọn không tồn tại.".to_string())
                })?;
                Some(trimmed)
            }
        } else {
            existing.order.table_id.clone()
        };

        let disc_type_raw = req
            .discount_type
            .unwrap_or_else(|| existing.order.discount_type.clone());
        let disc_val_raw = req.discount_value.unwrap_or(existing.order.discount_value);
        let (discount_type, discount_value) = validate_discount(&disc_type_raw, disc_val_raw)?;
        let notes = req
            .notes
            .map(|n| n.trim().to_string())
            .unwrap_or(existing.order.notes);

        let next_customer_id = if req.clear_customer.unwrap_or(false) {
            None
        } else if let Some(cid) = req.customer_id {
            let t = cid.trim().to_string();
            if t.is_empty() { None } else { Some(t) }
        } else {
            existing.order.customer_id.clone()
        };

        let next_points_to_redeem = if let Some(pts) = req.points_to_redeem {
            pts
        } else if next_customer_id.is_none() || (req.clear_customer.unwrap_or(false)) {
            0
        } else {
            existing.order.points_redeemed
        };
        if next_points_to_redeem < 0 {
            return Err(AppError::BadRequest(
                "Số điểm đổi không được âm.".to_string(),
            ));
        }
        if next_points_to_redeem > 0 && next_customer_id.is_none() {
            return Err(AppError::BadRequest(
                "Vui lòng gắn khách hàng trước khi đổi điểm tích lũy.".to_string(),
            ));
        }

        let (next_promo_id, next_promo_code) = if req.clear_promotion.unwrap_or(false) {
            (None, None)
        } else if req.promotion_id.is_some() || req.promotion_code.is_some() {
            (
                req.promotion_id
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToOwned::to_owned),
                req.promotion_code
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToOwned::to_owned),
            )
        } else {
            (existing.order.promotion_id.clone(), None)
        };

        let mut item_qty: HashMap<String, i32> = HashMap::new();
        for it in &existing.items {
            if let Some(ref pid) = it.product_id {
                *item_qty.entry(pid.clone()).or_insert(0) += it.quantity;
            }
        }

        let now = Utc::now();
        let old_table_id = existing.order.table_id;

        match self {
            Self::Sqlite(pool) => {
                let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
                let points_discount_amount = if let Some(ref cid) = next_customer_id {
                    crm::check_customer_for_order_sqlite(
                        &mut tx,
                        cid,
                        next_points_to_redeem,
                        settings.loyalty_redeem_vnd_per_point,
                    )
                    .await?
                } else {
                    0
                };
                let (resolved_promo_id, resolved_promo_code, promo_discount_amount) =
                    match promotions::resolve_and_validate_promo_sqlite(
                        &mut tx,
                        next_promo_id.as_deref(),
                        next_promo_code.as_deref(),
                        &item_qty,
                        existing.order.subtotal,
                        now,
                        &settings.timezone,
                    )
                    .await?
                    {
                        Some((p, disc)) => (Some(p.id), p.code.or(Some(p.name)), disc),
                        None => (None, None, 0),
                    };
                let (discount_amount, vat_amount, total_amount) = compute_order_totals_with_crm(
                    existing.order.subtotal,
                    &discount_type,
                    discount_value,
                    promo_discount_amount,
                    points_discount_amount,
                    existing.order.vat_percent,
                );
                sqlx::query(
                    "UPDATE orders
                     SET channel = ?, delivery_source = ?, table_id = ?, discount_type = ?, discount_value = ?,
                         discount_amount = ?, vat_amount = ?, total_amount = ?,
                         customer_id = ?, promotion_id = ?, promotion_code_snapshot = ?,
                         promotion_discount_amount = ?, points_redeemed = ?, points_discount_amount = ?,
                         notes = ?, updated_at = ?
                     WHERE id = ?",
                )
                .bind(&channel)
                .bind(&delivery_source)
                .bind(&new_table_id)
                .bind(&discount_type)
                .bind(discount_value)
                .bind(discount_amount)
                .bind(vat_amount)
                .bind(total_amount)
                .bind(&next_customer_id)
                .bind(&resolved_promo_id)
                .bind(&resolved_promo_code)
                .bind(promo_discount_amount)
                .bind(next_points_to_redeem)
                .bind(points_discount_amount)
                .bind(&notes)
                .bind(now)
                .bind(order_id)
                .execute(&mut *tx)
                .await?;
                if old_table_id != new_table_id {
                    if let Some(ref tid) = old_table_id {
                        sync_table_status_sqlite(&mut tx, tid, now).await?;
                    }
                    if let Some(ref tid) = new_table_id {
                        sync_table_status_sqlite(&mut tx, tid, now).await?;
                    }
                }
                tx.commit().await?;
            }
            Self::Postgres(pool) => {
                let mut tx = pool.begin().await?;
                sqlx::query("SELECT pg_advisory_xact_lock(71005)")
                    .execute(&mut *tx)
                    .await?;
                let points_discount_amount = if let Some(ref cid) = next_customer_id {
                    crm::check_customer_for_order_pg(
                        &mut tx,
                        cid,
                        next_points_to_redeem,
                        settings.loyalty_redeem_vnd_per_point,
                    )
                    .await?
                } else {
                    0
                };
                let (resolved_promo_id, resolved_promo_code, promo_discount_amount) =
                    match promotions::resolve_and_validate_promo_pg(
                        &mut tx,
                        next_promo_id.as_deref(),
                        next_promo_code.as_deref(),
                        &item_qty,
                        existing.order.subtotal,
                        now,
                        &settings.timezone,
                    )
                    .await?
                    {
                        Some((p, disc)) => (Some(p.id), p.code.or(Some(p.name)), disc),
                        None => (None, None, 0),
                    };
                let (discount_amount, vat_amount, total_amount) = compute_order_totals_with_crm(
                    existing.order.subtotal,
                    &discount_type,
                    discount_value,
                    promo_discount_amount,
                    points_discount_amount,
                    existing.order.vat_percent,
                );
                sqlx::query(
                    "UPDATE orders
                     SET channel = $1, delivery_source = $2, table_id = $3, discount_type = $4, discount_value = $5,
                         discount_amount = $6, vat_amount = $7, total_amount = $8,
                         customer_id = $9, promotion_id = $10, promotion_code_snapshot = $11,
                         promotion_discount_amount = $12, points_redeemed = $13, points_discount_amount = $14,
                         notes = $15, updated_at = $16
                     WHERE id = $17",
                )
                .bind(&channel)
                .bind(&delivery_source)
                .bind(&new_table_id)
                .bind(&discount_type)
                .bind(discount_value)
                .bind(discount_amount)
                .bind(vat_amount)
                .bind(total_amount)
                .bind(&next_customer_id)
                .bind(&resolved_promo_id)
                .bind(&resolved_promo_code)
                .bind(promo_discount_amount)
                .bind(next_points_to_redeem)
                .bind(points_discount_amount)
                .bind(&notes)
                .bind(now)
                .bind(order_id)
                .execute(&mut *tx)
                .await?;
                if old_table_id != new_table_id {
                    if let Some(ref tid) = old_table_id {
                        sync_table_status_pg(&mut tx, tid, now).await?;
                    }
                    if let Some(ref tid) = new_table_id {
                        sync_table_status_pg(&mut tx, tid, now).await?;
                    }
                }
                tx.commit().await?;
            }
        }

        self.get_order_detail(order_id).await
    }

    // ------------------------------------------------------------------
    // Order items CRUD on open orders
    // ------------------------------------------------------------------
    pub async fn add_order_items(
        &self,
        order_id: &str,
        req: AddOrderItemsRequest,
    ) -> AppResult<OrderDetail> {
        if req.items.is_empty() {
            return Err(AppError::BadRequest(
                "Vui lòng chọn ít nhất một món để thêm vào đơn.".to_string(),
            ));
        }
        let existing = self.get_order_detail(order_id).await?;
        if existing.order.status != "open" {
            return Err(AppError::BadRequest(
                "Không thể thêm món vào đơn hàng đã thanh toán hoặc đã hủy.".to_string(),
            ));
        }
        let prepared = self.prepare_order_items(&req.items).await?;
        let now = Utc::now();

        match self {
            Self::Sqlite(pool) => {
                let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
                insert_prepared_items_sqlite(&mut tx, order_id, &prepared, now).await?;
                recompute_order_totals_sqlite(&mut tx, order_id, now).await?;
                tx.commit().await?;
            }
            Self::Postgres(pool) => {
                let mut tx = pool.begin().await?;
                insert_prepared_items_pg(&mut tx, order_id, &prepared, now).await?;
                recompute_order_totals_pg(&mut tx, order_id, now).await?;
                tx.commit().await?;
            }
        }

        self.get_order_detail(order_id).await
    }

    pub async fn update_order_item(
        &self,
        order_id: &str,
        item_id: &str,
        req: UpdateOrderItemRequest,
    ) -> AppResult<OrderDetail> {
        let existing = self.get_order_detail(order_id).await?;
        if existing.order.status != "open" {
            return Err(AppError::BadRequest(
                "Không thể sửa món trên đơn hàng đã đóng.".to_string(),
            ));
        }
        let item = existing
            .items
            .iter()
            .find(|i| i.id == item_id)
            .ok_or(AppError::NotFound)?;

        let next_qty = req.quantity.unwrap_or(item.quantity);
        if next_qty <= 0 {
            return Err(AppError::BadRequest(
                "Số lượng món phải lớn hơn 0. Nếu muốn bỏ món, hãy dùng thao tác xóa.".to_string(),
            ));
        }
        let next_notes = req
            .notes
            .map(|n| n.trim().to_string())
            .unwrap_or_else(|| item.notes.clone());
        let next_line_total = item.unit_price.saturating_mul(i64::from(next_qty));
        let now = Utc::now();

        match self {
            Self::Sqlite(pool) => {
                let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
                sqlx::query(
                    "UPDATE order_items SET quantity = ?, line_total = ?, notes = ? WHERE id = ? AND order_id = ?",
                )
                .bind(next_qty)
                .bind(next_line_total)
                .bind(&next_notes)
                .bind(item_id)
                .bind(order_id)
                .execute(&mut *tx)
                .await?;
                recompute_order_totals_sqlite(&mut tx, order_id, now).await?;
                tx.commit().await?;
            }
            Self::Postgres(pool) => {
                let mut tx = pool.begin().await?;
                sqlx::query(
                    "UPDATE order_items SET quantity = $1, line_total = $2, notes = $3 WHERE id = $4 AND order_id = $5",
                )
                .bind(next_qty)
                .bind(next_line_total)
                .bind(&next_notes)
                .bind(item_id)
                .bind(order_id)
                .execute(&mut *tx)
                .await?;
                recompute_order_totals_pg(&mut tx, order_id, now).await?;
                tx.commit().await?;
            }
        }
        self.get_order_detail(order_id).await
    }

    pub async fn delete_order_item(&self, order_id: &str, item_id: &str) -> AppResult<OrderDetail> {
        let existing = self.get_order_detail(order_id).await?;
        if existing.order.status != "open" {
            return Err(AppError::BadRequest(
                "Không thể xóa món trên đơn hàng đã đóng.".to_string(),
            ));
        }
        if !existing.items.iter().any(|i| i.id == item_id) {
            return Err(AppError::NotFound);
        }
        let now = Utc::now();
        match self {
            Self::Sqlite(pool) => {
                let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
                sqlx::query("DELETE FROM order_items WHERE id = ? AND order_id = ?")
                    .bind(item_id)
                    .bind(order_id)
                    .execute(&mut *tx)
                    .await?;
                recompute_order_totals_sqlite(&mut tx, order_id, now).await?;
                tx.commit().await?;
            }
            Self::Postgres(pool) => {
                let mut tx = pool.begin().await?;
                sqlx::query("DELETE FROM order_items WHERE id = $1 AND order_id = $2")
                    .bind(item_id)
                    .bind(order_id)
                    .execute(&mut *tx)
                    .await?;
                recompute_order_totals_pg(&mut tx, order_id, now).await?;
                tx.commit().await?;
            }
        }
        self.get_order_detail(order_id).await
    }

    // ------------------------------------------------------------------
    // Split order (atomic transaction)
    // ------------------------------------------------------------------
    pub async fn split_order(
        &self,
        source_order_id: &str,
        req: SplitOrderRequest,
        actor_id: &str,
        default_timezone: &str,
    ) -> AppResult<SplitOrderResponse> {
        if req.items.is_empty() {
            return Err(AppError::BadRequest(
                "Vui lòng chọn ít nhất một món để tách đơn.".to_string(),
            ));
        }
        let source = self.get_order_detail(source_order_id).await?;
        if source.order.status != "open" {
            return Err(AppError::BadRequest(
                "Chỉ có thể tách món từ đơn hàng đang mở.".to_string(),
            ));
        }

        let target_table_id = match req
            .target_table_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(tid) => {
                let t = self.get_table_row(tid).await.map_err(|_| {
                    AppError::BadRequest("Bàn đích không tồn tại.".to_string())
                })?;
                if !t.is_active {
                    return Err(AppError::BadRequest(
                        "Bàn đích đang tạm ngưng hoạt động.".to_string(),
                    ));
                }
                Some(tid.to_string())
            }
            None => source.order.table_id.clone(),
        };

        // Aggregate requested quantities per order_item_id
        let mut req_map: HashMap<String, i32> = HashMap::new();
        for sel in &req.items {
            if sel.quantity <= 0 {
                return Err(AppError::BadRequest(
                    "Số lượng tách phải lớn hơn 0.".to_string(),
                ));
            }
            *req_map.entry(sel.order_item_id.clone()).or_insert(0) += sel.quantity;
        }

        let total_source_qty: i32 = source.items.iter().map(|i| i.quantity).sum();
        let mut total_split_qty: i32 = 0;
        let item_lookup: HashMap<&str, &OrderItemDetail> =
            source.items.iter().map(|i| (i.id.as_str(), i)).collect();
        for (oid, qty) in &req_map {
            let item = item_lookup.get(oid.as_str()).ok_or_else(|| {
                AppError::BadRequest(format!("Dòng món '{}' không thuộc đơn hàng nguồn.", oid))
            })?;
            if *qty > item.quantity {
                return Err(AppError::BadRequest(format!(
                    "Số lượng tách của món '{}' ({}) vượt quá số lượng hiện có ({}).",
                    item.product_name_snapshot, qty, item.quantity
                )));
            }
            total_split_qty += *qty;
        }
        if total_split_qty >= total_source_qty {
            return Err(AppError::BadRequest(
                "Phải giữ lại ít nhất 1 món trên đơn gốc. Nếu muốn chuyển cả đơn, hãy dùng Chuyển bàn."
                    .to_string(),
            ));
        }

        let settings = self.get_store_settings(default_timezone).await?;
        let now = Utc::now();
        let prefix = time::format_invoice_date_prefix(now, &settings.timezone);
        let new_order_id = Uuid::new_v4().to_string();
        let channel = if target_table_id.is_some() {
            "dine_in".to_string()
        } else {
            source.order.channel.clone()
        };

        match self {
            Self::Sqlite(pool) => {
                let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
                let invoice_number = next_invoice_number_sqlite(&mut tx, &prefix).await?;
                sqlx::query(
                    "INSERT INTO orders (
                        id, invoice_number, channel, delivery_source, table_id, status,
                        subtotal, discount_type, discount_value, discount_amount,
                        vat_percent, vat_amount, total_amount, notes, created_by,
                        created_at, updated_at
                    ) VALUES (?, ?, ?, ?, ?, 'open', 0, 'none', 0, 0, ?, 0, 0, ?, ?, ?, ?)",
                )
                .bind(&new_order_id)
                .bind(&invoice_number)
                .bind(&channel)
                .bind(&source.order.delivery_source)
                .bind(&target_table_id)
                .bind(source.order.vat_percent)
                .bind(if req.notes.trim().is_empty() {
                    format!("Tách từ {}", source.order.invoice_number)
                } else {
                    req.notes.trim().to_string()
                })
                .bind(actor_id)
                .bind(now)
                .bind(now)
                .execute(&mut *tx)
                .await?;

                for (oid, split_qty) in &req_map {
                    let item = item_lookup[oid.as_str()];
                    if *split_qty == item.quantity {
                        sqlx::query("UPDATE order_items SET order_id = ? WHERE id = ?")
                            .bind(&new_order_id)
                            .bind(oid)
                            .execute(&mut *tx)
                            .await?;
                    } else {
                        let rem_qty = item.quantity - split_qty;
                        let rem_total = item.unit_price.saturating_mul(i64::from(rem_qty));
                        sqlx::query("UPDATE order_items SET quantity = ?, line_total = ? WHERE id = ?")
                            .bind(rem_qty)
                            .bind(rem_total)
                            .bind(oid)
                            .execute(&mut *tx)
                            .await?;

                        let new_item_id = Uuid::new_v4().to_string();
                        let split_total = item.unit_price.saturating_mul(i64::from(*split_qty));
                        sqlx::query(
                            "INSERT INTO order_items (
                                id, order_id, product_id, variant_id, product_name_snapshot, variant_name_snapshot,
                                unit_price, unit_cost_snapshot, quantity, line_total, notes, kitchen_status, created_at
                            ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                        )
                        .bind(&new_item_id)
                        .bind(&new_order_id)
                        .bind(&item.product_id)
                        .bind(&item.variant_id)
                        .bind(&item.product_name_snapshot)
                        .bind(&item.variant_name_snapshot)
                        .bind(item.unit_price)
                        .bind(item.unit_cost_snapshot)
                        .bind(*split_qty)
                        .bind(split_total)
                        .bind(&item.notes)
                        .bind(&item.kitchen_status)
                        .bind(now)
                        .execute(&mut *tx)
                        .await?;

                        for m in &item.modifiers {
                            sqlx::query(
                                "INSERT INTO order_item_modifiers (
                                    id, order_item_id, modifier_option_id, group_name_snapshot, option_name_snapshot, price_adjustment
                                ) VALUES (?, ?, ?, ?, ?, ?)",
                            )
                            .bind(Uuid::new_v4().to_string())
                            .bind(&new_item_id)
                            .bind(&m.modifier_option_id)
                            .bind(&m.group_name_snapshot)
                            .bind(&m.option_name_snapshot)
                            .bind(m.price_adjustment)
                            .execute(&mut *tx)
                            .await?;
                        }
                    }
                }

                recompute_order_totals_sqlite(&mut tx, source_order_id, now).await?;
                recompute_order_totals_sqlite(&mut tx, &new_order_id, now).await?;
                if let Some(ref tid) = target_table_id {
                    sync_table_status_sqlite(&mut tx, tid, now).await?;
                }
                tx.commit().await?;
            }
            Self::Postgres(pool) => {
                let mut tx = pool.begin().await?;
                // Lock 71001 is acquired inside next_invoice_number_pg before reading max invoice_number
                let invoice_number = next_invoice_number_pg(&mut tx, &prefix).await?;
                sqlx::query(
                    "INSERT INTO orders (
                        id, invoice_number, channel, delivery_source, table_id, status,
                        subtotal, discount_type, discount_value, discount_amount,
                        vat_percent, vat_amount, total_amount, notes, created_by,
                        created_at, updated_at
                    ) VALUES ($1, $2, $3, $4, $5, 'open', 0, 'none', 0, 0, $6, 0, 0, $7, $8, $9, $10)",
                )
                .bind(&new_order_id)
                .bind(&invoice_number)
                .bind(&channel)
                .bind(&source.order.delivery_source)
                .bind(&target_table_id)
                .bind(source.order.vat_percent)
                .bind(if req.notes.trim().is_empty() {
                    format!("Tách từ {}", source.order.invoice_number)
                } else {
                    req.notes.trim().to_string()
                })
                .bind(actor_id)
                .bind(now)
                .bind(now)
                .execute(&mut *tx)
                .await?;

                for (oid, split_qty) in &req_map {
                    let item = item_lookup[oid.as_str()];
                    if *split_qty == item.quantity {
                        sqlx::query("UPDATE order_items SET order_id = $1 WHERE id = $2")
                            .bind(&new_order_id)
                            .bind(oid)
                            .execute(&mut *tx)
                            .await?;
                    } else {
                        let rem_qty = item.quantity - split_qty;
                        let rem_total = item.unit_price.saturating_mul(i64::from(rem_qty));
                        sqlx::query("UPDATE order_items SET quantity = $1, line_total = $2 WHERE id = $3")
                            .bind(rem_qty)
                            .bind(rem_total)
                            .bind(oid)
                            .execute(&mut *tx)
                            .await?;

                        let new_item_id = Uuid::new_v4().to_string();
                        let split_total = item.unit_price.saturating_mul(i64::from(*split_qty));
                        sqlx::query(
                            "INSERT INTO order_items (
                                id, order_id, product_id, variant_id, product_name_snapshot, variant_name_snapshot,
                                unit_price, unit_cost_snapshot, quantity, line_total, notes, kitchen_status, created_at
                            ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)",
                        )
                        .bind(&new_item_id)
                        .bind(&new_order_id)
                        .bind(&item.product_id)
                        .bind(&item.variant_id)
                        .bind(&item.product_name_snapshot)
                        .bind(&item.variant_name_snapshot)
                        .bind(item.unit_price)
                        .bind(item.unit_cost_snapshot)
                        .bind(*split_qty)
                        .bind(split_total)
                        .bind(&item.notes)
                        .bind(&item.kitchen_status)
                        .bind(now)
                        .execute(&mut *tx)
                        .await?;

                        for m in &item.modifiers {
                            sqlx::query(
                                "INSERT INTO order_item_modifiers (
                                    id, order_item_id, modifier_option_id, group_name_snapshot, option_name_snapshot, price_adjustment
                                ) VALUES ($1, $2, $3, $4, $5, $6)",
                            )
                            .bind(Uuid::new_v4().to_string())
                            .bind(&new_item_id)
                            .bind(&m.modifier_option_id)
                            .bind(&m.group_name_snapshot)
                            .bind(&m.option_name_snapshot)
                            .bind(m.price_adjustment)
                            .execute(&mut *tx)
                            .await?;
                        }
                    }
                }

                recompute_order_totals_pg(&mut tx, source_order_id, now).await?;
                recompute_order_totals_pg(&mut tx, &new_order_id, now).await?;
                if let Some(ref tid) = target_table_id {
                    sync_table_status_pg(&mut tx, tid, now).await?;
                }
                tx.commit().await?;
            }
        }

        let source_order = self.get_order_detail(source_order_id).await?;
        let new_order = self.get_order_detail(&new_order_id).await?;
        Ok(SplitOrderResponse {
            source_order,
            new_order,
        })
    }

    // ------------------------------------------------------------------
    // Pay order (ATOMIC: payments + cash_ledger + order paid + table release)
    // ------------------------------------------------------------------
    pub async fn pay_order(
        &self,
        order_id: &str,
        req: PayOrderRequest,
        actor_id: &str,
        default_timezone: &str,
    ) -> AppResult<OrderDetail> {
        let settings = self.get_store_settings(default_timezone).await?;
        let now = Utc::now();
        match self {
            Self::Sqlite(pool) => {
                let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
                let order: (String, String, Option<String>, i64, String, i64, i32, String, Option<String>, Option<String>, i64) =
                    sqlx::query_as(
                        "SELECT invoice_number, status, table_id, subtotal, discount_type, discount_value, vat_percent, notes,
                                customer_id, promotion_id, points_redeemed
                         FROM orders WHERE id = ?",
                    )
                    .bind(order_id)
                    .fetch_optional(&mut *tx)
                    .await?
                    .ok_or(AppError::NotFound)?;

                let (invoice_number, status, table_id, subtotal, cur_disc_type, cur_disc_val, vat_percent, cur_notes, cur_cid, cur_pid, cur_pts) = order;
                if status != "open" {
                    return Err(AppError::BadRequest(
                        "Đơn hàng này không ở trạng thái đang mở để thanh toán.".to_string(),
                    ));
                }
                let item_rows: Vec<(Option<String>, i32)> = sqlx::query_as(
                    "SELECT product_id, quantity FROM order_items WHERE order_id = ?",
                )
                .bind(order_id)
                .fetch_all(&mut *tx)
                .await?;
                if item_rows.is_empty() {
                    return Err(AppError::BadRequest(
                        "Không thể thanh toán đơn hàng chưa có món.".to_string(),
                    ));
                }
                let mut item_qty: HashMap<String, i32> = HashMap::new();
                for (pid, qty) in item_rows {
                    if let Some(p) = pid {
                        *item_qty.entry(p).or_insert(0) += qty;
                    }
                }

                let next_customer_id = if req.clear_customer.unwrap_or(false) {
                    None
                } else if let Some(cid) = req.customer_id {
                    let t = cid.trim().to_string();
                    if t.is_empty() { None } else { Some(t) }
                } else {
                    cur_cid
                };
                let next_points_to_redeem = if let Some(pts) = req.points_to_redeem {
                    pts
                } else if next_customer_id.is_none() || req.clear_customer.unwrap_or(false) {
                    0
                } else {
                    cur_pts
                };
                if next_points_to_redeem < 0 {
                    return Err(AppError::BadRequest(
                        "Số điểm đổi không được âm.".to_string(),
                    ));
                }
                if next_points_to_redeem > 0 && next_customer_id.is_none() {
                    return Err(AppError::BadRequest(
                        "Vui lòng gắn khách hàng trước khi đổi điểm tích lũy.".to_string(),
                    ));
                }

                let (next_promo_id, next_promo_code) = if req.clear_promotion.unwrap_or(false) {
                    (None, None)
                } else if req.promotion_id.is_some() || req.promotion_code.is_some() {
                    (
                        req.promotion_id
                            .as_deref()
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .map(ToOwned::to_owned),
                        req.promotion_code
                            .as_deref()
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .map(ToOwned::to_owned),
                    )
                } else {
                    (cur_pid, None)
                };

                let points_discount_amount = if let Some(ref cid) = next_customer_id {
                    crm::check_customer_for_order_sqlite(
                        &mut tx,
                        cid,
                        next_points_to_redeem,
                        settings.loyalty_redeem_vnd_per_point,
                    )
                    .await?
                } else {
                    0
                };
                let (resolved_promo_id, resolved_promo_code, promo_discount_amount) =
                    match promotions::resolve_and_validate_promo_sqlite(
                        &mut tx,
                        next_promo_id.as_deref(),
                        next_promo_code.as_deref(),
                        &item_qty,
                        subtotal,
                        now,
                        &settings.timezone,
                    )
                    .await?
                    {
                        Some((p, disc)) => (Some(p.id), p.code.or(Some(p.name)), disc),
                        None => (None, None, 0),
                    };

                let (discount_type, discount_value) = validate_discount(
                    req.discount_type.as_deref().unwrap_or(&cur_disc_type),
                    req.discount_value.unwrap_or(cur_disc_val),
                )?;
                let (discount_amount, vat_amount, total_amount) = compute_order_totals_with_crm(
                    subtotal,
                    &discount_type,
                    discount_value,
                    promo_discount_amount,
                    points_discount_amount,
                    vat_percent,
                );
                let next_notes = req
                    .notes
                    .map(|n| n.trim().to_string())
                    .unwrap_or(cur_notes);

                let validated_payments = validate_payments(&req.payments, total_amount)?;

                sqlx::query(
                    "UPDATE orders
                     SET discount_type = ?, discount_value = ?, discount_amount = ?,
                         vat_amount = ?, total_amount = ?,
                         customer_id = ?, promotion_id = ?, promotion_code_snapshot = ?,
                         promotion_discount_amount = ?, points_redeemed = ?, points_discount_amount = ?,
                         notes = ?, status = 'paid', paid_at = ?, updated_at = ?
                     WHERE id = ?",
                )
                .bind(&discount_type)
                .bind(discount_value)
                .bind(discount_amount)
                .bind(vat_amount)
                .bind(total_amount)
                .bind(&next_customer_id)
                .bind(&resolved_promo_id)
                .bind(&resolved_promo_code)
                .bind(promo_discount_amount)
                .bind(next_points_to_redeem)
                .bind(points_discount_amount)
                .bind(&next_notes)
                .bind(now)
                .bind(now)
                .bind(order_id)
                .execute(&mut *tx)
                .await?;

                apply_payments_sqlite(
                    &mut tx,
                    order_id,
                    &invoice_number,
                    &validated_payments,
                    actor_id,
                    &settings.timezone,
                    now,
                )
                .await?;

                recipes::deduct_inventory_and_snapshot_cogs_sqlite(
                    &mut tx,
                    order_id,
                    &invoice_number,
                    actor_id,
                    now,
                )
                .await?;

                if let Some(ref pid) = resolved_promo_id {
                    promotions::increment_promo_usage_sqlite(&mut tx, pid, now).await?;
                }
                if let Some(ref cid) = next_customer_id {
                    crm::apply_loyalty_on_pay_sqlite(
                        &mut tx,
                        order_id,
                        &invoice_number,
                        cid,
                        next_points_to_redeem,
                        total_amount,
                        &settings,
                        actor_id,
                        now,
                    )
                    .await?;
                }

                if let Some(ref tid) = table_id {
                    sync_table_status_sqlite(&mut tx, tid, now).await?;
                }
                tx.commit().await?;
            }
            Self::Postgres(pool) => {
                let mut tx = pool.begin().await?;
                // Strict lock order: 71002 (cash_ledger) -> 71003 (shifts) -> 71004 (inventory) -> 71005 (crm/promos) -> orders row
                if req
                    .payments
                    .iter()
                    .any(|p| p.method.trim().eq_ignore_ascii_case("cash"))
                {
                    sqlx::query("SELECT pg_advisory_xact_lock(71002)")
                        .execute(&mut *tx)
                        .await?;
                }
                sqlx::query("SELECT pg_advisory_xact_lock(71003)")
                    .execute(&mut *tx)
                    .await?;
                sqlx::query("SELECT pg_advisory_xact_lock(71004)")
                    .execute(&mut *tx)
                    .await?;
                sqlx::query("SELECT pg_advisory_xact_lock(71005)")
                    .execute(&mut *tx)
                    .await?;
                sqlx::query("SELECT pg_advisory_xact_lock(71006)")
                    .execute(&mut *tx)
                    .await?;
                let order: (String, String, Option<String>, i64, String, i64, i32, String, Option<String>, Option<String>, i64) =
                    sqlx::query_as(
                        "SELECT invoice_number, status, table_id, subtotal, discount_type, discount_value, vat_percent, notes,
                                customer_id, promotion_id, points_redeemed
                         FROM orders WHERE id = $1 FOR UPDATE",
                    )
                    .bind(order_id)
                    .fetch_optional(&mut *tx)
                    .await?
                    .ok_or(AppError::NotFound)?;

                let (invoice_number, status, table_id, subtotal, cur_disc_type, cur_disc_val, vat_percent, cur_notes, cur_cid, cur_pid, cur_pts) = order;
                if status != "open" {
                    return Err(AppError::BadRequest(
                        "Đơn hàng này không ở trạng thái đang mở để thanh toán.".to_string(),
                    ));
                }
                let item_rows: Vec<(Option<String>, i32)> = sqlx::query_as(
                    "SELECT product_id, quantity FROM order_items WHERE order_id = $1",
                )
                .bind(order_id)
                .fetch_all(&mut *tx)
                .await?;
                if item_rows.is_empty() {
                    return Err(AppError::BadRequest(
                        "Không thể thanh toán đơn hàng chưa có món.".to_string(),
                    ));
                }
                let mut item_qty: HashMap<String, i32> = HashMap::new();
                for (pid, qty) in item_rows {
                    if let Some(p) = pid {
                        *item_qty.entry(p).or_insert(0) += qty;
                    }
                }

                let next_customer_id = if req.clear_customer.unwrap_or(false) {
                    None
                } else if let Some(cid) = req.customer_id {
                    let t = cid.trim().to_string();
                    if t.is_empty() { None } else { Some(t) }
                } else {
                    cur_cid
                };
                let next_points_to_redeem = if let Some(pts) = req.points_to_redeem {
                    pts
                } else if next_customer_id.is_none() || req.clear_customer.unwrap_or(false) {
                    0
                } else {
                    cur_pts
                };
                if next_points_to_redeem < 0 {
                    return Err(AppError::BadRequest(
                        "Số điểm đổi không được âm.".to_string(),
                    ));
                }
                if next_points_to_redeem > 0 && next_customer_id.is_none() {
                    return Err(AppError::BadRequest(
                        "Vui lòng gắn khách hàng trước khi đổi điểm tích lũy.".to_string(),
                    ));
                }

                let (next_promo_id, next_promo_code) = if req.clear_promotion.unwrap_or(false) {
                    (None, None)
                } else if req.promotion_id.is_some() || req.promotion_code.is_some() {
                    (
                        req.promotion_id
                            .as_deref()
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .map(ToOwned::to_owned),
                        req.promotion_code
                            .as_deref()
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .map(ToOwned::to_owned),
                    )
                } else {
                    (cur_pid, None)
                };

                let points_discount_amount = if let Some(ref cid) = next_customer_id {
                    crm::check_customer_for_order_pg(
                        &mut tx,
                        cid,
                        next_points_to_redeem,
                        settings.loyalty_redeem_vnd_per_point,
                    )
                    .await?
                } else {
                    0
                };
                let (resolved_promo_id, resolved_promo_code, promo_discount_amount) =
                    match promotions::resolve_and_validate_promo_pg(
                        &mut tx,
                        next_promo_id.as_deref(),
                        next_promo_code.as_deref(),
                        &item_qty,
                        subtotal,
                        now,
                        &settings.timezone,
                    )
                    .await?
                    {
                        Some((p, disc)) => (Some(p.id), p.code.or(Some(p.name)), disc),
                        None => (None, None, 0),
                    };

                let (discount_type, discount_value) = validate_discount(
                    req.discount_type.as_deref().unwrap_or(&cur_disc_type),
                    req.discount_value.unwrap_or(cur_disc_val),
                )?;
                let (discount_amount, vat_amount, total_amount) = compute_order_totals_with_crm(
                    subtotal,
                    &discount_type,
                    discount_value,
                    promo_discount_amount,
                    points_discount_amount,
                    vat_percent,
                );
                let next_notes = req
                    .notes
                    .map(|n| n.trim().to_string())
                    .unwrap_or(cur_notes);

                let validated_payments = validate_payments(&req.payments, total_amount)?;

                sqlx::query(
                    "UPDATE orders
                     SET discount_type = $1, discount_value = $2, discount_amount = $3,
                         vat_amount = $4, total_amount = $5,
                         customer_id = $6, promotion_id = $7, promotion_code_snapshot = $8,
                         promotion_discount_amount = $9, points_redeemed = $10, points_discount_amount = $11,
                         notes = $12, status = 'paid', paid_at = $13, updated_at = $14
                     WHERE id = $15",
                )
                .bind(&discount_type)
                .bind(discount_value)
                .bind(discount_amount)
                .bind(vat_amount)
                .bind(total_amount)
                .bind(&next_customer_id)
                .bind(&resolved_promo_id)
                .bind(&resolved_promo_code)
                .bind(promo_discount_amount)
                .bind(next_points_to_redeem)
                .bind(points_discount_amount)
                .bind(&next_notes)
                .bind(now)
                .bind(now)
                .bind(order_id)
                .execute(&mut *tx)
                .await?;

                apply_payments_pg(
                    &mut tx,
                    order_id,
                    &invoice_number,
                    &validated_payments,
                    actor_id,
                    &settings.timezone,
                    now,
                )
                .await?;

                recipes::deduct_inventory_and_snapshot_cogs_pg(
                    &mut tx,
                    order_id,
                    &invoice_number,
                    actor_id,
                    now,
                )
                .await?;

                if let Some(ref pid) = resolved_promo_id {
                    promotions::increment_promo_usage_pg(&mut tx, pid, now).await?;
                }
                if let Some(ref cid) = next_customer_id {
                    crm::apply_loyalty_on_pay_pg(
                        &mut tx,
                        order_id,
                        &invoice_number,
                        cid,
                        next_points_to_redeem,
                        total_amount,
                        &settings,
                        actor_id,
                        now,
                    )
                    .await?;
                }

                if let Some(ref tid) = table_id {
                    sync_table_status_pg(&mut tx, tid, now).await?;
                }
                tx.commit().await?;
            }
        }

        self.get_order_detail(order_id).await
    }

    // ------------------------------------------------------------------
    // Cancel open draft order
    // ------------------------------------------------------------------
    pub async fn cancel_order(
        &self,
        order_id: &str,
        req: CancelOrderRequest,
        actor_id: &str,
    ) -> AppResult<OrderDetail> {
        let reason = req.reason.trim().to_string();
        if reason.is_empty() {
            return Err(AppError::BadRequest(
                "Vui lòng nhập lý do hủy đơn hàng.".to_string(),
            ));
        }
        let now = Utc::now();

        match self {
            Self::Sqlite(pool) => {
                let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
                let (status, table_id): (String, Option<String>) =
                    sqlx::query_as("SELECT status, table_id FROM orders WHERE id = ?")
                        .bind(order_id)
                        .fetch_optional(&mut *tx)
                        .await?
                        .ok_or(AppError::NotFound)?;
                if status != "open" {
                    return Err(AppError::BadRequest(
                        "Chỉ được hủy đơn nháp đang mở. Với hóa đơn đã thanh toán, vui lòng dùng Hoàn tiền."
                            .to_string(),
                    ));
                }
                sqlx::query(
                    "UPDATE orders
                     SET status = 'cancelled', cancelled_at = ?, cancelled_by = ?, cancelled_reason = ?, updated_at = ?
                     WHERE id = ?",
                )
                .bind(now)
                .bind(actor_id)
                .bind(&reason)
                .bind(now)
                .bind(order_id)
                .execute(&mut *tx)
                .await?;

                if let Some(ref tid) = table_id {
                    sync_table_status_sqlite(&mut tx, tid, now).await?;
                }
                tx.commit().await?;
            }
            Self::Postgres(pool) => {
                let mut tx = pool.begin().await?;
                let (status, table_id): (String, Option<String>) =
                    sqlx::query_as("SELECT status, table_id FROM orders WHERE id = $1 FOR UPDATE")
                        .bind(order_id)
                        .fetch_optional(&mut *tx)
                        .await?
                        .ok_or(AppError::NotFound)?;
                if status != "open" {
                    return Err(AppError::BadRequest(
                        "Chỉ được hủy đơn nháp đang mở. Với hóa đơn đã thanh toán, vui lòng dùng Hoàn tiền."
                            .to_string(),
                    ));
                }
                sqlx::query(
                    "UPDATE orders
                     SET status = 'cancelled', cancelled_at = $1, cancelled_by = $2, cancelled_reason = $3, updated_at = $4
                     WHERE id = $5",
                )
                .bind(now)
                .bind(actor_id)
                .bind(&reason)
                .bind(now)
                .bind(order_id)
                .execute(&mut *tx)
                .await?;

                if let Some(ref tid) = table_id {
                    sync_table_status_pg(&mut tx, tid, now).await?;
                }
                tx.commit().await?;
            }
        }

        self.get_order_detail(order_id).await
    }

    // ------------------------------------------------------------------
    // Refund paid order (ATOMIC: mark refunded + reverse cash_ledger)
    // ------------------------------------------------------------------
    pub async fn refund_order(
        &self,
        order_id: &str,
        req: RefundOrderRequest,
        actor_id: &str,
        default_timezone: &str,
    ) -> AppResult<(OrderDetail, i64)> {
        let reason = req.reason.trim().to_string();
        if reason.is_empty() {
            return Err(AppError::BadRequest(
                "Bắt buộc nhập lý do hoàn tiền hóa đơn.".to_string(),
            ));
        }
        let restore_inventory = req.restore_inventory.unwrap_or(false);
        let settings = self.get_store_settings(default_timezone).await?;
        let now = Utc::now();

        let refunded_cash: i64 = match self {
            Self::Sqlite(pool) => {
                let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
                let (invoice_number, status, customer_id, points_redeemed, points_earned, total_amount): (String, String, Option<String>, i64, i64, i64) =
                    sqlx::query_as(
                        "SELECT invoice_number, status, customer_id, points_redeemed, points_earned, total_amount
                         FROM orders WHERE id = ?",
                    )
                    .bind(order_id)
                    .fetch_optional(&mut *tx)
                    .await?
                    .ok_or(AppError::NotFound)?;
                if status != "paid" {
                    return Err(AppError::BadRequest(
                        "Chỉ có thể hoàn tiền hóa đơn đã thanh toán.".to_string(),
                    ));
                }

                sqlx::query(
                    "UPDATE orders
                     SET status = 'refunded', cancelled_at = ?, cancelled_by = ?, cancelled_reason = ?, updated_at = ?
                     WHERE id = ?",
                )
                .bind(now)
                .bind(actor_id)
                .bind(&reason)
                .bind(now)
                .bind(order_id)
                .execute(&mut *tx)
                .await?;

                let cash_payments: Vec<(String, i64)> = sqlx::query_as(
                    "SELECT id, amount FROM payments WHERE order_id = ? AND method = 'cash' ORDER BY paid_at ASC, id ASC",
                )
                .bind(order_id)
                .fetch_all(&mut *tx)
                .await?;

                let mut total_refund_cash: i64 = 0;
                if !cash_payments.is_empty() {
                    let active_shift_id = active_shift_id_sqlite(&mut tx).await?;
                    let (mut running_balance, mut last_ts) = ledger_head_sqlite(&mut tx).await?;
                    for (payment_id, amount) in cash_payments {
                        running_balance -= amount;
                        total_refund_cash += amount;
                        let entry_ts = next_monotonic_ts(last_ts, now);
                        last_ts = Some(entry_ts);
                        sqlx::query(
                            "INSERT INTO cash_ledger (
                                id, order_id, invoice_number, payment_id, shift_id, entry_type,
                                cash_due, cash_received, change_given, net_cash_delta, running_balance,
                                cashier_id, note, created_at
                            ) VALUES (?, ?, ?, ?, ?, 'refund_cash', ?, 0, 0, ?, ?, ?, ?, ?)",
                        )
                        .bind(Uuid::new_v4().to_string())
                        .bind(order_id)
                        .bind(&invoice_number)
                        .bind(&payment_id)
                        .bind(&active_shift_id)
                        .bind(amount)
                        .bind(-amount)
                        .bind(running_balance)
                        .bind(actor_id)
                        .bind(format!("Hoàn tiền mặt {}: {}", invoice_number, reason))
                        .bind(entry_ts)
                        .execute(&mut *tx)
                        .await?;
                    }
                }
                let non_cash_payments_sqlite: Vec<(String, String, i64)> = sqlx::query_as(
                    "SELECT id, method, amount FROM payments WHERE order_id = ? AND method != 'cash' ORDER BY paid_at ASC, id ASC",
                )
                .bind(order_id)
                .fetch_all(&mut *tx)
                .await?;
                let tx_date = time::local_date_key(now, &settings.timezone);
                for (pid, method, amount) in non_cash_payments_sqlite {
                    if let Some((acc_code, _)) = payment_method_to_fund_info(&method) {
                        finance::record_fund_flow_by_code_sqlite(
                            &mut tx,
                            acc_code,
                            "outflow",
                            "pos_refund",
                            amount,
                            Some("order_refund"),
                            Some(&pid),
                            &format!("Hoàn tiền ({}) {}: {}", method, invoice_number, reason),
                            &tx_date,
                            Some(actor_id),
                            now,
                        )
                        .await?;
                    }
                }
                if restore_inventory {
                    let _ = recipes::restore_inventory_for_order_sqlite(
                        &mut tx,
                        order_id,
                        &invoice_number,
                        &reason,
                        actor_id,
                        now,
                    )
                    .await?;
                }
                if let Some(ref cid) = customer_id {
                    crm::reverse_loyalty_on_refund_sqlite(
                        &mut tx,
                        order_id,
                        &invoice_number,
                        cid,
                        points_redeemed,
                        points_earned,
                        total_amount,
                        &settings,
                        &reason,
                        actor_id,
                        now,
                    )
                    .await?;
                }
                tx.commit().await?;
                total_refund_cash
            }
            Self::Postgres(pool) => {
                let mut tx = pool.begin().await?;
                // Strict lock order: 71002 -> 71003 -> 71004 (if restore) -> 71005 (crm) -> orders row
                sqlx::query("SELECT pg_advisory_xact_lock(71002)")
                    .execute(&mut *tx)
                    .await?;
                sqlx::query("SELECT pg_advisory_xact_lock(71003)")
                    .execute(&mut *tx)
                    .await?;
                if restore_inventory {
                    sqlx::query("SELECT pg_advisory_xact_lock(71004)")
                        .execute(&mut *tx)
                        .await?;
                }
                sqlx::query("SELECT pg_advisory_xact_lock(71005)")
                    .execute(&mut *tx)
                    .await?;
                sqlx::query("SELECT pg_advisory_xact_lock(71006)")
                    .execute(&mut *tx)
                    .await?;
                let (invoice_number, status, customer_id, points_redeemed, points_earned, total_amount): (String, String, Option<String>, i64, i64, i64) = sqlx::query_as(
                    "SELECT invoice_number, status, customer_id, points_redeemed, points_earned, total_amount
                     FROM orders WHERE id = $1 FOR UPDATE",
                )
                .bind(order_id)
                .fetch_optional(&mut *tx)
                .await?
                .ok_or(AppError::NotFound)?;
                if status != "paid" {
                    return Err(AppError::BadRequest(
                        "Chỉ có thể hoàn tiền hóa đơn đã thanh toán.".to_string(),
                    ));
                }

                sqlx::query(
                    "UPDATE orders
                     SET status = 'refunded', cancelled_at = $1, cancelled_by = $2, cancelled_reason = $3, updated_at = $4
                     WHERE id = $5",
                )
                .bind(now)
                .bind(actor_id)
                .bind(&reason)
                .bind(now)
                .bind(order_id)
                .execute(&mut *tx)
                .await?;

                let cash_payments: Vec<(String, i64)> = sqlx::query_as(
                    "SELECT id, amount FROM payments WHERE order_id = $1 AND method = 'cash' ORDER BY paid_at ASC, id ASC",
                )
                .bind(order_id)
                .fetch_all(&mut *tx)
                .await?;

                let mut total_refund_cash: i64 = 0;
                if !cash_payments.is_empty() {
                    let active_shift_id = active_shift_id_pg(&mut tx).await?;
                    let (mut running_balance, mut last_ts) = ledger_head_pg(&mut tx).await?;
                    for (payment_id, amount) in cash_payments {
                        running_balance -= amount;
                        total_refund_cash += amount;
                        let entry_ts = next_monotonic_ts(last_ts, now);
                        last_ts = Some(entry_ts);
                        sqlx::query(
                            "INSERT INTO cash_ledger (
                                id, order_id, invoice_number, payment_id, shift_id, entry_type,
                                cash_due, cash_received, change_given, net_cash_delta, running_balance,
                                cashier_id, note, created_at
                            ) VALUES ($1, $2, $3, $4, $5, 'refund_cash', $6, 0, 0, $7, $8, $9, $10, $11)",
                        )
                        .bind(Uuid::new_v4().to_string())
                        .bind(order_id)
                        .bind(&invoice_number)
                        .bind(&payment_id)
                        .bind(&active_shift_id)
                        .bind(amount)
                        .bind(-amount)
                        .bind(running_balance)
                        .bind(actor_id)
                        .bind(format!("Hoàn tiền mặt {}: {}", invoice_number, reason))
                        .bind(entry_ts)
                        .execute(&mut *tx)
                        .await?;
                    }
                }
                let non_cash_payments_pg: Vec<(String, String, i64)> = sqlx::query_as(
                    "SELECT id, method, amount FROM payments WHERE order_id = $1 AND method != 'cash' ORDER BY paid_at ASC, id ASC",
                )
                .bind(order_id)
                .fetch_all(&mut *tx)
                .await?;
                let tx_date = time::local_date_key(now, &settings.timezone);
                for (pid, method, amount) in non_cash_payments_pg {
                    if let Some((acc_code, _)) = payment_method_to_fund_info(&method) {
                        finance::record_fund_flow_by_code_pg(
                            &mut tx,
                            acc_code,
                            "outflow",
                            "pos_refund",
                            amount,
                            Some("order_refund"),
                            Some(&pid),
                            &format!("Hoàn tiền ({}) {}: {}", method, invoice_number, reason),
                            &tx_date,
                            Some(actor_id),
                            now,
                        )
                        .await?;
                    }
                }
                if restore_inventory {
                    let _ = recipes::restore_inventory_for_order_pg(
                        &mut tx,
                        order_id,
                        &invoice_number,
                        &reason,
                        actor_id,
                        now,
                    )
                    .await?;
                }
                if let Some(ref cid) = customer_id {
                    crm::reverse_loyalty_on_refund_pg(
                        &mut tx,
                        order_id,
                        &invoice_number,
                        cid,
                        points_redeemed,
                        points_earned,
                        total_amount,
                        &settings,
                        &reason,
                        actor_id,
                        now,
                    )
                    .await?;
                }
                tx.commit().await?;
                total_refund_cash
            }
        };

        let detail = self.get_order_detail(order_id).await?;
        Ok((detail, refunded_cash))
    }
}

// ----------------------------------------------------------------------
// Internal pure & transactional helpers
// ----------------------------------------------------------------------
fn validate_payments(payments: &[PaymentInput], total_amount: i64) -> AppResult<Vec<ValidatedPayment>> {
    if total_amount == 0 && payments.is_empty() {
        return Ok(Vec::new());
    }
    if payments.is_empty() {
        return Err(AppError::BadRequest(
            "Vui lòng chọn phương thức thanh toán.".to_string(),
        ));
    }

    let mut out = Vec::with_capacity(payments.len());
    let mut sum: i64 = 0;

    for p in payments {
        let method = validate_payment_method(&p.method)?;
        if p.amount <= 0 {
            return Err(AppError::BadRequest(
                "Số tiền thanh toán của mỗi phương thức phải lớn hơn 0.".to_string(),
            ));
        }
        sum = sum.saturating_add(p.amount);

        let (cash_received, change_given) = if method == "cash" {
            let received = p.cash_received.unwrap_or(p.amount);
            if received < p.amount {
                return Err(AppError::BadRequest(format!(
                    "Tiền mặt khách đưa ({}₫) nhỏ hơn số tiền cần thu ({}₫).",
                    received, p.amount
                )));
            }
            (Some(received), Some(received - p.amount))
        } else {
            (None, None)
        };

        let reference_code = p
            .reference_code
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);

        out.push(ValidatedPayment {
            method,
            amount: p.amount,
            cash_received,
            change_given,
            reference_code,
        });
    }

    if sum != total_amount {
        return Err(AppError::BadRequest(format!(
            "Tổng số tiền thanh toán ({}₫) không khớp tổng hóa đơn ({}₫).",
            sum, total_amount
        )));
    }

    Ok(out)
}

fn next_monotonic_ts(prev_max: Option<DateTime<Utc>>, candidate: DateTime<Utc>) -> DateTime<Utc> {
    match prev_max {
        Some(prev) if prev >= candidate => prev + Duration::milliseconds(1),
        _ => candidate,
    }
}

pub(crate) async fn next_invoice_number_sqlite(
    tx: &mut Transaction<'_, Sqlite>,
    prefix: &str,
) -> AppResult<String> {
    let pattern = format!("{}%", prefix);
    let last: Option<String> = sqlx::query_scalar(
        "SELECT invoice_number FROM orders WHERE invoice_number LIKE ? ORDER BY invoice_number DESC LIMIT 1",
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
    Ok(format!("{}{:04}", prefix, next_seq))
}

pub(crate) async fn next_invoice_number_pg(
    tx: &mut Transaction<'_, Postgres>,
    prefix: &str,
) -> AppResult<String> {
    sqlx::query("SELECT pg_advisory_xact_lock(71001)")
        .execute(&mut **tx)
        .await?;
    let pattern = format!("{}%", prefix);
    let last: Option<String> = sqlx::query_scalar(
        "SELECT invoice_number FROM orders WHERE invoice_number LIKE $1 ORDER BY invoice_number DESC LIMIT 1",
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
    Ok(format!("{}{:04}", prefix, next_seq))
}

async fn ledger_head_sqlite(tx: &mut Transaction<'_, Sqlite>) -> AppResult<(i64, Option<DateTime<Utc>>)> {
    let balance: i64 = sqlx::query_scalar(
        "SELECT CAST(COALESCE(SUM(net_cash_delta), 0) AS BIGINT) FROM cash_ledger",
    )
    .fetch_one(&mut **tx)
    .await?;
    let last_ts: Option<DateTime<Utc>> =
        sqlx::query_scalar("SELECT created_at FROM cash_ledger ORDER BY created_at DESC LIMIT 1")
            .fetch_optional(&mut **tx)
            .await?;
    Ok((balance, last_ts))
}

async fn ledger_head_pg(tx: &mut Transaction<'_, Postgres>) -> AppResult<(i64, Option<DateTime<Utc>>)> {
    sqlx::query("SELECT pg_advisory_xact_lock(71002)")
        .execute(&mut **tx)
        .await?;
    let balance: i64 = sqlx::query_scalar(
        "SELECT CAST(COALESCE(SUM(net_cash_delta), 0) AS BIGINT) FROM cash_ledger",
    )
    .fetch_one(&mut **tx)
    .await?;
    let last_ts: Option<DateTime<Utc>> =
        sqlx::query_scalar("SELECT created_at FROM cash_ledger ORDER BY created_at DESC LIMIT 1")
            .fetch_optional(&mut **tx)
            .await?;
    Ok((balance, last_ts))
}

pub(crate) async fn insert_prepared_items_sqlite(
    tx: &mut Transaction<'_, Sqlite>,
    order_id: &str,
    items: &[PreparedOrderItem],
    now: DateTime<Utc>,
) -> AppResult<()> {
    for (idx, item) in items.iter().enumerate() {
        let item_id = Uuid::new_v4().to_string();
        let item_ts = now + Duration::microseconds(idx as i64);
        sqlx::query(
            "INSERT INTO order_items (
                id, order_id, product_id, variant_id, product_name_snapshot, variant_name_snapshot,
                unit_price, unit_cost_snapshot, quantity, line_total, notes, kitchen_status, created_at
            ) VALUES (?, ?, ?, ?, ?, ?, ?, 0, ?, ?, ?, 'pending', ?)",
        )
        .bind(&item_id)
        .bind(order_id)
        .bind(&item.product_id)
        .bind(&item.variant_id)
        .bind(&item.product_name_snapshot)
        .bind(&item.variant_name_snapshot)
        .bind(item.unit_price)
        .bind(item.quantity)
        .bind(item.line_total)
        .bind(&item.notes)
        .bind(item_ts)
        .execute(&mut **tx)
        .await?;

        for m in &item.modifiers {
            sqlx::query(
                "INSERT INTO order_item_modifiers (
                    id, order_item_id, modifier_option_id, group_name_snapshot, option_name_snapshot, price_adjustment
                ) VALUES (?, ?, ?, ?, ?, ?)",
            )
            .bind(Uuid::new_v4().to_string())
            .bind(&item_id)
            .bind(&m.modifier_option_id)
            .bind(&m.group_name_snapshot)
            .bind(&m.option_name_snapshot)
            .bind(m.price_adjustment)
            .execute(&mut **tx)
            .await?;
        }
    }
    Ok(())
}

pub(crate) async fn insert_prepared_items_pg(
    tx: &mut Transaction<'_, Postgres>,
    order_id: &str,
    items: &[PreparedOrderItem],
    now: DateTime<Utc>,
) -> AppResult<()> {
    for (idx, item) in items.iter().enumerate() {
        let item_id = Uuid::new_v4().to_string();
        let item_ts = now + Duration::microseconds(idx as i64);
        sqlx::query(
            "INSERT INTO order_items (
                id, order_id, product_id, variant_id, product_name_snapshot, variant_name_snapshot,
                unit_price, unit_cost_snapshot, quantity, line_total, notes, kitchen_status, created_at
            ) VALUES ($1, $2, $3, $4, $5, $6, $7, 0, $8, $9, $10, 'pending', $11)",
        )
        .bind(&item_id)
        .bind(order_id)
        .bind(&item.product_id)
        .bind(&item.variant_id)
        .bind(&item.product_name_snapshot)
        .bind(&item.variant_name_snapshot)
        .bind(item.unit_price)
        .bind(item.quantity)
        .bind(item.line_total)
        .bind(&item.notes)
        .bind(item_ts)
        .execute(&mut **tx)
        .await?;

        for m in &item.modifiers {
            sqlx::query(
                "INSERT INTO order_item_modifiers (
                    id, order_item_id, modifier_option_id, group_name_snapshot, option_name_snapshot, price_adjustment
                ) VALUES ($1, $2, $3, $4, $5, $6)",
            )
            .bind(Uuid::new_v4().to_string())
            .bind(&item_id)
            .bind(&m.modifier_option_id)
            .bind(&m.group_name_snapshot)
            .bind(&m.option_name_snapshot)
            .bind(m.price_adjustment)
            .execute(&mut **tx)
            .await?;
        }
    }
    Ok(())
}

async fn active_shift_id_sqlite(tx: &mut Transaction<'_, Sqlite>) -> AppResult<Option<String>> {
    let shift_id: Option<String> = sqlx::query_scalar(
        "SELECT id FROM shifts WHERE status = 'open' ORDER BY opened_at DESC LIMIT 1",
    )
    .fetch_optional(&mut **tx)
    .await?;
    Ok(shift_id)
}

async fn active_shift_id_pg(tx: &mut Transaction<'_, Postgres>) -> AppResult<Option<String>> {
    let shift_id: Option<String> = sqlx::query_scalar(
        "SELECT id FROM shifts WHERE status = 'open' ORDER BY opened_at DESC LIMIT 1",
    )
    .fetch_optional(&mut **tx)
    .await?;
    Ok(shift_id)
}

async fn apply_payments_sqlite(
    tx: &mut Transaction<'_, Sqlite>,
    order_id: &str,
    invoice_number: &str,
    payments: &[ValidatedPayment],
    actor_id: &str,
    tz: &str,
    now: DateTime<Utc>,
) -> AppResult<()> {
    let active_shift_id = active_shift_id_sqlite(tx).await?;
    let tx_date = time::local_date_key(now, tz);
    let has_cash = payments.iter().any(|p| p.method == "cash");
    let (mut running_balance, mut last_ts) = if has_cash {
        ledger_head_sqlite(tx).await?
    } else {
        (0, None)
    };

    for p in payments {
        let payment_id = Uuid::new_v4().to_string();
        sqlx::query(
            "INSERT INTO payments (
                id, order_id, method, amount, cash_received, change_given, reference_code, shift_id, cashier_id, paid_at
            ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&payment_id)
        .bind(order_id)
        .bind(&p.method)
        .bind(p.amount)
        .bind(p.cash_received)
        .bind(p.change_given)
        .bind(&p.reference_code)
        .bind(&active_shift_id)
        .bind(actor_id)
        .bind(now)
        .execute(&mut **tx)
        .await?;

        if p.method == "cash" {
            let received = p.cash_received.unwrap_or(p.amount);
            let change = p.change_given.unwrap_or(0);
            running_balance += p.amount;
            let entry_ts = next_monotonic_ts(last_ts, now);
            last_ts = Some(entry_ts);

            sqlx::query(
                "INSERT INTO cash_ledger (
                    id, order_id, invoice_number, payment_id, shift_id, entry_type,
                    cash_due, cash_received, change_given, net_cash_delta, running_balance,
                    cashier_id, note, created_at
                ) VALUES (?, ?, ?, ?, ?, 'sale_cash', ?, ?, ?, ?, ?, ?, ?, ?)",
            )
            .bind(Uuid::new_v4().to_string())
            .bind(order_id)
            .bind(invoice_number)
            .bind(&payment_id)
            .bind(&active_shift_id)
            .bind(p.amount)
            .bind(received)
            .bind(change)
            .bind(p.amount)
            .bind(running_balance)
            .bind(actor_id)
            .bind(format!("Thu tiền mặt hóa đơn {}", invoice_number))
            .bind(entry_ts)
            .execute(&mut **tx)
            .await?;
        } else if let Some((acc_code, category)) = payment_method_to_fund_info(&p.method) {
            finance::record_fund_flow_by_code_sqlite(
                tx,
                acc_code,
                "inflow",
                category,
                p.amount,
                Some("order_payment"),
                Some(&payment_id),
                &format!("Thu {} hóa đơn {}", p.method, invoice_number),
                &tx_date,
                Some(actor_id),
                now,
            )
            .await?;
        }
    }
    Ok(())
}

async fn apply_payments_pg(
    tx: &mut Transaction<'_, Postgres>,
    order_id: &str,
    invoice_number: &str,
    payments: &[ValidatedPayment],
    actor_id: &str,
    tz: &str,
    now: DateTime<Utc>,
) -> AppResult<()> {
    // Strict lock order is already acquired by callers: 71001 < 71002 < 71003 < 71004 < 71005 < 71006.
    let has_cash = payments.iter().any(|p| p.method == "cash");
    let tx_date = time::local_date_key(now, tz);
    if has_cash {
        sqlx::query("SELECT pg_advisory_xact_lock(71002)")
            .execute(&mut **tx)
            .await?;
    }
    sqlx::query("SELECT pg_advisory_xact_lock(71003)")
        .execute(&mut **tx)
        .await?;
    let active_shift_id = active_shift_id_pg(tx).await?;
    let (mut running_balance, mut last_ts) = if has_cash {
        ledger_head_pg(tx).await?
    } else {
        (0, None)
    };

    for p in payments {
        let payment_id = Uuid::new_v4().to_string();
        sqlx::query(
            "INSERT INTO payments (
                id, order_id, method, amount, cash_received, change_given, reference_code, shift_id, cashier_id, paid_at
            ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        )
        .bind(&payment_id)
        .bind(order_id)
        .bind(&p.method)
        .bind(p.amount)
        .bind(p.cash_received)
        .bind(p.change_given)
        .bind(&p.reference_code)
        .bind(&active_shift_id)
        .bind(actor_id)
        .bind(now)
        .execute(&mut **tx)
        .await?;

        if p.method == "cash" {
            let received = p.cash_received.unwrap_or(p.amount);
            let change = p.change_given.unwrap_or(0);
            running_balance += p.amount;
            let entry_ts = next_monotonic_ts(last_ts, now);
            last_ts = Some(entry_ts);

            sqlx::query(
                "INSERT INTO cash_ledger (
                    id, order_id, invoice_number, payment_id, shift_id, entry_type,
                    cash_due, cash_received, change_given, net_cash_delta, running_balance,
                    cashier_id, note, created_at
                ) VALUES ($1, $2, $3, $4, $5, 'sale_cash', $6, $7, $8, $9, $10, $11, $12, $13)",
            )
            .bind(Uuid::new_v4().to_string())
            .bind(order_id)
            .bind(invoice_number)
            .bind(&payment_id)
            .bind(&active_shift_id)
            .bind(p.amount)
            .bind(received)
            .bind(change)
            .bind(p.amount)
            .bind(running_balance)
            .bind(actor_id)
            .bind(format!("Thu tiền mặt hóa đơn {}", invoice_number))
            .bind(entry_ts)
            .execute(&mut **tx)
            .await?;
        } else if let Some((acc_code, category)) = payment_method_to_fund_info(&p.method) {
            finance::record_fund_flow_by_code_pg(
                tx,
                acc_code,
                "inflow",
                category,
                p.amount,
                Some("order_payment"),
                Some(&payment_id),
                &format!("Thu {} hóa đơn {}", p.method, invoice_number),
                &tx_date,
                Some(actor_id),
                now,
            )
            .await?;
        }
    }
    Ok(())
}

pub(crate) async fn recompute_order_totals_sqlite(
    tx: &mut Transaction<'_, Sqlite>,
    order_id: &str,
    now: DateTime<Utc>,
) -> AppResult<()> {
    let subtotal: i64 = sqlx::query_scalar(
        "SELECT CAST(COALESCE(SUM(line_total), 0) AS BIGINT) FROM order_items WHERE order_id = ?",
    )
    .bind(order_id)
    .fetch_one(&mut **tx)
    .await?;
    let (disc_type, disc_val, vat_pct, promo_id, pts_disc_amt): (String, i64, i32, Option<String>, i64) =
        sqlx::query_as(
            "SELECT discount_type, discount_value, vat_percent, promotion_id, points_discount_amount
             FROM orders WHERE id = ?",
        )
        .bind(order_id)
        .fetch_one(&mut **tx)
        .await?;

    let promo_disc_amt = if let Some(ref pid) = promo_id {
        let prow: Option<(String, String, i64, Option<i64>, i64, String)> = sqlx::query_as(
            "SELECT promo_type, discount_type, discount_value, max_discount_amount, min_order_amount, combo_items_json
             FROM promotions WHERE id = ?",
        )
        .bind(pid)
        .fetch_optional(&mut **tx)
        .await?;
        if let Some((pt, dt, dv, cap, min_amt, combo_json)) = prow {
            if subtotal >= min_amt {
                let combo_ok = if pt == "combo" {
                    let rows: Vec<(Option<String>, i32)> = sqlx::query_as(
                        "SELECT product_id, quantity FROM order_items WHERE order_id = ?",
                    )
                    .bind(order_id)
                    .fetch_all(&mut **tx)
                    .await?;
                    let mut qty_map: HashMap<String, i32> = HashMap::new();
                    for (prod_id, q) in rows {
                        if let Some(p) = prod_id {
                            *qty_map.entry(p).or_insert(0) += q;
                        }
                    }
                    parse_combo_items_json(&combo_json)
                        .iter()
                        .all(|r| qty_map.get(&r.product_id).copied().unwrap_or(0) >= r.min_quantity)
                } else {
                    true
                };
                if combo_ok {
                    compute_promotion_discount(subtotal, &dt, dv, cap)
                } else {
                    0
                }
            } else {
                0
            }
        } else {
            0
        }
    } else {
        0
    };

    let (disc_amt, vat_amt, total_amt) = compute_order_totals_with_crm(
        subtotal,
        &disc_type,
        disc_val,
        promo_disc_amt,
        pts_disc_amt,
        vat_pct,
    );
    sqlx::query(
        "UPDATE orders
         SET subtotal = ?, discount_amount = ?, promotion_discount_amount = ?,
             vat_amount = ?, total_amount = ?, updated_at = ?
         WHERE id = ?",
    )
    .bind(subtotal)
    .bind(disc_amt)
    .bind(promo_disc_amt)
    .bind(vat_amt)
    .bind(total_amt)
    .bind(now)
    .bind(order_id)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub(crate) async fn recompute_order_totals_pg(
    tx: &mut Transaction<'_, Postgres>,
    order_id: &str,
    now: DateTime<Utc>,
) -> AppResult<()> {
    let subtotal: i64 = sqlx::query_scalar(
        "SELECT CAST(COALESCE(SUM(line_total), 0) AS BIGINT) FROM order_items WHERE order_id = $1",
    )
    .bind(order_id)
    .fetch_one(&mut **tx)
    .await?;
    let (disc_type, disc_val, vat_pct, promo_id, pts_disc_amt): (String, i64, i32, Option<String>, i64) =
        sqlx::query_as(
            "SELECT discount_type, discount_value, vat_percent, promotion_id, points_discount_amount
             FROM orders WHERE id = $1",
        )
        .bind(order_id)
        .fetch_one(&mut **tx)
        .await?;

    let promo_disc_amt = if let Some(ref pid) = promo_id {
        let prow: Option<(String, String, i64, Option<i64>, i64, String)> = sqlx::query_as(
            "SELECT promo_type, discount_type, discount_value, max_discount_amount, min_order_amount, combo_items_json
             FROM promotions WHERE id = $1",
        )
        .bind(pid)
        .fetch_optional(&mut **tx)
        .await?;
        if let Some((pt, dt, dv, cap, min_amt, combo_json)) = prow {
            if subtotal >= min_amt {
                let combo_ok = if pt == "combo" {
                    let rows: Vec<(Option<String>, i32)> = sqlx::query_as(
                        "SELECT product_id, quantity FROM order_items WHERE order_id = $1",
                    )
                    .bind(order_id)
                    .fetch_all(&mut **tx)
                    .await?;
                    let mut qty_map: HashMap<String, i32> = HashMap::new();
                    for (prod_id, q) in rows {
                        if let Some(p) = prod_id {
                            *qty_map.entry(p).or_insert(0) += q;
                        }
                    }
                    parse_combo_items_json(&combo_json)
                        .iter()
                        .all(|r| qty_map.get(&r.product_id).copied().unwrap_or(0) >= r.min_quantity)
                } else {
                    true
                };
                if combo_ok {
                    compute_promotion_discount(subtotal, &dt, dv, cap)
                } else {
                    0
                }
            } else {
                0
            }
        } else {
            0
        }
    } else {
        0
    };

    let (disc_amt, vat_amt, total_amt) = compute_order_totals_with_crm(
        subtotal,
        &disc_type,
        disc_val,
        promo_disc_amt,
        pts_disc_amt,
        vat_pct,
    );
    sqlx::query(
        "UPDATE orders
         SET subtotal = $1, discount_amount = $2, promotion_discount_amount = $3,
             vat_amount = $4, total_amount = $5, updated_at = $6
         WHERE id = $7",
    )
    .bind(subtotal)
    .bind(disc_amt)
    .bind(promo_disc_amt)
    .bind(vat_amt)
    .bind(total_amt)
    .bind(now)
    .bind(order_id)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

async fn sync_table_status_sqlite(
    tx: &mut Transaction<'_, Sqlite>,
    table_id: &str,
    now: DateTime<Utc>,
) -> AppResult<()> {
    let open_count: i64 = sqlx::query_scalar(
        "SELECT CAST(COUNT(*) AS BIGINT) FROM orders WHERE table_id = ? AND status = 'open'",
    )
    .bind(table_id)
    .fetch_one(&mut **tx)
    .await?;
    let next_status = if open_count > 0 { "occupied" } else { "available" };
    sqlx::query("UPDATE cafe_tables SET status = ?, updated_at = ? WHERE id = ?")
        .bind(next_status)
        .bind(now)
        .bind(table_id)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

async fn sync_table_status_pg(
    tx: &mut Transaction<'_, Postgres>,
    table_id: &str,
    now: DateTime<Utc>,
) -> AppResult<()> {
    let open_count: i64 = sqlx::query_scalar(
        "SELECT CAST(COUNT(*) AS BIGINT) FROM orders WHERE table_id = $1 AND status = 'open'",
    )
    .bind(table_id)
    .fetch_one(&mut **tx)
    .await?;
    let next_status = if open_count > 0 { "occupied" } else { "available" };
    sqlx::query("UPDATE cafe_tables SET status = $1, updated_at = $2 WHERE id = $3")
        .bind(next_status)
        .bind(now)
        .bind(table_id)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

fn push_order_filters_sqlite<'a>(
    qb: &mut QueryBuilder<'a, Sqlite>,
    status: Option<&'a str>,
    channel: Option<&'a str>,
    table_id: Option<&'a str>,
    start_utc: Option<DateTime<Utc>>,
    end_utc: Option<DateTime<Utc>>,
) {
    if let Some(st) = status {
        qb.push(" AND o.status = ").push_bind(st);
    }
    if let Some(ch) = channel {
        qb.push(" AND o.channel = ").push_bind(ch);
    }
    if let Some(tid) = table_id.map(str::trim).filter(|s| !s.is_empty()) {
        qb.push(" AND o.table_id = ").push_bind(tid);
    }
    if let Some(s) = start_utc {
        qb.push(" AND o.created_at >= ").push_bind(s);
    }
    if let Some(e) = end_utc {
        qb.push(" AND o.created_at < ").push_bind(e);
    }
}

fn push_order_filters_pg<'a>(
    qb: &mut QueryBuilder<'a, Postgres>,
    status: Option<&'a str>,
    channel: Option<&'a str>,
    table_id: Option<&'a str>,
    start_utc: Option<DateTime<Utc>>,
    end_utc: Option<DateTime<Utc>>,
    search: Option<&'a str>,
) {
    if let Some(st) = status {
        qb.push(" AND o.status = ").push_bind(st);
    }
    if let Some(ch) = channel {
        qb.push(" AND o.channel = ").push_bind(ch);
    }
    if let Some(tid) = table_id.map(str::trim).filter(|s| !s.is_empty()) {
        qb.push(" AND o.table_id = ").push_bind(tid);
    }
    if let Some(s) = start_utc {
        qb.push(" AND o.created_at >= ").push_bind(s);
    }
    if let Some(e) = end_utc {
        qb.push(" AND o.created_at < ").push_bind(e);
    }
    if let Some(term) = search.map(str::trim).filter(|s| !s.is_empty()) {
        let pattern = format!("%{}%", term);
        qb.push(" AND (o.invoice_number ILIKE ")
            .push_bind(pattern.clone())
            .push(" OR o.notes ILIKE ")
            .push_bind(pattern.clone())
            .push(" OR COALESCE(t.name, '') ILIKE ")
            .push_bind(pattern.clone())
            .push(" OR COALESCE(c.full_name, '') ILIKE ")
            .push_bind(pattern.clone())
            .push(" OR COALESCE(c.phone, '') ILIKE ")
            .push_bind(pattern.clone())
            .push(" OR COALESCE(o.promotion_code_snapshot, '') ILIKE ")
            .push_bind(pattern.clone())
            .push(" OR COALESCE(u1.full_name, '') ILIKE ")
            .push_bind(pattern)
            .push(")");
    }
}

fn matches_order_search(o: &OrderRow, needle: &str) -> bool {
    o.invoice_number.to_lowercase().contains(needle)
        || o.notes.to_lowercase().contains(needle)
        || o.table_name
            .as_deref()
            .map(|s| s.to_lowercase().contains(needle))
            .unwrap_or(false)
        || o.created_by_name
            .as_deref()
            .map(|s| s.to_lowercase().contains(needle))
            .unwrap_or(false)
        || o.delivery_source
            .as_deref()
            .map(|s| s.to_lowercase().contains(needle))
            .unwrap_or(false)
        || o.customer_name
            .as_deref()
            .map(|s| s.to_lowercase().contains(needle))
            .unwrap_or(false)
        || o.customer_phone
            .as_deref()
            .map(|s| s.to_lowercase().contains(needle))
            .unwrap_or(false)
        || o.promotion_code_snapshot
            .as_deref()
            .map(|s| s.to_lowercase().contains(needle))
            .unwrap_or(false)
}
