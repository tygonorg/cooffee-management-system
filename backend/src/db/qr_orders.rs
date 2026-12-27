use chrono::Utc;
use sqlx::{Postgres, Sqlite, Transaction};
use uuid::Uuid;

use crate::{
    db::{
        DbPool,
        orders::{
            insert_prepared_items_pg, insert_prepared_items_sqlite, next_invoice_number_pg,
            next_invoice_number_sqlite, recompute_order_totals_pg, recompute_order_totals_sqlite,
        },
        time,
    },
    error::{AppError, AppResult},
    models::{
        ApproveQrOrderResponse, OrderItemInput, PublicCategoryInfo, PublicModifierGroupInfo,
        PublicModifierOptionInfo, PublicProductInfo, PublicQrMenuResponse,
        PublicQrOrderStatusResponse, PublicStoreInfo, PublicTableInfo, PublicVariantInfo,
        QrOrderItemSnapshot, QrOrderModifierSnapshot, QrOrderRequestRow, QrOrderRequestView,
        SubmitPublicQrOrderRequest, validate_qr_request_status,
    },
};

#[derive(sqlx::FromRow)]
struct PublicTableLookupRow {
    id: String,
    name: String,
    zone_name: String,
    capacity: i32,
}

impl DbPool {
    async fn find_active_table_by_qr_token(&self, qr_token: &str) -> AppResult<PublicTableLookupRow> {
        let token = qr_token.trim();
        if token.is_empty() || token.len() > 128 {
            return Err(AppError::NotFound);
        }
        let row = match self {
            Self::Sqlite(pool) => {
                sqlx::query_as::<_, PublicTableLookupRow>(
                    "SELECT t.id, t.name, z.name AS zone_name, t.capacity
                     FROM cafe_tables t
                     INNER JOIN zones z ON z.id = t.zone_id
                     WHERE t.qr_token = ? AND t.is_active = 1 AND z.is_active = 1",
                )
                .bind(token)
                .fetch_optional(pool)
                .await?
            }
            Self::Postgres(pool) => {
                sqlx::query_as::<_, PublicTableLookupRow>(
                    "SELECT t.id, t.name, z.name AS zone_name, t.capacity
                     FROM cafe_tables t
                     INNER JOIN zones z ON z.id = t.zone_id
                     WHERE t.qr_token = $1 AND t.is_active = TRUE AND z.is_active = TRUE",
                )
                .bind(token)
                .fetch_optional(pool)
                .await?
            }
        };
        row.ok_or(AppError::NotFound)
    }

    pub async fn get_public_qr_menu(
        &self,
        qr_token: &str,
        default_timezone: &str,
    ) -> AppResult<PublicQrMenuResponse> {
        let table = self.find_active_table_by_qr_token(qr_token).await?;
        let settings = self.get_store_settings(default_timezone).await?;
        let menu = self.get_pos_menu().await?;

        let categories = menu
            .categories
            .into_iter()
            .filter(|c| c.is_active)
            .map(|c| PublicCategoryInfo {
                id: c.id,
                name: c.name,
                description: c.description,
                sort_order: c.sort_order,
            })
            .collect();

        // Strictly only 'available' products and public fields (no cost, stock, recipes, or internal info).
        let products = menu
            .products
            .into_iter()
            .filter(|p| p.status == "available")
            .map(|p| PublicProductInfo {
                id: p.id,
                category_id: p.category_id,
                category_name: p.category_name,
                name: p.name,
                description: p.description,
                base_price: p.base_price,
                image_url: p.image_url,
                sort_order: p.sort_order,
                variants: p
                    .variants
                    .into_iter()
                    .map(|v| PublicVariantInfo {
                        id: v.id,
                        name: v.name,
                        price_adjustment: v.price_adjustment,
                        is_default: v.is_default,
                        sort_order: v.sort_order,
                    })
                    .collect(),
                modifier_group_ids: p.modifier_group_ids,
            })
            .collect();

        let modifier_groups = menu
            .modifier_groups
            .into_iter()
            .map(|g| PublicModifierGroupInfo {
                id: g.id,
                name: g.name,
                selection_type: g.selection_type,
                is_required: g.is_required,
                sort_order: g.sort_order,
                options: g
                    .options
                    .into_iter()
                    .filter(|o| o.is_available)
                    .map(|o| PublicModifierOptionInfo {
                        id: o.id,
                        name: o.name,
                        price_adjustment: o.price_adjustment,
                        sort_order: o.sort_order,
                    })
                    .collect(),
            })
            .collect();

        Ok(PublicQrMenuResponse {
            store: PublicStoreInfo {
                store_name: settings.store_name,
                address: settings.address,
                phone: settings.phone,
            },
            table: PublicTableInfo {
                id: table.id,
                name: table.name,
                zone_name: table.zone_name,
                capacity: table.capacity,
            },
            categories,
            products,
            modifier_groups,
        })
    }

    pub async fn submit_public_qr_order(
        &self,
        qr_token: &str,
        req: SubmitPublicQrOrderRequest,
        default_timezone: &str,
    ) -> AppResult<QrOrderRequestView> {
        let table = self.find_active_table_by_qr_token(qr_token).await?;
        if req.items.is_empty() {
            return Err(AppError::BadRequest(
                "Vui lòng chọn ít nhất một món trước khi gửi yêu cầu gọi món.".to_string(),
            ));
        }
        if req.items.len() > 50 {
            return Err(AppError::BadRequest(
                "Mỗi lần gọi món QR chỉ hỗ trợ tối đa 50 dòng món.".to_string(),
            ));
        }
        for item in &req.items {
            if item.quantity <= 0 || item.quantity > 99 {
                return Err(AppError::BadRequest(
                    "Số lượng mỗi món phải từ 1 đến 99.".to_string(),
                ));
            }
        }

        let customer_name = req.customer_name.trim().to_string();
        let customer_phone = req.customer_phone.trim().to_string();
        let notes = req.notes.trim().to_string();
        if customer_name.chars().count() > 100 {
            return Err(AppError::BadRequest(
                "Tên khách hàng tối đa 100 ký tự.".to_string(),
            ));
        }
        if customer_phone.chars().count() > 30 {
            return Err(AppError::BadRequest(
                "Số điện thoại tối đa 30 ký tự.".to_string(),
            ));
        }
        if notes.chars().count() > 500 {
            return Err(AppError::BadRequest(
                "Ghi chú tối đa 500 ký tự.".to_string(),
            ));
        }

        // Server-side price calculation & full availability/modifier validation (ignores any client prices).
        let prepared = self.prepare_order_items(&req.items).await?;
        let snapshots: Vec<QrOrderItemSnapshot> = prepared
            .iter()
            .map(|p| QrOrderItemSnapshot {
                product_id: p.product_id.clone(),
                variant_id: p.variant_id.clone(),
                product_name: p.product_name_snapshot.clone(),
                variant_name: p.variant_name_snapshot.clone(),
                modifier_option_ids: p
                    .modifiers
                    .iter()
                    .map(|m| m.modifier_option_id.clone())
                    .collect(),
                modifiers: p
                    .modifiers
                    .iter()
                    .map(|m| QrOrderModifierSnapshot {
                        modifier_option_id: m.modifier_option_id.clone(),
                        group_name: m.group_name_snapshot.clone(),
                        option_name: m.option_name_snapshot.clone(),
                        price_adjustment: m.price_adjustment,
                    })
                    .collect(),
                unit_price: p.unit_price,
                quantity: p.quantity,
                line_total: p.line_total,
                notes: p.notes.clone(),
            })
            .collect();
        let estimated_total: i64 = snapshots.iter().map(|i| i.line_total).sum();
        let items_json = serde_json::to_string(&snapshots)
            .map_err(|e| AppError::Internal(format!("Lỗi mã hóa danh sách món QR: {}", e)))?;

        let settings = self.get_store_settings(default_timezone).await?;
        let now = Utc::now();
        let prefix = time::format_qr_request_date_prefix(now, &settings.timezone);
        let id = Uuid::new_v4().to_string();

        let request_code = match self {
            Self::Sqlite(pool) => {
                let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
                let code = next_qr_request_code_sqlite(&mut tx, &prefix).await?;
                sqlx::query(
                    "INSERT INTO qr_order_requests (
                        id, request_code, table_id, customer_name, customer_phone, notes,
                        status, items_json, estimated_total, reject_reason, created_at
                    ) VALUES (?, ?, ?, ?, ?, ?, 'pending', ?, ?, '', ?)",
                )
                .bind(&id)
                .bind(&code)
                .bind(&table.id)
                .bind(&customer_name)
                .bind(&customer_phone)
                .bind(&notes)
                .bind(&items_json)
                .bind(estimated_total)
                .bind(now)
                .execute(&mut *tx)
                .await?;
                tx.commit().await?;
                code
            }
            Self::Postgres(pool) => {
                let mut tx = pool.begin().await?;
                let code = next_qr_request_code_pg(&mut tx, &prefix).await?;
                sqlx::query(
                    "INSERT INTO qr_order_requests (
                        id, request_code, table_id, customer_name, customer_phone, notes,
                        status, items_json, estimated_total, reject_reason, created_at
                    ) VALUES ($1, $2, $3, $4, $5, $6, 'pending', $7, $8, '', $9)",
                )
                .bind(&id)
                .bind(&code)
                .bind(&table.id)
                .bind(&customer_name)
                .bind(&customer_phone)
                .bind(&notes)
                .bind(&items_json)
                .bind(estimated_total)
                .bind(now)
                .execute(&mut *tx)
                .await?;
                tx.commit().await?;
                code
            }
        };

        Ok(QrOrderRequestView {
            id,
            request_code,
            table_id: table.id,
            table_name: table.name,
            zone_name: table.zone_name,
            customer_name,
            customer_phone,
            notes,
            status: "pending".to_string(),
            items: snapshots,
            estimated_total,
            approved_order_id: None,
            approved_invoice_number: None,
            approved_order_status: None,
            reviewed_by: None,
            reviewed_by_name: None,
            reviewed_at: None,
            reject_reason: String::new(),
            created_at: now,
        })
    }

    pub async fn get_public_qr_request_status(
        &self,
        qr_token: &str,
        request_id: &str,
    ) -> AppResult<PublicQrOrderStatusResponse> {
        let table = self.find_active_table_by_qr_token(qr_token).await?;
        let row = self.get_qr_order_row(request_id).await?;
        // Strict anti-IDOR check: request must belong to the table owning this qr_token.
        if row.table_id != table.id {
            return Err(AppError::NotFound);
        }
        let view = QrOrderRequestView::from(row);
        Ok(PublicQrOrderStatusResponse {
            id: view.id,
            request_code: view.request_code,
            table_name: view.table_name,
            zone_name: view.zone_name,
            status: view.status,
            customer_name: view.customer_name,
            customer_phone: view.customer_phone,
            notes: view.notes,
            items: view.items,
            estimated_total: view.estimated_total,
            invoice_number: view.approved_invoice_number,
            approved_order_status: view.approved_order_status,
            reject_reason: view.reject_reason,
            reviewed_at: view.reviewed_at,
            created_at: view.created_at,
        })
    }

    async fn get_qr_order_row(&self, id: &str) -> AppResult<QrOrderRequestRow> {
        let row = match self {
            Self::Sqlite(pool) => {
                sqlx::query_as::<_, QrOrderRequestRow>(
                    "SELECT r.id, r.request_code, r.table_id, t.name AS table_name, z.name AS zone_name,
                            r.customer_name, r.customer_phone, r.notes, r.status, r.items_json,
                            r.estimated_total, r.approved_order_id, o.invoice_number AS approved_invoice_number,
                            o.status AS approved_order_status, r.reviewed_by, u.full_name AS reviewed_by_name,
                            r.reviewed_at, r.reject_reason, r.created_at
                     FROM qr_order_requests r
                     INNER JOIN cafe_tables t ON t.id = r.table_id
                     INNER JOIN zones z ON z.id = t.zone_id
                     LEFT JOIN orders o ON o.id = r.approved_order_id
                     LEFT JOIN users u ON u.id = r.reviewed_by
                     WHERE r.id = ?",
                )
                .bind(id)
                .fetch_optional(pool)
                .await?
            }
            Self::Postgres(pool) => {
                sqlx::query_as::<_, QrOrderRequestRow>(
                    "SELECT r.id, r.request_code, r.table_id, t.name AS table_name, z.name AS zone_name,
                            r.customer_name, r.customer_phone, r.notes, r.status, r.items_json,
                            r.estimated_total, r.approved_order_id, o.invoice_number AS approved_invoice_number,
                            o.status AS approved_order_status, r.reviewed_by, u.full_name AS reviewed_by_name,
                            r.reviewed_at, r.reject_reason, r.created_at
                     FROM qr_order_requests r
                     INNER JOIN cafe_tables t ON t.id = r.table_id
                     INNER JOIN zones z ON z.id = t.zone_id
                     LEFT JOIN orders o ON o.id = r.approved_order_id
                     LEFT JOIN users u ON u.id = r.reviewed_by
                     WHERE r.id = $1",
                )
                .bind(id)
                .fetch_optional(pool)
                .await?
            }
        };
        row.ok_or(AppError::NotFound)
    }

    pub async fn get_qr_order_view(&self, id: &str) -> AppResult<QrOrderRequestView> {
        Ok(QrOrderRequestView::from(self.get_qr_order_row(id).await?))
    }

    pub async fn list_qr_orders(&self, status: Option<&str>) -> AppResult<Vec<QrOrderRequestView>> {
        let status_filter = match status.map(str::trim).filter(|s| !s.is_empty()) {
            Some(s) => Some(validate_qr_request_status(s)?),
            None => None,
        };
        let order_dir = if status_filter.as_deref() == Some("pending") {
            "ASC"
        } else {
            "DESC"
        };

        let rows = match self {
            Self::Sqlite(pool) => {
                let sql = if status_filter.is_some() {
                    format!(
                        "SELECT r.id, r.request_code, r.table_id, t.name AS table_name, z.name AS zone_name,
                                r.customer_name, r.customer_phone, r.notes, r.status, r.items_json,
                                r.estimated_total, r.approved_order_id, o.invoice_number AS approved_invoice_number,
                                o.status AS approved_order_status, r.reviewed_by, u.full_name AS reviewed_by_name,
                                r.reviewed_at, r.reject_reason, r.created_at
                         FROM qr_order_requests r
                         INNER JOIN cafe_tables t ON t.id = r.table_id
                         INNER JOIN zones z ON z.id = t.zone_id
                         LEFT JOIN orders o ON o.id = r.approved_order_id
                         LEFT JOIN users u ON u.id = r.reviewed_by
                         WHERE r.status = ?
                         ORDER BY r.created_at {}",
                        order_dir
                    )
                } else {
                    "SELECT r.id, r.request_code, r.table_id, t.name AS table_name, z.name AS zone_name,
                            r.customer_name, r.customer_phone, r.notes, r.status, r.items_json,
                            r.estimated_total, r.approved_order_id, o.invoice_number AS approved_invoice_number,
                            o.status AS approved_order_status, r.reviewed_by, u.full_name AS reviewed_by_name,
                            r.reviewed_at, r.reject_reason, r.created_at
                     FROM qr_order_requests r
                     INNER JOIN cafe_tables t ON t.id = r.table_id
                     INNER JOIN zones z ON z.id = t.zone_id
                     LEFT JOIN orders o ON o.id = r.approved_order_id
                     LEFT JOIN users u ON u.id = r.reviewed_by
                     ORDER BY CASE WHEN r.status = 'pending' THEN 0 ELSE 1 END ASC, r.created_at DESC
                     LIMIT 200"
                        .to_string()
                };
                if let Some(ref st) = status_filter {
                    sqlx::query_as::<_, QrOrderRequestRow>(&sql)
                        .bind(st)
                        .fetch_all(pool)
                        .await?
                } else {
                    sqlx::query_as::<_, QrOrderRequestRow>(&sql)
                        .fetch_all(pool)
                        .await?
                }
            }
            Self::Postgres(pool) => {
                let sql = if status_filter.is_some() {
                    format!(
                        "SELECT r.id, r.request_code, r.table_id, t.name AS table_name, z.name AS zone_name,
                                r.customer_name, r.customer_phone, r.notes, r.status, r.items_json,
                                r.estimated_total, r.approved_order_id, o.invoice_number AS approved_invoice_number,
                                o.status AS approved_order_status, r.reviewed_by, u.full_name AS reviewed_by_name,
                                r.reviewed_at, r.reject_reason, r.created_at
                         FROM qr_order_requests r
                         INNER JOIN cafe_tables t ON t.id = r.table_id
                         INNER JOIN zones z ON z.id = t.zone_id
                         LEFT JOIN orders o ON o.id = r.approved_order_id
                         LEFT JOIN users u ON u.id = r.reviewed_by
                         WHERE r.status = $1
                         ORDER BY r.created_at {}",
                        order_dir
                    )
                } else {
                    "SELECT r.id, r.request_code, r.table_id, t.name AS table_name, z.name AS zone_name,
                            r.customer_name, r.customer_phone, r.notes, r.status, r.items_json,
                            r.estimated_total, r.approved_order_id, o.invoice_number AS approved_invoice_number,
                            o.status AS approved_order_status, r.reviewed_by, u.full_name AS reviewed_by_name,
                            r.reviewed_at, r.reject_reason, r.created_at
                     FROM qr_order_requests r
                     INNER JOIN cafe_tables t ON t.id = r.table_id
                     INNER JOIN zones z ON z.id = t.zone_id
                     LEFT JOIN orders o ON o.id = r.approved_order_id
                     LEFT JOIN users u ON u.id = r.reviewed_by
                     ORDER BY CASE WHEN r.status = 'pending' THEN 0 ELSE 1 END ASC, r.created_at DESC
                     LIMIT 200"
                        .to_string()
                };
                if let Some(ref st) = status_filter {
                    sqlx::query_as::<_, QrOrderRequestRow>(&sql)
                        .bind(st)
                        .fetch_all(pool)
                        .await?
                } else {
                    sqlx::query_as::<_, QrOrderRequestRow>(&sql)
                        .fetch_all(pool)
                        .await?
                }
            }
        };

        Ok(rows.into_iter().map(QrOrderRequestView::from).collect())
    }

    pub async fn approve_qr_order(
        &self,
        request_id: &str,
        actor_id: &str,
        default_timezone: &str,
    ) -> AppResult<ApproveQrOrderResponse> {
        let initial = self.get_qr_order_row(request_id).await?;
        if initial.status != "pending" {
            return Err(AppError::Conflict(
                "Yêu cầu gọi món QR này đã được xử lý trước đó.".to_string(),
            ));
        }

        let snapshots: Vec<QrOrderItemSnapshot> =
            serde_json::from_str(&initial.items_json).map_err(|_| {
                AppError::Internal("Không thể đọc danh sách món của yêu cầu QR.".to_string())
            })?;
        if snapshots.is_empty() {
            return Err(AppError::BadRequest(
                "Yêu cầu gọi món QR không có món nào.".to_string(),
            ));
        }

        // Re-validate availability & compute fresh server-side prices before committing.
        let inputs: Vec<OrderItemInput> = snapshots
            .iter()
            .map(|s| OrderItemInput {
                product_id: s.product_id.clone(),
                variant_id: s.variant_id.clone(),
                quantity: s.quantity,
                modifier_option_ids: s.modifier_option_ids.clone(),
                notes: s.notes.clone(),
            })
            .collect();
        let prepared = self.prepare_order_items(&inputs).await?;
        let settings = self.get_store_settings(default_timezone).await?;
        let now = Utc::now();
        let invoice_prefix = time::format_invoice_date_prefix(now, &settings.timezone);

        let mut order_note_parts = vec![format!("[QR {}]", initial.request_code)];
        if !initial.customer_name.trim().is_empty() {
            order_note_parts.push(initial.customer_name.trim().to_string());
        }
        if !initial.customer_phone.trim().is_empty() {
            order_note_parts.push(initial.customer_phone.trim().to_string());
        }
        if !initial.notes.trim().is_empty() {
            order_note_parts.push(initial.notes.trim().to_string());
        }
        let order_notes = order_note_parts.join(" · ");

        let (target_order_id, created_new_order) = match self {
            Self::Sqlite(pool) => {
                let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
                let (status, table_id): (String, String) = sqlx::query_as(
                    "SELECT status, table_id FROM qr_order_requests WHERE id = ?",
                )
                .bind(request_id)
                .fetch_optional(&mut *tx)
                .await?
                .ok_or(AppError::NotFound)?;

                if status != "pending" {
                    return Err(AppError::Conflict(
                        "Yêu cầu gọi món QR này đã được xử lý trước đó.".to_string(),
                    ));
                }

                let existing_open: Option<String> = sqlx::query_scalar(
                    "SELECT id FROM orders WHERE table_id = ? AND status = 'open' ORDER BY created_at ASC LIMIT 1",
                )
                .bind(&table_id)
                .fetch_optional(&mut *tx)
                .await?;

                let (order_id, created_new) = if let Some(oid) = existing_open {
                    insert_prepared_items_sqlite(&mut tx, &oid, &prepared, now).await?;
                    recompute_order_totals_sqlite(&mut tx, &oid, now).await?;
                    sqlx::query("UPDATE cafe_tables SET status = 'occupied', updated_at = ? WHERE id = ?")
                        .bind(now)
                        .bind(&table_id)
                        .execute(&mut *tx)
                        .await?;
                    (oid, false)
                } else {
                    let oid = Uuid::new_v4().to_string();
                    let invoice_number = next_invoice_number_sqlite(&mut tx, &invoice_prefix).await?;
                    sqlx::query(
                        "INSERT INTO orders (
                            id, invoice_number, channel, delivery_source, table_id, status,
                            subtotal, discount_type, discount_value, discount_amount,
                            vat_percent, vat_amount, total_amount,
                            promotion_discount_amount, points_redeemed, points_discount_amount, points_earned,
                            notes, created_by, created_at, updated_at
                        ) VALUES (?, ?, 'dine_in', NULL, ?, 'open', 0, 'none', 0, 0, ?, 0, 0, 0, 0, 0, 0, ?, ?, ?, ?)",
                    )
                    .bind(&oid)
                    .bind(&invoice_number)
                    .bind(&table_id)
                    .bind(settings.vat_percent)
                    .bind(&order_notes)
                    .bind(actor_id)
                    .bind(now)
                    .bind(now)
                    .execute(&mut *tx)
                    .await?;

                    insert_prepared_items_sqlite(&mut tx, &oid, &prepared, now).await?;
                    recompute_order_totals_sqlite(&mut tx, &oid, now).await?;
                    sqlx::query("UPDATE cafe_tables SET status = 'occupied', updated_at = ? WHERE id = ?")
                        .bind(now)
                        .bind(&table_id)
                        .execute(&mut *tx)
                        .await?;
                    (oid, true)
                };

                sqlx::query(
                    "UPDATE qr_order_requests
                     SET status = 'approved', approved_order_id = ?, reviewed_by = ?, reviewed_at = ?
                     WHERE id = ?",
                )
                .bind(&order_id)
                .bind(actor_id)
                .bind(now)
                .bind(request_id)
                .execute(&mut *tx)
                .await?;

                tx.commit().await?;
                (order_id, created_new)
            }
            Self::Postgres(pool) => {
                let mut tx = pool.begin().await?;
                // Strict lock order: 71001 (orders invoice seq) < 71007 (qr/backup) < row locks
                sqlx::query("SELECT pg_advisory_xact_lock(71001)")
                    .execute(&mut *tx)
                    .await?;
                sqlx::query("SELECT pg_advisory_xact_lock(71007)")
                    .execute(&mut *tx)
                    .await?;

                let (status, table_id): (String, String) = sqlx::query_as(
                    "SELECT status, table_id FROM qr_order_requests WHERE id = $1 FOR UPDATE",
                )
                .bind(request_id)
                .fetch_optional(&mut *tx)
                .await?
                .ok_or(AppError::NotFound)?;

                if status != "pending" {
                    return Err(AppError::Conflict(
                        "Yêu cầu gọi món QR này đã được xử lý trước đó.".to_string(),
                    ));
                }

                let existing_open: Option<String> = sqlx::query_scalar(
                    "SELECT id FROM orders WHERE table_id = $1 AND status = 'open' ORDER BY created_at ASC LIMIT 1 FOR UPDATE",
                )
                .bind(&table_id)
                .fetch_optional(&mut *tx)
                .await?;

                let (order_id, created_new) = if let Some(oid) = existing_open {
                    insert_prepared_items_pg(&mut tx, &oid, &prepared, now).await?;
                    recompute_order_totals_pg(&mut tx, &oid, now).await?;
                    sqlx::query("UPDATE cafe_tables SET status = 'occupied', updated_at = $1 WHERE id = $2")
                        .bind(now)
                        .bind(&table_id)
                        .execute(&mut *tx)
                        .await?;
                    (oid, false)
                } else {
                    let oid = Uuid::new_v4().to_string();
                    let invoice_number = next_invoice_number_pg(&mut tx, &invoice_prefix).await?;
                    sqlx::query(
                        "INSERT INTO orders (
                            id, invoice_number, channel, delivery_source, table_id, status,
                            subtotal, discount_type, discount_value, discount_amount,
                            vat_percent, vat_amount, total_amount,
                            promotion_discount_amount, points_redeemed, points_discount_amount, points_earned,
                            notes, created_by, created_at, updated_at
                        ) VALUES ($1, $2, 'dine_in', NULL, $3, 'open', 0, 'none', 0, 0, $4, 0, 0, 0, 0, 0, 0, $5, $6, $7, $8)",
                    )
                    .bind(&oid)
                    .bind(&invoice_number)
                    .bind(&table_id)
                    .bind(settings.vat_percent)
                    .bind(&order_notes)
                    .bind(actor_id)
                    .bind(now)
                    .bind(now)
                    .execute(&mut *tx)
                    .await?;

                    insert_prepared_items_pg(&mut tx, &oid, &prepared, now).await?;
                    recompute_order_totals_pg(&mut tx, &oid, now).await?;
                    sqlx::query("UPDATE cafe_tables SET status = 'occupied', updated_at = $1 WHERE id = $2")
                        .bind(now)
                        .bind(&table_id)
                        .execute(&mut *tx)
                        .await?;
                    (oid, true)
                };

                sqlx::query(
                    "UPDATE qr_order_requests
                     SET status = 'approved', approved_order_id = $1, reviewed_by = $2, reviewed_at = $3
                     WHERE id = $4",
                )
                .bind(&order_id)
                .bind(actor_id)
                .bind(now)
                .bind(request_id)
                .execute(&mut *tx)
                .await?;

                tx.commit().await?;
                (order_id, created_new)
            }
        };

        let request = self.get_qr_order_view(request_id).await?;
        let order = self.get_order_detail(&target_order_id).await?;
        Ok(ApproveQrOrderResponse {
            request,
            order,
            created_new_order: created_new_order,
        })
    }

    pub async fn reject_qr_order(
        &self,
        request_id: &str,
        reason: &str,
        actor_id: &str,
    ) -> AppResult<QrOrderRequestView> {
        let trimmed = reason.trim();
        if trimmed.is_empty() {
            return Err(AppError::BadRequest(
                "Vui lòng nhập lý do từ chối yêu cầu gọi món QR.".to_string(),
            ));
        }
        let now = Utc::now();
        match self {
            Self::Sqlite(pool) => {
                let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
                let status: String = sqlx::query_scalar(
                    "SELECT status FROM qr_order_requests WHERE id = ?",
                )
                .bind(request_id)
                .fetch_optional(&mut *tx)
                .await?
                .ok_or(AppError::NotFound)?;

                if status != "pending" {
                    return Err(AppError::Conflict(
                        "Yêu cầu gọi món QR này đã được xử lý trước đó.".to_string(),
                    ));
                }

                sqlx::query(
                    "UPDATE qr_order_requests
                     SET status = 'rejected', reject_reason = ?, reviewed_by = ?, reviewed_at = ?
                     WHERE id = ?",
                )
                .bind(trimmed)
                .bind(actor_id)
                .bind(now)
                .bind(request_id)
                .execute(&mut *tx)
                .await?;
                tx.commit().await?;
            }
            Self::Postgres(pool) => {
                let mut tx = pool.begin().await?;
                sqlx::query("SELECT pg_advisory_xact_lock(71007)")
                    .execute(&mut *tx)
                    .await?;
                let status: String = sqlx::query_scalar(
                    "SELECT status FROM qr_order_requests WHERE id = $1 FOR UPDATE",
                )
                .bind(request_id)
                .fetch_optional(&mut *tx)
                .await?
                .ok_or(AppError::NotFound)?;

                if status != "pending" {
                    return Err(AppError::Conflict(
                        "Yêu cầu gọi món QR này đã được xử lý trước đó.".to_string(),
                    ));
                }

                sqlx::query(
                    "UPDATE qr_order_requests
                     SET status = 'rejected', reject_reason = $1, reviewed_by = $2, reviewed_at = $3
                     WHERE id = $4",
                )
                .bind(trimmed)
                .bind(actor_id)
                .bind(now)
                .bind(request_id)
                .execute(&mut *tx)
                .await?;
                tx.commit().await?;
            }
        }
        self.get_qr_order_view(request_id).await
    }
}

async fn next_qr_request_code_sqlite(
    tx: &mut Transaction<'_, Sqlite>,
    prefix: &str,
) -> AppResult<String> {
    let pattern = format!("{}%", prefix);
    let last: Option<String> = sqlx::query_scalar(
        "SELECT request_code FROM qr_order_requests WHERE request_code LIKE ? ORDER BY request_code DESC LIMIT 1",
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

async fn next_qr_request_code_pg(
    tx: &mut Transaction<'_, Postgres>,
    prefix: &str,
) -> AppResult<String> {
    sqlx::query("SELECT pg_advisory_xact_lock(71007)")
        .execute(&mut **tx)
        .await?;
    let pattern = format!("{}%", prefix);
    let last: Option<String> = sqlx::query_scalar(
        "SELECT request_code FROM qr_order_requests WHERE request_code LIKE $1 ORDER BY request_code DESC LIMIT 1",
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
