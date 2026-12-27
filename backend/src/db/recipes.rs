use std::collections::{HashMap, HashSet};

use chrono::{DateTime, Utc};
use sqlx::{Postgres, Sqlite, Transaction};
use uuid::Uuid;

use crate::{
    db::DbPool,
    error::{AppError, AppResult},
    models::{
        HIGH_FOOD_COST_THRESHOLD_PERCENT, ListProductsQuery, MenuCostAnalysisItem,
        ProductRecipesResponse, RecipeGroupView, RecipeLineRow, RecipeLineView,
        RecipesCostAnalysisResponse, TheoreticalVsActualSummary, UpdateProductRecipesRequest,
        compute_food_cost_metrics, round_pct_1dp, round_qty_3dp,
    },
};

impl DbPool {
    // ------------------------------------------------------------------
    // GET / PUT product recipes (BOM)
    // ------------------------------------------------------------------
    pub async fn get_product_recipes(&self, product_id: &str) -> AppResult<ProductRecipesResponse> {
        let product = self.get_product_by_id(product_id).await?;
        let rows: Vec<RecipeLineRow> = match self {
            Self::Sqlite(pool) => {
                sqlx::query_as::<_, RecipeLineRow>(
                    "SELECT r.id, r.product_id, r.variant_id, r.ingredient_id,
                            i.sku AS ingredient_sku, i.name AS ingredient_name,
                            i.base_unit, i.weighted_avg_cost, i.current_stock,
                            r.quantity_required, r.notes
                     FROM recipes r
                     INNER JOIN ingredients i ON i.id = r.ingredient_id
                     WHERE r.product_id = ?
                     ORDER BY i.name ASC",
                )
                .bind(product_id)
                .fetch_all(pool)
                .await?
            }
            Self::Postgres(pool) => {
                sqlx::query_as::<_, RecipeLineRow>(
                    "SELECT r.id, r.product_id, r.variant_id, r.ingredient_id,
                            i.sku AS ingredient_sku, i.name AS ingredient_name,
                            i.base_unit, i.weighted_avg_cost, i.current_stock,
                            r.quantity_required, r.notes
                     FROM recipes r
                     INNER JOIN ingredients i ON i.id = r.ingredient_id
                     WHERE r.product_id = $1
                     ORDER BY i.name ASC",
                )
                .bind(product_id)
                .fetch_all(pool)
                .await?
            }
        };

        let mut default_rows = Vec::new();
        let mut by_variant: HashMap<String, Vec<RecipeLineRow>> = HashMap::new();
        for row in rows {
            if let Some(ref vid) = row.variant_id {
                by_variant.entry(vid.clone()).or_default().push(row);
            } else {
                default_rows.push(row);
            }
        }

        let default_recipe = build_recipe_group(
            None,
            "Mặc định (áp dụng khi chưa có công thức riêng theo Size)".to_string(),
            false,
            product.base_price,
            &default_rows,
        );

        let variant_recipes = product
            .variants
            .iter()
            .map(|v| {
                let selling_price = product.base_price.saturating_add(v.price_adjustment).max(0);
                if let Some(v_rows) = by_variant.get(&v.id) {
                    build_recipe_group(Some(v.id.clone()), v.name.clone(), false, selling_price, v_rows)
                } else {
                    build_recipe_group(
                        Some(v.id.clone()),
                        v.name.clone(),
                        !default_rows.is_empty(),
                        selling_price,
                        &default_rows,
                    )
                }
            })
            .collect();

        Ok(ProductRecipesResponse {
            product_id: product.id,
            product_sku: product.sku,
            product_name: product.name,
            category_name: product.category_name,
            base_price: product.base_price,
            threshold_percent: HIGH_FOOD_COST_THRESHOLD_PERCENT,
            default_recipe,
            variant_recipes,
        })
    }

    pub async fn update_product_recipes(
        &self,
        product_id: &str,
        req: UpdateProductRecipesRequest,
    ) -> AppResult<ProductRecipesResponse> {
        let product = self.get_product_by_id(product_id).await?;
        let variant_id = req
            .variant_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);

        if let Some(ref vid) = variant_id {
            if !product.variants.iter().any(|v| v.id == *vid) {
                return Err(AppError::BadRequest(
                    "Size/biến thể không thuộc sản phẩm này.".to_string(),
                ));
            }
        }

        let mut seen = HashSet::new();
        for line in &req.lines {
            if !line.quantity_required.is_finite() || line.quantity_required <= 0.0 {
                return Err(AppError::BadRequest(
                    "Định lượng nguyên liệu trong công thức phải lớn hơn 0.".to_string(),
                ));
            }
            if !seen.insert(line.ingredient_id.as_str()) {
                return Err(AppError::BadRequest(
                    "Không được lặp lại cùng 1 nguyên liệu trong một công thức.".to_string(),
                ));
            }
            let _ = self.get_ingredient_row(&line.ingredient_id).await.map_err(|_| {
                AppError::BadRequest(format!(
                    "Không tìm thấy nguyên liệu '{}'.",
                    line.ingredient_id
                ))
            })?;
        }

        let now = Utc::now();
        match self {
            Self::Sqlite(pool) => {
                let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
                if let Some(ref vid) = variant_id {
                    sqlx::query("DELETE FROM recipes WHERE product_id = ? AND variant_id = ?")
                        .bind(product_id)
                        .bind(vid)
                        .execute(&mut *tx)
                        .await?;
                } else {
                    sqlx::query("DELETE FROM recipes WHERE product_id = ? AND variant_id IS NULL")
                        .bind(product_id)
                        .execute(&mut *tx)
                        .await?;
                }
                for line in &req.lines {
                    sqlx::query(
                        "INSERT INTO recipes (
                            id, product_id, variant_id, ingredient_id, quantity_required, notes, created_at, updated_at
                        ) VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
                    )
                    .bind(Uuid::new_v4().to_string())
                    .bind(product_id)
                    .bind(&variant_id)
                    .bind(&line.ingredient_id)
                    .bind(round_qty_3dp(line.quantity_required))
                    .bind(line.notes.trim())
                    .bind(now)
                    .bind(now)
                    .execute(&mut *tx)
                    .await?;
                }
                tx.commit().await?;
            }
            Self::Postgres(pool) => {
                let mut tx = pool.begin().await?;
                sqlx::query("SELECT pg_advisory_xact_lock(71004)")
                    .execute(&mut *tx)
                    .await?;
                if let Some(ref vid) = variant_id {
                    sqlx::query("DELETE FROM recipes WHERE product_id = $1 AND variant_id = $2")
                        .bind(product_id)
                        .bind(vid)
                        .execute(&mut *tx)
                        .await?;
                } else {
                    sqlx::query("DELETE FROM recipes WHERE product_id = $1 AND variant_id IS NULL")
                        .bind(product_id)
                        .execute(&mut *tx)
                        .await?;
                }
                for line in &req.lines {
                    sqlx::query(
                        "INSERT INTO recipes (
                            id, product_id, variant_id, ingredient_id, quantity_required, notes, created_at, updated_at
                        ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
                    )
                    .bind(Uuid::new_v4().to_string())
                    .bind(product_id)
                    .bind(&variant_id)
                    .bind(&line.ingredient_id)
                    .bind(round_qty_3dp(line.quantity_required))
                    .bind(line.notes.trim())
                    .bind(now)
                    .bind(now)
                    .execute(&mut *tx)
                    .await?;
                }
                tx.commit().await?;
            }
        }

        self.get_product_recipes(product_id).await
    }

    // ------------------------------------------------------------------
    // Menu cost analysis + Theoretical vs Actual summary
    // ------------------------------------------------------------------
    pub async fn get_recipes_cost_analysis(&self) -> AppResult<RecipesCostAnalysisResponse> {
        let products = self.list_products(&ListProductsQuery::default()).await?;

        let (all_recipes, sales_rev, snapshot_cogs, waste_cost, stocktake_variance_sum) = match self
        {
            Self::Sqlite(pool) => {
                let r = sqlx::query_as::<_, RecipeLineRow>(
                    "SELECT r.id, r.product_id, r.variant_id, r.ingredient_id,
                            i.sku AS ingredient_sku, i.name AS ingredient_name,
                            i.base_unit, i.weighted_avg_cost, i.current_stock,
                            r.quantity_required, r.notes
                     FROM recipes r
                     INNER JOIN ingredients i ON i.id = r.ingredient_id",
                )
                .fetch_all(pool)
                .await?;

                let rev: i64 = sqlx::query_scalar(
                    "SELECT CAST(COALESCE(SUM(total_amount), 0) AS BIGINT) FROM orders WHERE status = 'paid'",
                )
                .fetch_one(pool)
                .await?;

                let cogs: i64 = sqlx::query_scalar(
                    "SELECT CAST(COALESCE(SUM(oi.unit_cost_snapshot * oi.quantity), 0) AS BIGINT)
                     FROM order_items oi
                     INNER JOIN orders o ON o.id = oi.order_id
                     WHERE o.status = 'paid'",
                )
                .fetch_one(pool)
                .await?;

                let waste: i64 = sqlx::query_scalar(
                    "SELECT CAST(COALESCE(SUM(total_cost), 0) AS BIGINT)
                     FROM inventory_transactions WHERE tx_type = 'waste_out'",
                )
                .fetch_one(pool)
                .await?;

                // Negative total_variance_value means stock shortage (extra actual cost)
                let st_var: i64 = sqlx::query_scalar(
                    "SELECT CAST(COALESCE(SUM(total_variance_value), 0) AS BIGINT) FROM stocktakes",
                )
                .fetch_one(pool)
                .await?;

                (r, rev, cogs, waste, st_var)
            }
            Self::Postgres(pool) => {
                let r = sqlx::query_as::<_, RecipeLineRow>(
                    "SELECT r.id, r.product_id, r.variant_id, r.ingredient_id,
                            i.sku AS ingredient_sku, i.name AS ingredient_name,
                            i.base_unit, i.weighted_avg_cost, i.current_stock,
                            r.quantity_required, r.notes
                     FROM recipes r
                     INNER JOIN ingredients i ON i.id = r.ingredient_id",
                )
                .fetch_all(pool)
                .await?;

                let rev: i64 = sqlx::query_scalar(
                    "SELECT CAST(COALESCE(SUM(total_amount), 0) AS BIGINT) FROM orders WHERE status = 'paid'",
                )
                .fetch_one(pool)
                .await?;

                let cogs: i64 = sqlx::query_scalar(
                    "SELECT CAST(COALESCE(SUM(oi.unit_cost_snapshot * oi.quantity), 0) AS BIGINT)
                     FROM order_items oi
                     INNER JOIN orders o ON o.id = oi.order_id
                     WHERE o.status = 'paid'",
                )
                .fetch_one(pool)
                .await?;

                let waste: i64 = sqlx::query_scalar(
                    "SELECT CAST(COALESCE(SUM(total_cost), 0) AS BIGINT)
                     FROM inventory_transactions WHERE tx_type = 'waste_out'",
                )
                .fetch_one(pool)
                .await?;

                let st_var: i64 = sqlx::query_scalar(
                    "SELECT CAST(COALESCE(SUM(total_variance_value), 0) AS BIGINT) FROM stocktakes",
                )
                .fetch_one(pool)
                .await?;

                (r, rev, cogs, waste, st_var)
            }
        };

        let mut default_map: HashMap<String, Vec<RecipeLineRow>> = HashMap::new();
        let mut variant_map: HashMap<(String, String), Vec<RecipeLineRow>> = HashMap::new();
        for row in all_recipes {
            if let Some(ref vid) = row.variant_id {
                variant_map
                    .entry((row.product_id.clone(), vid.clone()))
                    .or_default()
                    .push(row);
            } else {
                default_map
                    .entry(row.product_id.clone())
                    .or_default()
                    .push(row);
            }
        }

        let mut items = Vec::with_capacity(products.len());
        let mut products_with_recipe = 0usize;
        let mut high_cost_count = 0usize;
        let mut pct_sum = 0.0f64;

        for p in products {
            let default_variant_id = p
                .variants
                .iter()
                .find(|v| v.is_default)
                .or_else(|| p.variants.first())
                .map(|v| v.id.clone());
            let selected_lines = default_map.get(&p.id).or_else(|| {
                default_variant_id
                    .as_ref()
                    .and_then(|vid| variant_map.get(&(p.id.clone(), vid.clone())))
            });

            let has_recipe = selected_lines.map(|l| !l.is_empty()).unwrap_or(false);
            let ingredient_count = selected_lines.map(|l| l.len()).unwrap_or(0);
            let estimated_cogs = selected_lines
                .map(|lines| {
                    lines
                        .iter()
                        .map(|l| l.quantity_required * l.weighted_avg_cost)
                        .sum::<f64>()
                        .round() as i64
                })
                .unwrap_or(0);
            let (gross_profit, food_cost_percent, high_cost_warning) =
                compute_food_cost_metrics(estimated_cogs, p.base_price);

            if has_recipe {
                products_with_recipe += 1;
                pct_sum += food_cost_percent;
            }
            if high_cost_warning {
                high_cost_count += 1;
            }

            items.push(MenuCostAnalysisItem {
                product_id: p.id,
                product_sku: p.sku,
                product_name: p.name,
                category_name: p.category_name,
                status: p.status,
                has_recipe,
                selling_price: p.base_price,
                estimated_cogs,
                gross_profit,
                food_cost_percent,
                high_cost_warning,
                ingredient_count,
            });
        }

        let average_food_cost_percent = if products_with_recipe > 0 {
            round_pct_1dp(pct_sum / products_with_recipe as f64)
        } else {
            0.0
        };

        // Positive stocktake shortage cost = -total_variance_value (if total_variance_value < 0, cost increases)
        let stocktake_variance_cost = -stocktake_variance_sum;
        let actual_total_cost = snapshot_cogs
            .saturating_add(waste_cost)
            .saturating_add(stocktake_variance_cost);
        let variance_amount = actual_total_cost.saturating_sub(snapshot_cogs);
        let gross_profit_snapshot = sales_rev.saturating_sub(snapshot_cogs);
        let actual_gross_profit = sales_rev.saturating_sub(actual_total_cost);
        let snapshot_food_cost_percent = if sales_rev > 0 {
            round_pct_1dp((snapshot_cogs as f64 / sales_rev as f64) * 100.0)
        } else {
            0.0
        };
        let actual_food_cost_percent = if sales_rev > 0 {
            round_pct_1dp((actual_total_cost as f64 / sales_rev as f64) * 100.0)
        } else {
            0.0
        };

        Ok(RecipesCostAnalysisResponse {
            threshold_percent: HIGH_FOOD_COST_THRESHOLD_PERCENT,
            total_products: items.len(),
            products_with_recipe,
            high_cost_count,
            average_food_cost_percent,
            items,
            theoretical_vs_actual: TheoreticalVsActualSummary {
                total_sales_revenue: sales_rev,
                total_snapshot_cogs: snapshot_cogs,
                total_waste_cost: waste_cost,
                total_stocktake_variance_cost: stocktake_variance_cost,
                actual_total_cost,
                variance_amount,
                gross_profit_snapshot,
                actual_gross_profit,
                snapshot_food_cost_percent,
                actual_food_cost_percent,
            },
        })
    }
}

fn build_recipe_group(
    variant_id: Option<String>,
    variant_name: String,
    uses_fallback: bool,
    selling_price: i64,
    rows: &[RecipeLineRow],
) -> RecipeGroupView {
    let mut raw_cogs = 0.0f64;
    let lines: Vec<RecipeLineView> = rows
        .iter()
        .map(|r| {
            let line_raw = r.quantity_required * r.weighted_avg_cost;
            raw_cogs += line_raw;
            RecipeLineView {
                id: r.id.clone(),
                ingredient_id: r.ingredient_id.clone(),
                ingredient_sku: r.ingredient_sku.clone(),
                ingredient_name: r.ingredient_name.clone(),
                base_unit: r.base_unit.clone(),
                weighted_avg_cost: r.weighted_avg_cost,
                current_stock: r.current_stock,
                quantity_required: r.quantity_required,
                line_cost: line_raw.round() as i64,
                notes: r.notes.clone(),
            }
        })
        .collect();
    let estimated_cogs = raw_cogs.round() as i64;
    let (gross_profit, food_cost_percent, high_cost_warning) =
        compute_food_cost_metrics(estimated_cogs, selling_price);
    RecipeGroupView {
        variant_id,
        variant_name,
        uses_fallback,
        selling_price,
        estimated_cogs,
        gross_profit,
        food_cost_percent,
        high_cost_warning,
        lines,
    }
}

// ----------------------------------------------------------------------
// Transactional BOM Deduction & COGS Snapshot Helpers (called by orders.rs)
// ----------------------------------------------------------------------
pub(crate) async fn deduct_inventory_and_snapshot_cogs_sqlite(
    tx: &mut Transaction<'_, Sqlite>,
    order_id: &str,
    invoice_number: &str,
    actor_id: &str,
    now: DateTime<Utc>,
) -> AppResult<()> {
    let items: Vec<(String, Option<String>, Option<String>, i32, String)> = sqlx::query_as(
        "SELECT id, product_id, variant_id, quantity, product_name_snapshot
         FROM order_items WHERE order_id = ? ORDER BY created_at ASC, id ASC",
    )
    .bind(order_id)
    .fetch_all(&mut **tx)
    .await?;

    for (order_item_id, product_id_opt, variant_id_opt, quantity, product_name) in items {
        let Some(product_id) = product_id_opt else {
            continue;
        };

        // 1. Prefer variant-specific recipe
        let mut recipe_lines: Vec<(String, f64)> = if let Some(ref vid) = variant_id_opt {
            sqlx::query_as(
                "SELECT ingredient_id, quantity_required FROM recipes WHERE product_id = ? AND variant_id = ?",
            )
            .bind(&product_id)
            .bind(vid)
            .fetch_all(&mut **tx)
            .await?
        } else {
            Vec::new()
        };

        // 2. Fallback to product default recipe (variant_id IS NULL)
        if recipe_lines.is_empty() {
            recipe_lines = sqlx::query_as(
                "SELECT ingredient_id, quantity_required FROM recipes WHERE product_id = ? AND variant_id IS NULL",
            )
            .bind(&product_id)
            .fetch_all(&mut **tx)
            .await?;
        }

        if recipe_lines.is_empty() {
            // Keep unit_cost_snapshot = 0 for products without BOM
            continue;
        }

        let mut unit_cost_raw = 0.0f64;
        for (ing_id, qty_req) in recipe_lines {
            let (cur_stock, wac): (f64, f64) = sqlx::query_as(
                "SELECT current_stock, weighted_avg_cost FROM ingredients WHERE id = ?",
            )
            .bind(&ing_id)
            .fetch_one(&mut **tx)
            .await?;

            unit_cost_raw += qty_req * wac;
            let deduct_qty = round_qty_3dp(qty_req * f64::from(quantity));
            // Allow negative theoretical stock so POS sales are NEVER blocked
            let new_stock = round_qty_3dp(cur_stock - deduct_qty);
            let total_cost = (deduct_qty * wac).round() as i64;

            sqlx::query("UPDATE ingredients SET current_stock = ?, updated_at = ? WHERE id = ?")
                .bind(new_stock)
                .bind(now)
                .bind(&ing_id)
                .execute(&mut **tx)
                .await?;

            sqlx::query(
                "INSERT INTO inventory_transactions (
                    id, ingredient_id, tx_type, quantity_delta, stock_after,
                    unit_cost_at_tx, total_cost, reference_type, reference_id,
                    note, created_by, created_at
                ) VALUES (?, ?, 'sale_deduct', ?, ?, ?, ?, 'order', ?, ?, ?, ?)",
            )
            .bind(Uuid::new_v4().to_string())
            .bind(&ing_id)
            .bind(-deduct_qty)
            .bind(new_stock)
            .bind(wac)
            .bind(total_cost)
            .bind(order_id)
            .bind(format!("Trừ kho bán {} ({} x{})", invoice_number, product_name, quantity))
            .bind(actor_id)
            .bind(now)
            .execute(&mut **tx)
            .await?;
        }

        let unit_cost_snapshot = unit_cost_raw.round() as i64;
        sqlx::query("UPDATE order_items SET unit_cost_snapshot = ? WHERE id = ?")
            .bind(unit_cost_snapshot)
            .bind(&order_item_id)
            .execute(&mut **tx)
            .await?;
    }

    Ok(())
}

pub(crate) async fn deduct_inventory_and_snapshot_cogs_pg(
    tx: &mut Transaction<'_, Postgres>,
    order_id: &str,
    invoice_number: &str,
    actor_id: &str,
    now: DateTime<Utc>,
) -> AppResult<()> {
    // Caller must hold lock 71004 before row locks on ingredients/order_items
    let items: Vec<(String, Option<String>, Option<String>, i32, String)> = sqlx::query_as(
        "SELECT id, product_id, variant_id, quantity, product_name_snapshot
         FROM order_items WHERE order_id = $1 ORDER BY created_at ASC, id ASC",
    )
    .bind(order_id)
    .fetch_all(&mut **tx)
    .await?;

    for (order_item_id, product_id_opt, variant_id_opt, quantity, product_name) in items {
        let Some(product_id) = product_id_opt else {
            continue;
        };

        let mut recipe_lines: Vec<(String, f64)> = if let Some(ref vid) = variant_id_opt {
            sqlx::query_as(
                "SELECT ingredient_id, quantity_required FROM recipes WHERE product_id = $1 AND variant_id = $2",
            )
            .bind(&product_id)
            .bind(vid)
            .fetch_all(&mut **tx)
            .await?
        } else {
            Vec::new()
        };

        if recipe_lines.is_empty() {
            recipe_lines = sqlx::query_as(
                "SELECT ingredient_id, quantity_required FROM recipes WHERE product_id = $1 AND variant_id IS NULL",
            )
            .bind(&product_id)
            .fetch_all(&mut **tx)
            .await?;
        }

        if recipe_lines.is_empty() {
            continue;
        }

        let mut unit_cost_raw = 0.0f64;
        for (ing_id, qty_req) in recipe_lines {
            let (cur_stock, wac): (f64, f64) = sqlx::query_as(
                "SELECT current_stock, weighted_avg_cost FROM ingredients WHERE id = $1 FOR UPDATE",
            )
            .bind(&ing_id)
            .fetch_one(&mut **tx)
            .await?;

            unit_cost_raw += qty_req * wac;
            let deduct_qty = round_qty_3dp(qty_req * f64::from(quantity));
            let new_stock = round_qty_3dp(cur_stock - deduct_qty);
            let total_cost = (deduct_qty * wac).round() as i64;

            sqlx::query("UPDATE ingredients SET current_stock = $1, updated_at = $2 WHERE id = $3")
                .bind(new_stock)
                .bind(now)
                .bind(&ing_id)
                .execute(&mut **tx)
                .await?;

            sqlx::query(
                "INSERT INTO inventory_transactions (
                    id, ingredient_id, tx_type, quantity_delta, stock_after,
                    unit_cost_at_tx, total_cost, reference_type, reference_id,
                    note, created_by, created_at
                ) VALUES ($1, $2, 'sale_deduct', $3, $4, $5, $6, 'order', $7, $8, $9, $10)",
            )
            .bind(Uuid::new_v4().to_string())
            .bind(&ing_id)
            .bind(-deduct_qty)
            .bind(new_stock)
            .bind(wac)
            .bind(total_cost)
            .bind(order_id)
            .bind(format!("Trừ kho bán {} ({} x{})", invoice_number, product_name, quantity))
            .bind(actor_id)
            .bind(now)
            .execute(&mut **tx)
            .await?;
        }

        let unit_cost_snapshot = unit_cost_raw.round() as i64;
        sqlx::query("UPDATE order_items SET unit_cost_snapshot = $1 WHERE id = $2")
            .bind(unit_cost_snapshot)
            .bind(&order_item_id)
            .execute(&mut **tx)
            .await?;
    }

    Ok(())
}

pub(crate) async fn restore_inventory_for_order_sqlite(
    tx: &mut Transaction<'_, Sqlite>,
    order_id: &str,
    invoice_number: &str,
    reason: &str,
    actor_id: &str,
    now: DateTime<Utc>,
) -> AppResult<i64> {
    let deducted: Vec<(String, f64, f64, i64)> = sqlx::query_as(
        "SELECT ingredient_id, quantity_delta, unit_cost_at_tx, total_cost
         FROM inventory_transactions
         WHERE reference_type = 'order' AND reference_id = ? AND tx_type = 'sale_deduct'
         ORDER BY created_at ASC, id ASC",
    )
    .bind(order_id)
    .fetch_all(&mut **tx)
    .await?;

    let mut restored_count: i64 = 0;
    for (ing_id, qty_delta, unit_cost, total_cost) in deducted {
        let restore_qty = round_qty_3dp(-qty_delta);
        if restore_qty <= 0.0 {
            continue;
        }
        let cur_stock: f64 = sqlx::query_scalar("SELECT current_stock FROM ingredients WHERE id = ?")
            .bind(&ing_id)
            .fetch_one(&mut **tx)
            .await?;
        let new_stock = round_qty_3dp(cur_stock + restore_qty);

        sqlx::query("UPDATE ingredients SET current_stock = ?, updated_at = ? WHERE id = ?")
            .bind(new_stock)
            .bind(now)
            .bind(&ing_id)
            .execute(&mut **tx)
            .await?;

        sqlx::query(
            "INSERT INTO inventory_transactions (
                id, ingredient_id, tx_type, quantity_delta, stock_after,
                unit_cost_at_tx, total_cost, reference_type, reference_id,
                note, created_by, created_at
            ) VALUES (?, ?, 'refund_restore', ?, ?, ?, ?, 'order', ?, ?, ?, ?)",
        )
        .bind(Uuid::new_v4().to_string())
        .bind(&ing_id)
        .bind(restore_qty)
        .bind(new_stock)
        .bind(unit_cost)
        .bind(total_cost)
        .bind(order_id)
        .bind(format!("Hoàn kho hóa đơn {}: {}", invoice_number, reason))
        .bind(actor_id)
        .bind(now)
        .execute(&mut **tx)
        .await?;
        restored_count += 1;
    }
    Ok(restored_count)
}

pub(crate) async fn restore_inventory_for_order_pg(
    tx: &mut Transaction<'_, Postgres>,
    order_id: &str,
    invoice_number: &str,
    reason: &str,
    actor_id: &str,
    now: DateTime<Utc>,
) -> AppResult<i64> {
    let deducted: Vec<(String, f64, f64, i64)> = sqlx::query_as(
        "SELECT ingredient_id, quantity_delta, unit_cost_at_tx, total_cost
         FROM inventory_transactions
         WHERE reference_type = 'order' AND reference_id = $1 AND tx_type = 'sale_deduct'
         ORDER BY created_at ASC, id ASC",
    )
    .bind(order_id)
    .fetch_all(&mut **tx)
    .await?;

    let mut restored_count: i64 = 0;
    for (ing_id, qty_delta, unit_cost, total_cost) in deducted {
        let restore_qty = round_qty_3dp(-qty_delta);
        if restore_qty <= 0.0 {
            continue;
        }
        let cur_stock: f64 =
            sqlx::query_scalar("SELECT current_stock FROM ingredients WHERE id = $1 FOR UPDATE")
                .bind(&ing_id)
                .fetch_one(&mut **tx)
                .await?;
        let new_stock = round_qty_3dp(cur_stock + restore_qty);

        sqlx::query("UPDATE ingredients SET current_stock = $1, updated_at = $2 WHERE id = $3")
            .bind(new_stock)
            .bind(now)
            .bind(&ing_id)
            .execute(&mut **tx)
            .await?;

        sqlx::query(
            "INSERT INTO inventory_transactions (
                id, ingredient_id, tx_type, quantity_delta, stock_after,
                unit_cost_at_tx, total_cost, reference_type, reference_id,
                note, created_by, created_at
            ) VALUES ($1, $2, 'refund_restore', $3, $4, $5, $6, 'order', $7, $8, $9, $10)",
        )
        .bind(Uuid::new_v4().to_string())
        .bind(&ing_id)
        .bind(restore_qty)
        .bind(new_stock)
        .bind(unit_cost)
        .bind(total_cost)
        .bind(order_id)
        .bind(format!("Hoàn kho hóa đơn {}: {}", invoice_number, reason))
        .bind(actor_id)
        .bind(now)
        .execute(&mut **tx)
        .await?;
        restored_count += 1;
    }
    Ok(restored_count)
}
