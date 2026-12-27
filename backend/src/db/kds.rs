use std::collections::HashMap;

use chrono::Utc;
use sqlx::{Postgres, QueryBuilder, Sqlite};

use crate::{
    db::{DbPool, time},
    error::{AppError, AppResult},
    models::{
        KdsOrderCard, KdsOrderHeaderRow, KdsOrderItem, KdsOrderItemRow, OrderItemModifier,
        UserRole, derive_overall_kitchen_status, validate_kitchen_status,
    },
};

impl DbPool {
    pub async fn list_kds_queue(
        &self,
        status_filter: Option<&str>,
        default_timezone: &str,
    ) -> AppResult<Vec<KdsOrderCard>> {
        let mode = status_filter
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_lowercase)
            .unwrap_or_else(|| "active".to_string());

        if mode != "active" && mode != "completed" {
            return Err(AppError::BadRequest(
                "Bộ lọc hàng đợi KDS không hợp lệ. Chỉ chấp nhận: active, completed.".to_string(),
            ));
        }

        let settings = self.get_store_settings(default_timezone).await?;
        let today = time::local_today(&settings.timezone);
        let (today_start, today_end) = time::local_date_bounds_utc(today, &settings.timezone);
        let now = Utc::now();

        let (headers, items, modifiers) = match self {
            Self::Sqlite(pool) => {
                let headers = sqlx::query_as::<_, KdsOrderHeaderRow>(
                    "SELECT o.id, o.invoice_number, o.channel, o.delivery_source, o.table_id,
                            t.name AS table_name, z.name AS zone_name, o.status, o.notes,
                            o.created_at, o.updated_at
                     FROM orders o
                     LEFT JOIN cafe_tables t ON t.id = o.table_id
                     LEFT JOIN zones z ON z.id = t.zone_id
                     WHERE o.status IN ('open', 'paid')
                       AND (o.status = 'open' OR (o.created_at >= ? AND o.created_at < ?) OR (o.paid_at IS NOT NULL AND o.paid_at >= ? AND o.paid_at < ?))
                       AND EXISTS (SELECT 1 FROM order_items oi WHERE oi.order_id = o.id)
                     ORDER BY o.created_at ASC, o.invoice_number ASC",
                )
                .bind(today_start)
                .bind(today_end)
                .bind(today_start)
                .bind(today_end)
                .fetch_all(pool)
                .await?;

                if headers.is_empty() {
                    return Ok(Vec::new());
                }

                let order_ids: Vec<String> = headers.iter().map(|h| h.id.clone()).collect();
                let mut iqb: QueryBuilder<Sqlite> = QueryBuilder::new(
                    "SELECT id, order_id, product_id, product_name_snapshot, variant_name_snapshot,
                            quantity, notes, kitchen_status, kitchen_updated_at, created_at
                     FROM order_items WHERE order_id IN (",
                );
                let mut sep = iqb.separated(", ");
                for oid in &order_ids {
                    sep.push_bind(oid);
                }
                sep.push_unseparated(") ORDER BY created_at ASC, id ASC");
                let items = iqb.build_query_as::<KdsOrderItemRow>().fetch_all(pool).await?;

                let item_ids: Vec<String> = items.iter().map(|i| i.id.clone()).collect();
                let modifiers = if item_ids.is_empty() {
                    Vec::new()
                } else {
                    let mut mqb: QueryBuilder<Sqlite> = QueryBuilder::new(
                        "SELECT id, order_item_id, modifier_option_id, group_name_snapshot,
                                option_name_snapshot, price_adjustment
                         FROM order_item_modifiers WHERE order_item_id IN (",
                    );
                    let mut msep = mqb.separated(", ");
                    for iid in &item_ids {
                        msep.push_bind(iid);
                    }
                    msep.push_unseparated(") ORDER BY group_name_snapshot ASC, option_name_snapshot ASC");
                    mqb.build_query_as::<OrderItemModifier>().fetch_all(pool).await?
                };

                (headers, items, modifiers)
            }
            Self::Postgres(pool) => {
                let headers = sqlx::query_as::<_, KdsOrderHeaderRow>(
                    "SELECT o.id, o.invoice_number, o.channel, o.delivery_source, o.table_id,
                            t.name AS table_name, z.name AS zone_name, o.status, o.notes,
                            o.created_at, o.updated_at
                     FROM orders o
                     LEFT JOIN cafe_tables t ON t.id = o.table_id
                     LEFT JOIN zones z ON z.id = t.zone_id
                     WHERE o.status IN ('open', 'paid')
                       AND (o.status = 'open' OR (o.created_at >= $1 AND o.created_at < $2) OR (o.paid_at IS NOT NULL AND o.paid_at >= $3 AND o.paid_at < $4))
                       AND EXISTS (SELECT 1 FROM order_items oi WHERE oi.order_id = o.id)
                     ORDER BY o.created_at ASC, o.invoice_number ASC",
                )
                .bind(today_start)
                .bind(today_end)
                .bind(today_start)
                .bind(today_end)
                .fetch_all(pool)
                .await?;

                if headers.is_empty() {
                    return Ok(Vec::new());
                }

                let order_ids: Vec<String> = headers.iter().map(|h| h.id.clone()).collect();
                let mut iqb: QueryBuilder<Postgres> = QueryBuilder::new(
                    "SELECT id, order_id, product_id, product_name_snapshot, variant_name_snapshot,
                            quantity, notes, kitchen_status, kitchen_updated_at, created_at
                     FROM order_items WHERE order_id IN (",
                );
                let mut sep = iqb.separated(", ");
                for oid in &order_ids {
                    sep.push_bind(oid);
                }
                sep.push_unseparated(") ORDER BY created_at ASC, id ASC");
                let items = iqb.build_query_as::<KdsOrderItemRow>().fetch_all(pool).await?;

                let item_ids: Vec<String> = items.iter().map(|i| i.id.clone()).collect();
                let modifiers = if item_ids.is_empty() {
                    Vec::new()
                } else {
                    let mut mqb: QueryBuilder<Postgres> = QueryBuilder::new(
                        "SELECT id, order_item_id, modifier_option_id, group_name_snapshot,
                                option_name_snapshot, price_adjustment
                         FROM order_item_modifiers WHERE order_item_id IN (",
                    );
                    let mut msep = mqb.separated(", ");
                    for iid in &item_ids {
                        msep.push_bind(iid);
                    }
                    msep.push_unseparated(") ORDER BY group_name_snapshot ASC, option_name_snapshot ASC");
                    mqb.build_query_as::<OrderItemModifier>().fetch_all(pool).await?
                };

                (headers, items, modifiers)
            }
        };

        let mut mod_map: HashMap<String, Vec<OrderItemModifier>> = HashMap::new();
        for m in modifiers {
            mod_map.entry(m.order_item_id.clone()).or_default().push(m);
        }

        let mut item_map: HashMap<String, Vec<KdsOrderItem>> = HashMap::new();
        for item in items {
            let entry = KdsOrderItem {
                modifiers: mod_map.remove(&item.id).unwrap_or_default(),
                id: item.id,
                order_id: item.order_id.clone(),
                product_id: item.product_id,
                product_name_snapshot: item.product_name_snapshot,
                variant_name_snapshot: item.variant_name_snapshot,
                quantity: item.quantity,
                notes: item.notes,
                kitchen_status: item.kitchen_status,
                kitchen_updated_at: item.kitchen_updated_at,
                created_at: item.created_at,
            };
            item_map.entry(item.order_id).or_default().push(entry);
        }

        let mut cards = Vec::new();
        for h in headers {
            let order_items = item_map.remove(&h.id).unwrap_or_default();
            if order_items.is_empty() {
                continue;
            }
            let statuses: Vec<&str> = order_items
                .iter()
                .map(|i| i.kitchen_status.as_str())
                .collect();
            let overall_status = derive_overall_kitchen_status(&statuses);
            let all_served = overall_status == "served";

            if mode == "active" && all_served {
                continue;
            }
            if mode == "completed" && !all_served {
                continue;
            }

            let elapsed_seconds = (now - h.created_at).num_seconds().max(0);
            cards.push(KdsOrderCard {
                id: h.id,
                invoice_number: h.invoice_number,
                channel: h.channel,
                delivery_source: h.delivery_source,
                table_id: h.table_id,
                table_name: h.table_name,
                zone_name: h.zone_name,
                status: h.status,
                overall_status,
                notes: h.notes,
                elapsed_seconds,
                items: order_items,
                created_at: h.created_at,
                updated_at: h.updated_at,
            });
        }

        if mode == "completed" {
            cards.sort_by(|a, b| {
                b.updated_at
                    .cmp(&a.updated_at)
                    .then_with(|| b.invoice_number.cmp(&a.invoice_number))
            });
        }

        Ok(cards)
    }

    pub async fn get_kds_order_card(&self, order_id: &str) -> AppResult<KdsOrderCard> {
        let now = Utc::now();
        let (header, items, modifiers) = match self {
            Self::Sqlite(pool) => {
                let header = sqlx::query_as::<_, KdsOrderHeaderRow>(
                    "SELECT o.id, o.invoice_number, o.channel, o.delivery_source, o.table_id,
                            t.name AS table_name, z.name AS zone_name, o.status, o.notes,
                            o.created_at, o.updated_at
                     FROM orders o
                     LEFT JOIN cafe_tables t ON t.id = o.table_id
                     LEFT JOIN zones z ON z.id = t.zone_id
                     WHERE o.id = ?",
                )
                .bind(order_id)
                .fetch_optional(pool)
                .await?
                .ok_or(AppError::NotFound)?;

                let items = sqlx::query_as::<_, KdsOrderItemRow>(
                    "SELECT id, order_id, product_id, product_name_snapshot, variant_name_snapshot,
                            quantity, notes, kitchen_status, kitchen_updated_at, created_at
                     FROM order_items WHERE order_id = ? ORDER BY created_at ASC, id ASC",
                )
                .bind(order_id)
                .fetch_all(pool)
                .await?;

                let modifiers = sqlx::query_as::<_, OrderItemModifier>(
                    "SELECT m.id, m.order_item_id, m.modifier_option_id, m.group_name_snapshot,
                            m.option_name_snapshot, m.price_adjustment
                     FROM order_item_modifiers m
                     INNER JOIN order_items oi ON oi.id = m.order_item_id
                     WHERE oi.order_id = ?
                     ORDER BY m.group_name_snapshot ASC, m.option_name_snapshot ASC",
                )
                .bind(order_id)
                .fetch_all(pool)
                .await?;

                (header, items, modifiers)
            }
            Self::Postgres(pool) => {
                let header = sqlx::query_as::<_, KdsOrderHeaderRow>(
                    "SELECT o.id, o.invoice_number, o.channel, o.delivery_source, o.table_id,
                            t.name AS table_name, z.name AS zone_name, o.status, o.notes,
                            o.created_at, o.updated_at
                     FROM orders o
                     LEFT JOIN cafe_tables t ON t.id = o.table_id
                     LEFT JOIN zones z ON z.id = t.zone_id
                     WHERE o.id = $1",
                )
                .bind(order_id)
                .fetch_optional(pool)
                .await?
                .ok_or(AppError::NotFound)?;

                let items = sqlx::query_as::<_, KdsOrderItemRow>(
                    "SELECT id, order_id, product_id, product_name_snapshot, variant_name_snapshot,
                            quantity, notes, kitchen_status, kitchen_updated_at, created_at
                     FROM order_items WHERE order_id = $1 ORDER BY created_at ASC, id ASC",
                )
                .bind(order_id)
                .fetch_all(pool)
                .await?;

                let modifiers = sqlx::query_as::<_, OrderItemModifier>(
                    "SELECT m.id, m.order_item_id, m.modifier_option_id, m.group_name_snapshot,
                            m.option_name_snapshot, m.price_adjustment
                     FROM order_item_modifiers m
                     INNER JOIN order_items oi ON oi.id = m.order_item_id
                     WHERE oi.order_id = $1
                     ORDER BY m.group_name_snapshot ASC, m.option_name_snapshot ASC",
                )
                .bind(order_id)
                .fetch_all(pool)
                .await?;

                (header, items, modifiers)
            }
        };

        let mut mod_map: HashMap<String, Vec<OrderItemModifier>> = HashMap::new();
        for m in modifiers {
            mod_map.entry(m.order_item_id.clone()).or_default().push(m);
        }

        let kds_items: Vec<KdsOrderItem> = items
            .into_iter()
            .map(|item| KdsOrderItem {
                modifiers: mod_map.remove(&item.id).unwrap_or_default(),
                id: item.id,
                order_id: item.order_id,
                product_id: item.product_id,
                product_name_snapshot: item.product_name_snapshot,
                variant_name_snapshot: item.variant_name_snapshot,
                quantity: item.quantity,
                notes: item.notes,
                kitchen_status: item.kitchen_status,
                kitchen_updated_at: item.kitchen_updated_at,
                created_at: item.created_at,
            })
            .collect();

        let statuses: Vec<&str> = kds_items.iter().map(|i| i.kitchen_status.as_str()).collect();
        let overall_status = derive_overall_kitchen_status(&statuses);
        let elapsed_seconds = (now - header.created_at).num_seconds().max(0);

        Ok(KdsOrderCard {
            id: header.id,
            invoice_number: header.invoice_number,
            channel: header.channel,
            delivery_source: header.delivery_source,
            table_id: header.table_id,
            table_name: header.table_name,
            zone_name: header.zone_name,
            status: header.status,
            overall_status,
            notes: header.notes,
            elapsed_seconds,
            items: kds_items,
            created_at: header.created_at,
            updated_at: header.updated_at,
        })
    }

    pub async fn update_kds_item_status(
        &self,
        item_id: &str,
        next_status_raw: &str,
        actor_role: UserRole,
    ) -> AppResult<(KdsOrderCard, String, String)> {
        let next_status = validate_kitchen_status(next_status_raw)?;
        if actor_role == UserRole::Cashier && next_status != "served" {
            return Err(AppError::Forbidden(
                "Thu ngân chỉ được đánh dấu món từ Sẵn sàng sang Đã giao.".to_string(),
            ));
        }

        let now = Utc::now();
        let (order_id, prev_status): (String, String) = match self {
            Self::Sqlite(pool) => {
                let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
                let row: (String, String, String) = sqlx::query_as(
                    "SELECT oi.order_id, oi.kitchen_status, o.status
                     FROM order_items oi
                     INNER JOIN orders o ON o.id = oi.order_id
                     WHERE oi.id = ?",
                )
                .bind(item_id)
                .fetch_optional(&mut *tx)
                .await?
                .ok_or(AppError::NotFound)?;

                let (order_id, cur_kds, order_status) = row;
                if order_status == "cancelled" || order_status == "refunded" {
                    return Err(AppError::BadRequest(
                        "Không thể cập nhật pha chế cho đơn hàng đã hủy hoặc đã hoàn tiền."
                            .to_string(),
                    ));
                }
                if actor_role == UserRole::Cashier && cur_kds != "ready" {
                    return Err(AppError::BadRequest(
                        "Thu ngân chỉ được đánh dấu Đã giao cho món đang ở trạng thái Sẵn sàng."
                            .to_string(),
                    ));
                }

                sqlx::query(
                    "UPDATE order_items SET kitchen_status = ?, kitchen_updated_at = ? WHERE id = ?",
                )
                .bind(&next_status)
                .bind(now)
                .bind(item_id)
                .execute(&mut *tx)
                .await?;

                sqlx::query("UPDATE orders SET updated_at = ? WHERE id = ?")
                    .bind(now)
                    .bind(&order_id)
                    .execute(&mut *tx)
                    .await?;

                tx.commit().await?;
                (order_id, cur_kds)
            }
            Self::Postgres(pool) => {
                let mut tx = pool.begin().await?;
                let row: (String, String, String) = sqlx::query_as(
                    "SELECT oi.order_id, oi.kitchen_status, o.status
                     FROM order_items oi
                     INNER JOIN orders o ON o.id = oi.order_id
                     WHERE oi.id = $1 FOR UPDATE OF oi",
                )
                .bind(item_id)
                .fetch_optional(&mut *tx)
                .await?
                .ok_or(AppError::NotFound)?;

                let (order_id, cur_kds, order_status) = row;
                if order_status == "cancelled" || order_status == "refunded" {
                    return Err(AppError::BadRequest(
                        "Không thể cập nhật pha chế cho đơn hàng đã hủy hoặc đã hoàn tiền."
                            .to_string(),
                    ));
                }
                if actor_role == UserRole::Cashier && cur_kds != "ready" {
                    return Err(AppError::BadRequest(
                        "Thu ngân chỉ được đánh dấu Đã giao cho món đang ở trạng thái Sẵn sàng."
                            .to_string(),
                    ));
                }

                sqlx::query(
                    "UPDATE order_items SET kitchen_status = $1, kitchen_updated_at = $2 WHERE id = $3",
                )
                .bind(&next_status)
                .bind(now)
                .bind(item_id)
                .execute(&mut *tx)
                .await?;

                sqlx::query("UPDATE orders SET updated_at = $1 WHERE id = $2")
                    .bind(now)
                    .bind(&order_id)
                    .execute(&mut *tx)
                    .await?;

                tx.commit().await?;
                (order_id, cur_kds)
            }
        };

        let card = self.get_kds_order_card(&order_id).await?;
        Ok((card, prev_status, next_status))
    }

    pub async fn update_kds_order_status(
        &self,
        order_id: &str,
        next_status_raw: &str,
        actor_role: UserRole,
    ) -> AppResult<(KdsOrderCard, String, i64)> {
        let next_status = validate_kitchen_status(next_status_raw)?;
        if actor_role == UserRole::Cashier && next_status != "served" {
            return Err(AppError::Forbidden(
                "Thu ngân chỉ được đánh dấu cả đơn từ Sẵn sàng sang Đã giao.".to_string(),
            ));
        }

        let now = Utc::now();
        let updated_count: i64 = match self {
            Self::Sqlite(pool) => {
                let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
                let order_status: String =
                    sqlx::query_scalar("SELECT status FROM orders WHERE id = ?")
                        .bind(order_id)
                        .fetch_optional(&mut *tx)
                        .await?
                        .ok_or(AppError::NotFound)?;

                if order_status == "cancelled" || order_status == "refunded" {
                    return Err(AppError::BadRequest(
                        "Không thể cập nhật pha chế cho đơn hàng đã hủy hoặc đã hoàn tiền."
                            .to_string(),
                    ));
                }

                let cur_statuses: Vec<String> = sqlx::query_scalar(
                    "SELECT kitchen_status FROM order_items WHERE order_id = ?",
                )
                .bind(order_id)
                .fetch_all(&mut *tx)
                .await?;

                if cur_statuses.is_empty() {
                    return Err(AppError::BadRequest(
                        "Đơn hàng này chưa có món để pha chế.".to_string(),
                    ));
                }

                if actor_role == UserRole::Cashier
                    && cur_statuses
                        .iter()
                        .any(|s| s != "ready" && s != "served")
                {
                    return Err(AppError::BadRequest(
                        "Chỉ được đánh dấu Đã giao cả đơn khi tất cả món đã ở trạng thái Sẵn sàng."
                            .to_string(),
                    ));
                }

                let affected = match next_status.as_str() {
                    "pending" => {
                        sqlx::query(
                            "UPDATE order_items SET kitchen_status = 'pending', kitchen_updated_at = ?
                             WHERE order_id = ?",
                        )
                        .bind(now)
                        .bind(order_id)
                        .execute(&mut *tx)
                        .await?
                        .rows_affected()
                    }
                    "preparing" => {
                        sqlx::query(
                            "UPDATE order_items SET kitchen_status = 'preparing', kitchen_updated_at = ?
                             WHERE order_id = ? AND kitchen_status = 'pending'",
                        )
                        .bind(now)
                        .bind(order_id)
                        .execute(&mut *tx)
                        .await?
                        .rows_affected()
                    }
                    "ready" => {
                        sqlx::query(
                            "UPDATE order_items SET kitchen_status = 'ready', kitchen_updated_at = ?
                             WHERE order_id = ? AND kitchen_status IN ('pending', 'preparing')",
                        )
                        .bind(now)
                        .bind(order_id)
                        .execute(&mut *tx)
                        .await?
                        .rows_affected()
                    }
                    _ => {
                        sqlx::query(
                            "UPDATE order_items SET kitchen_status = 'served', kitchen_updated_at = ?
                             WHERE order_id = ? AND kitchen_status <> 'served'",
                        )
                        .bind(now)
                        .bind(order_id)
                        .execute(&mut *tx)
                        .await?
                        .rows_affected()
                    }
                };

                sqlx::query("UPDATE orders SET updated_at = ? WHERE id = ?")
                    .bind(now)
                    .bind(order_id)
                    .execute(&mut *tx)
                    .await?;

                tx.commit().await?;
                affected as i64
            }
            Self::Postgres(pool) => {
                let mut tx = pool.begin().await?;
                let order_status: String =
                    sqlx::query_scalar("SELECT status FROM orders WHERE id = $1 FOR UPDATE")
                        .bind(order_id)
                        .fetch_optional(&mut *tx)
                        .await?
                        .ok_or(AppError::NotFound)?;

                if order_status == "cancelled" || order_status == "refunded" {
                    return Err(AppError::BadRequest(
                        "Không thể cập nhật pha chế cho đơn hàng đã hủy hoặc đã hoàn tiền."
                            .to_string(),
                    ));
                }

                let cur_statuses: Vec<String> = sqlx::query_scalar(
                    "SELECT kitchen_status FROM order_items WHERE order_id = $1 FOR UPDATE",
                )
                .bind(order_id)
                .fetch_all(&mut *tx)
                .await?;

                if cur_statuses.is_empty() {
                    return Err(AppError::BadRequest(
                        "Đơn hàng này chưa có món để pha chế.".to_string(),
                    ));
                }

                if actor_role == UserRole::Cashier
                    && cur_statuses
                        .iter()
                        .any(|s| s != "ready" && s != "served")
                {
                    return Err(AppError::BadRequest(
                        "Chỉ được đánh dấu Đã giao cả đơn khi tất cả món đã ở trạng thái Sẵn sàng."
                            .to_string(),
                    ));
                }

                let affected = match next_status.as_str() {
                    "pending" => {
                        sqlx::query(
                            "UPDATE order_items SET kitchen_status = 'pending', kitchen_updated_at = $1
                             WHERE order_id = $2",
                        )
                        .bind(now)
                        .bind(order_id)
                        .execute(&mut *tx)
                        .await?
                        .rows_affected()
                    }
                    "preparing" => {
                        sqlx::query(
                            "UPDATE order_items SET kitchen_status = 'preparing', kitchen_updated_at = $1
                             WHERE order_id = $2 AND kitchen_status = 'pending'",
                        )
                        .bind(now)
                        .bind(order_id)
                        .execute(&mut *tx)
                        .await?
                        .rows_affected()
                    }
                    "ready" => {
                        sqlx::query(
                            "UPDATE order_items SET kitchen_status = 'ready', kitchen_updated_at = $1
                             WHERE order_id = $2 AND kitchen_status IN ('pending', 'preparing')",
                        )
                        .bind(now)
                        .bind(order_id)
                        .execute(&mut *tx)
                        .await?
                        .rows_affected()
                    }
                    _ => {
                        sqlx::query(
                            "UPDATE order_items SET kitchen_status = 'served', kitchen_updated_at = $1
                             WHERE order_id = $2 AND kitchen_status <> 'served'",
                        )
                        .bind(now)
                        .bind(order_id)
                        .execute(&mut *tx)
                        .await?
                        .rows_affected()
                    }
                };

                sqlx::query("UPDATE orders SET updated_at = $1 WHERE id = $2")
                    .bind(now)
                    .bind(order_id)
                    .execute(&mut *tx)
                    .await?;

                tx.commit().await?;
                affected as i64
            }
        };

        let card = self.get_kds_order_card(order_id).await?;
        Ok((card, next_status, updated_count))
    }
}
