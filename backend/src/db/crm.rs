use chrono::{DateTime, Utc};
use sqlx::{Postgres, QueryBuilder, Sqlite, Transaction};
use uuid::Uuid;

use crate::{
    db::{DbPool, suppliers::parse_optional_bool},
    error::{AppError, AppResult},
    models::{
        AdjustPointsRequest, AdjustPointsResponse, CreateCustomerRequest, Customer, CustomerDetail,
        CustomerListResponse, CustomerLookupResponse, CustomerRecentOrder, CustomerSummaryStats,
        FavoriteProductItem, ListCustomersQuery, LoyaltyTransactionEntry, StoreSettings,
        UpdateCustomerRequest, derive_customer_tier, normalize_phone, validate_birthday,
        validate_customer_tier, validate_phone,
    },
};

impl DbPool {
    // ------------------------------------------------------------------
    // Customers CRUD & Lookup
    // ------------------------------------------------------------------
    pub async fn list_customers(&self, query: &ListCustomersQuery) -> AppResult<CustomerListResponse> {
        let page = query.page.unwrap_or(1).max(1);
        let page_size = query.page_size.unwrap_or(20).clamp(1, 100);
        let offset = (page - 1).saturating_mul(page_size);

        let tier_filter = match query.tier.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(t) => Some(validate_customer_tier(t)?),
            None => None,
        };
        let is_active_filter = parse_optional_bool(query.is_active.as_deref())?;
        let search_raw = query
            .search
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let search_needle = search_raw.map(str::to_lowercase);
        let search_phone_needle = search_raw.map(normalize_phone).filter(|s| !s.is_empty());

        let (items, total, summary) = match self {
            Self::Sqlite(pool) => {
                let summary = customer_summary_sqlite(pool).await?;
                let mut qb: QueryBuilder<Sqlite> = QueryBuilder::new(
                    "SELECT id, phone, full_name, birthday, notes, tier, points_balance,
                            lifetime_points, total_spent, visit_count, last_visit_at,
                            is_active, created_at, updated_at
                     FROM customers WHERE 1=1",
                );
                if let Some(ref tier) = tier_filter {
                    qb.push(" AND tier = ").push_bind(tier);
                }
                if let Some(active) = is_active_filter {
                    qb.push(" AND is_active = ")
                        .push_bind(if active { 1 } else { 0 });
                }
                qb.push(" ORDER BY total_spent DESC, created_at DESC");

                if let Some(ref needle) = search_needle {
                    let all = qb.build_query_as::<Customer>().fetch_all(pool).await?;
                    let filtered: Vec<Customer> = all
                        .into_iter()
                        .filter(|c| {
                            let phone_match = search_phone_needle
                                .as_deref()
                                .map(|pn| c.phone.to_lowercase().contains(&pn.to_lowercase()))
                                .unwrap_or(false);
                            phone_match
                                || c.full_name.to_lowercase().contains(needle)
                                || c.notes.to_lowercase().contains(needle)
                        })
                        .collect();
                    let total = filtered.len() as i64;
                    let start = usize::try_from(offset).unwrap_or(usize::MAX);
                    let limit = usize::try_from(page_size).unwrap_or(0);
                    let page_rows = filtered.into_iter().skip(start).take(limit).collect();
                    (page_rows, total, summary)
                } else {
                    let mut cqb: QueryBuilder<Sqlite> =
                        QueryBuilder::new("SELECT CAST(COUNT(*) AS BIGINT) FROM customers WHERE 1=1");
                    if let Some(ref tier) = tier_filter {
                        cqb.push(" AND tier = ").push_bind(tier);
                    }
                    if let Some(active) = is_active_filter {
                        cqb.push(" AND is_active = ")
                            .push_bind(if active { 1 } else { 0 });
                    }
                    let total: i64 = cqb.build_query_scalar().fetch_one(pool).await?;
                    qb.push(" LIMIT ")
                        .push_bind(page_size)
                        .push(" OFFSET ")
                        .push_bind(offset);
                    let page_rows = qb.build_query_as::<Customer>().fetch_all(pool).await?;
                    (page_rows, total, summary)
                }
            }
            Self::Postgres(pool) => {
                let summary = customer_summary_pg(pool).await?;
                let mut cqb: QueryBuilder<Postgres> =
                    QueryBuilder::new("SELECT CAST(COUNT(*) AS BIGINT) FROM customers WHERE 1=1");
                push_customer_filters_pg(
                    &mut cqb,
                    tier_filter.as_deref(),
                    is_active_filter,
                    search_raw,
                    search_phone_needle.as_deref(),
                );
                let total: i64 = cqb.build_query_scalar().fetch_one(pool).await?;

                let mut qb: QueryBuilder<Postgres> = QueryBuilder::new(
                    "SELECT id, phone, full_name, birthday, notes, tier, points_balance,
                            lifetime_points, total_spent, visit_count, last_visit_at,
                            is_active, created_at, updated_at
                     FROM customers WHERE 1=1",
                );
                push_customer_filters_pg(
                    &mut qb,
                    tier_filter.as_deref(),
                    is_active_filter,
                    search_raw,
                    search_phone_needle.as_deref(),
                );
                qb.push(" ORDER BY total_spent DESC, created_at DESC LIMIT ")
                    .push_bind(page_size)
                    .push(" OFFSET ")
                    .push_bind(offset);
                let page_rows = qb.build_query_as::<Customer>().fetch_all(pool).await?;
                (page_rows, total, summary)
            }
        };

        let total_pages = if total == 0 {
            1
        } else {
            (total + page_size - 1) / page_size
        };

        Ok(CustomerListResponse {
            items,
            total,
            page,
            page_size,
            total_pages,
            summary,
        })
    }

    pub async fn lookup_customer_by_phone(&self, raw_phone: &str) -> AppResult<CustomerLookupResponse> {
        let phone = normalize_phone(raw_phone);
        if phone.is_empty() {
            return Ok(CustomerLookupResponse { customer: None });
        }
        let customer = match self {
            Self::Sqlite(pool) => {
                sqlx::query_as::<_, Customer>(
                    "SELECT id, phone, full_name, birthday, notes, tier, points_balance,
                            lifetime_points, total_spent, visit_count, last_visit_at,
                            is_active, created_at, updated_at
                     FROM customers WHERE phone = ?",
                )
                .bind(&phone)
                .fetch_optional(pool)
                .await?
            }
            Self::Postgres(pool) => {
                sqlx::query_as::<_, Customer>(
                    "SELECT id, phone, full_name, birthday, notes, tier, points_balance,
                            lifetime_points, total_spent, visit_count, last_visit_at,
                            is_active, created_at, updated_at
                     FROM customers WHERE phone = $1",
                )
                .bind(&phone)
                .fetch_optional(pool)
                .await?
            }
        };
        Ok(CustomerLookupResponse { customer })
    }

    pub async fn get_customer_by_id(&self, id: &str) -> AppResult<Customer> {
        let row = match self {
            Self::Sqlite(pool) => {
                sqlx::query_as::<_, Customer>(
                    "SELECT id, phone, full_name, birthday, notes, tier, points_balance,
                            lifetime_points, total_spent, visit_count, last_visit_at,
                            is_active, created_at, updated_at
                     FROM customers WHERE id = ?",
                )
                .bind(id)
                .fetch_optional(pool)
                .await?
            }
            Self::Postgres(pool) => {
                sqlx::query_as::<_, Customer>(
                    "SELECT id, phone, full_name, birthday, notes, tier, points_balance,
                            lifetime_points, total_spent, visit_count, last_visit_at,
                            is_active, created_at, updated_at
                     FROM customers WHERE id = $1",
                )
                .bind(id)
                .fetch_optional(pool)
                .await?
            }
        };
        row.ok_or(AppError::NotFound)
    }

    pub async fn get_customer_detail(&self, id: &str) -> AppResult<CustomerDetail> {
        let customer = self.get_customer_by_id(id).await?;
        let (recent_orders, favorite_products, loyalty_transactions) = match self {
            Self::Sqlite(pool) => {
                let orders = sqlx::query_as::<_, CustomerRecentOrder>(
                    "SELECT id, invoice_number, channel, status, total_amount,
                            promotion_code_snapshot, promotion_discount_amount,
                            points_redeemed, points_earned, paid_at, created_at
                     FROM orders
                     WHERE customer_id = ?
                     ORDER BY created_at DESC, invoice_number DESC
                     LIMIT 15",
                )
                .bind(id)
                .fetch_all(pool)
                .await?;

                let favs = sqlx::query_as::<_, FavoriteProductItem>(
                    "SELECT oi.product_id,
                            oi.product_name_snapshot AS product_name,
                            CAST(COALESCE(SUM(oi.quantity), 0) AS BIGINT) AS total_quantity,
                            CAST(COALESCE(SUM(oi.line_total), 0) AS BIGINT) AS total_spent
                     FROM order_items oi
                     INNER JOIN orders o ON o.id = oi.order_id
                     WHERE o.customer_id = ? AND o.status = 'paid'
                     GROUP BY oi.product_id, oi.product_name_snapshot
                     ORDER BY total_quantity DESC, total_spent DESC
                     LIMIT 5",
                )
                .bind(id)
                .fetch_all(pool)
                .await?;

                let txs = sqlx::query_as::<_, LoyaltyTransactionEntry>(
                    "SELECT lt.id, lt.customer_id, lt.order_id, o.invoice_number,
                            lt.tx_type, lt.points_delta, lt.balance_after, lt.note,
                            lt.created_by, u.full_name AS created_by_name, lt.created_at
                     FROM loyalty_transactions lt
                     LEFT JOIN orders o ON o.id = lt.order_id
                     LEFT JOIN users u ON u.id = lt.created_by
                     WHERE lt.customer_id = ?
                     ORDER BY lt.created_at DESC, lt.id DESC
                     LIMIT 50",
                )
                .bind(id)
                .fetch_all(pool)
                .await?;

                (orders, favs, txs)
            }
            Self::Postgres(pool) => {
                let orders = sqlx::query_as::<_, CustomerRecentOrder>(
                    "SELECT id, invoice_number, channel, status, total_amount,
                            promotion_code_snapshot, promotion_discount_amount,
                            points_redeemed, points_earned, paid_at, created_at
                     FROM orders
                     WHERE customer_id = $1
                     ORDER BY created_at DESC, invoice_number DESC
                     LIMIT 15",
                )
                .bind(id)
                .fetch_all(pool)
                .await?;

                let favs = sqlx::query_as::<_, FavoriteProductItem>(
                    "SELECT oi.product_id,
                            oi.product_name_snapshot AS product_name,
                            CAST(COALESCE(SUM(oi.quantity), 0) AS BIGINT) AS total_quantity,
                            CAST(COALESCE(SUM(oi.line_total), 0) AS BIGINT) AS total_spent
                     FROM order_items oi
                     INNER JOIN orders o ON o.id = oi.order_id
                     WHERE o.customer_id = $1 AND o.status = 'paid'
                     GROUP BY oi.product_id, oi.product_name_snapshot
                     ORDER BY total_quantity DESC, total_spent DESC
                     LIMIT 5",
                )
                .bind(id)
                .fetch_all(pool)
                .await?;

                let txs = sqlx::query_as::<_, LoyaltyTransactionEntry>(
                    "SELECT lt.id, lt.customer_id, lt.order_id, o.invoice_number,
                            lt.tx_type, lt.points_delta, lt.balance_after, lt.note,
                            lt.created_by, u.full_name AS created_by_name, lt.created_at
                     FROM loyalty_transactions lt
                     LEFT JOIN orders o ON o.id = lt.order_id
                     LEFT JOIN users u ON u.id = lt.created_by
                     WHERE lt.customer_id = $1
                     ORDER BY lt.created_at DESC, lt.id DESC
                     LIMIT 50",
                )
                .bind(id)
                .fetch_all(pool)
                .await?;

                (orders, favs, txs)
            }
        };

        Ok(CustomerDetail {
            customer,
            recent_orders,
            favorite_products,
            loyalty_transactions,
        })
    }

    pub async fn create_customer(&self, req: CreateCustomerRequest) -> AppResult<Customer> {
        let phone = validate_phone(&req.phone)?;
        let full_name = req.full_name.trim().to_string();
        if full_name.is_empty() {
            return Err(AppError::BadRequest(
                "Họ tên khách hàng không được để trống.".to_string(),
            ));
        }
        let birthday = validate_birthday(req.birthday.as_deref())?;
        let notes = req.notes.trim().to_string();
        let id = Uuid::new_v4().to_string();
        let now = Utc::now();

        match self {
            Self::Sqlite(pool) => {
                let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
                let exists: i64 = sqlx::query_scalar(
                    "SELECT CAST(COUNT(*) AS BIGINT) FROM customers WHERE phone = ?",
                )
                .bind(&phone)
                .fetch_one(&mut *tx)
                .await?;
                if exists > 0 {
                    return Err(AppError::Conflict(format!(
                        "Số điện thoại '{}' đã tồn tại trên hệ thống.",
                        phone
                    )));
                }
                sqlx::query(
                    "INSERT INTO customers (
                        id, phone, full_name, birthday, notes, tier, points_balance,
                        lifetime_points, total_spent, visit_count, last_visit_at,
                        is_active, created_at, updated_at
                    ) VALUES (?, ?, ?, ?, ?, 'member', 0, 0, 0, 0, NULL, 1, ?, ?)",
                )
                .bind(&id)
                .bind(&phone)
                .bind(&full_name)
                .bind(&birthday)
                .bind(&notes)
                .bind(now)
                .bind(now)
                .execute(&mut *tx)
                .await
                .map_err(map_unique_customer_err)?;
                tx.commit().await?;
            }
            Self::Postgres(pool) => {
                let mut tx = pool.begin().await?;
                sqlx::query("SELECT pg_advisory_xact_lock(71005)")
                    .execute(&mut *tx)
                    .await?;
                let exists: i64 = sqlx::query_scalar(
                    "SELECT CAST(COUNT(*) AS BIGINT) FROM customers WHERE phone = $1",
                )
                .bind(&phone)
                .fetch_one(&mut *tx)
                .await?;
                if exists > 0 {
                    return Err(AppError::Conflict(format!(
                        "Số điện thoại '{}' đã tồn tại trên hệ thống.",
                        phone
                    )));
                }
                sqlx::query(
                    "INSERT INTO customers (
                        id, phone, full_name, birthday, notes, tier, points_balance,
                        lifetime_points, total_spent, visit_count, last_visit_at,
                        is_active, created_at, updated_at
                    ) VALUES ($1, $2, $3, $4, $5, 'member', 0, 0, 0, 0, NULL, TRUE, $6, $7)",
                )
                .bind(&id)
                .bind(&phone)
                .bind(&full_name)
                .bind(&birthday)
                .bind(&notes)
                .bind(now)
                .bind(now)
                .execute(&mut *tx)
                .await
                .map_err(map_unique_customer_err)?;
                tx.commit().await?;
            }
        }

        self.get_customer_by_id(&id).await
    }

    pub async fn update_customer(
        &self,
        id: &str,
        req: UpdateCustomerRequest,
        can_change_active: bool,
    ) -> AppResult<Customer> {
        let existing = self.get_customer_by_id(id).await?;
        let next_phone = match req.phone {
            Some(ref p) => validate_phone(p)?,
            None => existing.phone.clone(),
        };
        let next_name = match req.full_name {
            Some(ref n) => {
                let trimmed = n.trim().to_string();
                if trimmed.is_empty() {
                    return Err(AppError::BadRequest(
                        "Họ tên khách hàng không được để trống.".to_string(),
                    ));
                }
                trimmed
            }
            None => existing.full_name.clone(),
        };
        let next_birthday = if req.clear_birthday.unwrap_or(false) {
            None
        } else if req.birthday.is_some() {
            validate_birthday(req.birthday.as_deref())?
        } else {
            existing.birthday.clone()
        };
        let next_notes = req
            .notes
            .map(|n| n.trim().to_string())
            .unwrap_or(existing.notes);
        let next_active = match req.is_active {
            Some(active) if active != existing.is_active => {
                if !can_change_active {
                    return Err(AppError::Forbidden(
                        "Chỉ Chủ quán hoặc Quản lý mới được khóa/mở tài khoản khách hàng.".to_string(),
                    ));
                }
                active
            }
            Some(active) => active,
            None => existing.is_active,
        };
        let now = Utc::now();

        match self {
            Self::Sqlite(pool) => {
                let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
                if next_phone != existing.phone {
                    let dup: i64 = sqlx::query_scalar(
                        "SELECT CAST(COUNT(*) AS BIGINT) FROM customers WHERE phone = ? AND id <> ?",
                    )
                    .bind(&next_phone)
                    .bind(id)
                    .fetch_one(&mut *tx)
                    .await?;
                    if dup > 0 {
                        return Err(AppError::Conflict(format!(
                            "Số điện thoại '{}' đã được sử dụng bởi khách hàng khác.",
                            next_phone
                        )));
                    }
                }
                sqlx::query(
                    "UPDATE customers
                     SET phone = ?, full_name = ?, birthday = ?, notes = ?, is_active = ?, updated_at = ?
                     WHERE id = ?",
                )
                .bind(&next_phone)
                .bind(&next_name)
                .bind(&next_birthday)
                .bind(&next_notes)
                .bind(if next_active { 1 } else { 0 })
                .bind(now)
                .bind(id)
                .execute(&mut *tx)
                .await
                .map_err(map_unique_customer_err)?;
                tx.commit().await?;
            }
            Self::Postgres(pool) => {
                let mut tx = pool.begin().await?;
                sqlx::query("SELECT pg_advisory_xact_lock(71005)")
                    .execute(&mut *tx)
                    .await?;
                if next_phone != existing.phone {
                    let dup: i64 = sqlx::query_scalar(
                        "SELECT CAST(COUNT(*) AS BIGINT) FROM customers WHERE phone = $1 AND id <> $2",
                    )
                    .bind(&next_phone)
                    .bind(id)
                    .fetch_one(&mut *tx)
                    .await?;
                    if dup > 0 {
                        return Err(AppError::Conflict(format!(
                            "Số điện thoại '{}' đã được sử dụng bởi khách hàng khác.",
                            next_phone
                        )));
                    }
                }
                sqlx::query(
                    "UPDATE customers
                     SET phone = $1, full_name = $2, birthday = $3, notes = $4, is_active = $5, updated_at = $6
                     WHERE id = $7",
                )
                .bind(&next_phone)
                .bind(&next_name)
                .bind(&next_birthday)
                .bind(&next_notes)
                .bind(next_active)
                .bind(now)
                .bind(id)
                .execute(&mut *tx)
                .await
                .map_err(map_unique_customer_err)?;
                tx.commit().await?;
            }
        }

        self.get_customer_by_id(id).await
    }

    pub async fn adjust_customer_points(
        &self,
        customer_id: &str,
        req: AdjustPointsRequest,
        actor_id: &str,
    ) -> AppResult<AdjustPointsResponse> {
        if req.points_delta == 0 {
            return Err(AppError::BadRequest(
                "Số điểm điều chỉnh phải khác 0.".to_string(),
            ));
        }
        let note = req.note.trim().to_string();
        if note.is_empty() {
            return Err(AppError::BadRequest(
                "Bắt buộc nhập lý do điều chỉnh điểm.".to_string(),
            ));
        }
        let now = Utc::now();
        let tx_id = Uuid::new_v4().to_string();

        match self {
            Self::Sqlite(pool) => {
                let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
                let (balance, lifetime): (i64, i64) = sqlx::query_as(
                    "SELECT points_balance, lifetime_points FROM customers WHERE id = ?",
                )
                .bind(customer_id)
                .fetch_optional(&mut *tx)
                .await?
                .ok_or(AppError::NotFound)?;

                let new_balance = balance.checked_add(req.points_delta).ok_or_else(|| {
                    AppError::BadRequest("Số điểm sau điều chỉnh vượt giới hạn.".to_string())
                })?;
                if new_balance < 0 {
                    return Err(AppError::BadRequest(format!(
                        "Không thể trừ {} điểm vì khách chỉ còn {} điểm khả dụng.",
                        -req.points_delta, balance
                    )));
                }
                let new_lifetime = if req.points_delta > 0 {
                    lifetime.saturating_add(req.points_delta)
                } else {
                    lifetime
                };

                sqlx::query(
                    "UPDATE customers
                     SET points_balance = ?, lifetime_points = ?, updated_at = ?
                     WHERE id = ?",
                )
                .bind(new_balance)
                .bind(new_lifetime)
                .bind(now)
                .bind(customer_id)
                .execute(&mut *tx)
                .await?;

                sqlx::query(
                    "INSERT INTO loyalty_transactions (
                        id, customer_id, order_id, tx_type, points_delta, balance_after,
                        note, created_by, created_at
                    ) VALUES (?, ?, NULL, 'manual_adjust', ?, ?, ?, ?, ?)",
                )
                .bind(&tx_id)
                .bind(customer_id)
                .bind(req.points_delta)
                .bind(new_balance)
                .bind(&note)
                .bind(actor_id)
                .bind(now)
                .execute(&mut *tx)
                .await?;

                tx.commit().await?;
            }
            Self::Postgres(pool) => {
                let mut tx = pool.begin().await?;
                sqlx::query("SELECT pg_advisory_xact_lock(71005)")
                    .execute(&mut *tx)
                    .await?;
                let (balance, lifetime): (i64, i64) = sqlx::query_as(
                    "SELECT points_balance, lifetime_points FROM customers WHERE id = $1 FOR UPDATE",
                )
                .bind(customer_id)
                .fetch_optional(&mut *tx)
                .await?
                .ok_or(AppError::NotFound)?;

                let new_balance = balance.checked_add(req.points_delta).ok_or_else(|| {
                    AppError::BadRequest("Số điểm sau điều chỉnh vượt giới hạn.".to_string())
                })?;
                if new_balance < 0 {
                    return Err(AppError::BadRequest(format!(
                        "Không thể trừ {} điểm vì khách chỉ còn {} điểm khả dụng.",
                        -req.points_delta, balance
                    )));
                }
                let new_lifetime = if req.points_delta > 0 {
                    lifetime.saturating_add(req.points_delta)
                } else {
                    lifetime
                };

                sqlx::query(
                    "UPDATE customers
                     SET points_balance = $1, lifetime_points = $2, updated_at = $3
                     WHERE id = $4",
                )
                .bind(new_balance)
                .bind(new_lifetime)
                .bind(now)
                .bind(customer_id)
                .execute(&mut *tx)
                .await?;

                sqlx::query(
                    "INSERT INTO loyalty_transactions (
                        id, customer_id, order_id, tx_type, points_delta, balance_after,
                        note, created_by, created_at
                    ) VALUES ($1, $2, NULL, 'manual_adjust', $3, $4, $5, $6, $7)",
                )
                .bind(&tx_id)
                .bind(customer_id)
                .bind(req.points_delta)
                .bind(new_balance)
                .bind(&note)
                .bind(actor_id)
                .bind(now)
                .execute(&mut *tx)
                .await?;

                tx.commit().await?;
            }
        }

        let customer = self.get_customer_by_id(customer_id).await?;
        let transaction = self.get_loyalty_tx_by_id(&tx_id).await?;
        Ok(AdjustPointsResponse {
            customer,
            transaction,
        })
    }

    async fn get_loyalty_tx_by_id(&self, id: &str) -> AppResult<LoyaltyTransactionEntry> {
        let row = match self {
            Self::Sqlite(pool) => {
                sqlx::query_as::<_, LoyaltyTransactionEntry>(
                    "SELECT lt.id, lt.customer_id, lt.order_id, o.invoice_number,
                            lt.tx_type, lt.points_delta, lt.balance_after, lt.note,
                            lt.created_by, u.full_name AS created_by_name, lt.created_at
                     FROM loyalty_transactions lt
                     LEFT JOIN orders o ON o.id = lt.order_id
                     LEFT JOIN users u ON u.id = lt.created_by
                     WHERE lt.id = ?",
                )
                .bind(id)
                .fetch_optional(pool)
                .await?
            }
            Self::Postgres(pool) => {
                sqlx::query_as::<_, LoyaltyTransactionEntry>(
                    "SELECT lt.id, lt.customer_id, lt.order_id, o.invoice_number,
                            lt.tx_type, lt.points_delta, lt.balance_after, lt.note,
                            lt.created_by, u.full_name AS created_by_name, lt.created_at
                     FROM loyalty_transactions lt
                     LEFT JOIN orders o ON o.id = lt.order_id
                     LEFT JOIN users u ON u.id = lt.created_by
                     WHERE lt.id = $1",
                )
                .bind(id)
                .fetch_optional(pool)
                .await?
            }
        };
        row.ok_or(AppError::NotFound)
    }

    // ------------------------------------------------------------------
    // Demo Seed for Phase 4 (idempotent per table)
    // ------------------------------------------------------------------
    pub async fn seed_demo_phase4_if_empty(&self) -> AppResult<bool> {
        let mut seeded_any = false;
        let now = Utc::now();

        let customer_count: i64 = match self {
            Self::Sqlite(pool) => {
                sqlx::query_scalar("SELECT CAST(COUNT(*) AS BIGINT) FROM customers")
                    .fetch_one(pool)
                    .await?
            }
            Self::Postgres(pool) => {
                sqlx::query_scalar("SELECT CAST(COUNT(*) AS BIGINT) FROM customers")
                    .fetch_one(pool)
                    .await?
            }
        };

        if customer_count == 0 {
            let demo_customers = [
                ("0909000001", "Nguyễn Thảo Vy", Some("1995-04-12"), "Khách quen sáng, hay gọi Bạc xỉu ít ngọt.", "gold", 320_i64, 620_i64, 6_200_000_i64, 42_i32),
                ("0909000002", "Trần Hoàng Nam", Some("1992-09-20"), "Thích cà phê sữa đá size L.", "silver", 185, 285, 2_850_000, 21),
                ("0909000003", "Lê Minh Anh", Some("2000-01-15"), "Hay ngồi tầng 2 làm việc.", "member", 65, 65, 650_000, 8),
                ("0909000004", "Phạm Gia Huy", None, "Khách mới đăng ký tại quầy.", "member", 15, 15, 150_000, 2),
            ];
            match self {
                Self::Sqlite(pool) => {
                    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
                    for (phone, name, bday, notes, tier, pts, lifetime, spent, visits) in demo_customers {
                        let cid = Uuid::new_v4().to_string();
                        sqlx::query(
                            "INSERT INTO customers (
                                id, phone, full_name, birthday, notes, tier, points_balance,
                                lifetime_points, total_spent, visit_count, last_visit_at,
                                is_active, created_at, updated_at
                            ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 1, ?, ?)",
                        )
                        .bind(&cid)
                        .bind(phone)
                        .bind(name)
                        .bind(bday)
                        .bind(notes)
                        .bind(tier)
                        .bind(pts)
                        .bind(lifetime)
                        .bind(spent)
                        .bind(visits)
                        .bind(now)
                        .bind(now)
                        .bind(now)
                        .execute(&mut *tx)
                        .await?;

                        sqlx::query(
                            "INSERT INTO loyalty_transactions (
                                id, customer_id, order_id, tx_type, points_delta, balance_after,
                                note, created_by, created_at
                            ) VALUES (?, ?, NULL, 'earn', ?, ?, 'Điểm khởi tạo dữ liệu mẫu', NULL, ?)",
                        )
                        .bind(Uuid::new_v4().to_string())
                        .bind(&cid)
                        .bind(pts)
                        .bind(pts)
                        .bind(now)
                        .execute(&mut *tx)
                        .await?;
                    }
                    tx.commit().await?;
                }
                Self::Postgres(pool) => {
                    let mut tx = pool.begin().await?;
                    for (phone, name, bday, notes, tier, pts, lifetime, spent, visits) in demo_customers {
                        let cid = Uuid::new_v4().to_string();
                        sqlx::query(
                            "INSERT INTO customers (
                                id, phone, full_name, birthday, notes, tier, points_balance,
                                lifetime_points, total_spent, visit_count, last_visit_at,
                                is_active, created_at, updated_at
                            ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, TRUE, $12, $13)",
                        )
                        .bind(&cid)
                        .bind(phone)
                        .bind(name)
                        .bind(bday)
                        .bind(notes)
                        .bind(tier)
                        .bind(pts)
                        .bind(lifetime)
                        .bind(spent)
                        .bind(visits)
                        .bind(now)
                        .bind(now)
                        .bind(now)
                        .execute(&mut *tx)
                        .await?;

                        sqlx::query(
                            "INSERT INTO loyalty_transactions (
                                id, customer_id, order_id, tx_type, points_delta, balance_after,
                                note, created_by, created_at
                            ) VALUES ($1, $2, NULL, 'earn', $3, $4, 'Điểm khởi tạo dữ liệu mẫu', NULL, $5)",
                        )
                        .bind(Uuid::new_v4().to_string())
                        .bind(&cid)
                        .bind(pts)
                        .bind(pts)
                        .bind(now)
                        .execute(&mut *tx)
                        .await?;
                    }
                    tx.commit().await?;
                }
            }
            tracing::info!("Đã khởi tạo dữ liệu mẫu 4 khách hàng thân thiết (Member/Silver/Gold)");
            seeded_any = true;
        }

        if self.seed_demo_promotions_if_empty().await? {
            seeded_any = true;
        }

        Ok(seeded_any)
    }
}

// ----------------------------------------------------------------------
// Transactional helpers called by orders.rs (under lock 71005 on PG)
// ----------------------------------------------------------------------
pub async fn check_customer_for_order_sqlite(
    tx: &mut Transaction<'_, Sqlite>,
    customer_id: &str,
    points_to_redeem: i64,
    redeem_rate: i32,
) -> AppResult<i64> {
    if points_to_redeem < 0 {
        return Err(AppError::BadRequest(
            "Số điểm đổi không được âm.".to_string(),
        ));
    }
    let row: Option<(i64, bool)> = sqlx::query_as(
        "SELECT points_balance, is_active FROM customers WHERE id = ?",
    )
    .bind(customer_id)
    .fetch_optional(&mut **tx)
    .await?;
    let Some((balance, is_active)) = row else {
        return Err(AppError::BadRequest(
            "Không tìm thấy khách hàng được chọn.".to_string(),
        ));
    };
    if !is_active {
        return Err(AppError::BadRequest(
            "Tài khoản khách hàng đang bị tạm khóa.".to_string(),
        ));
    }
    if points_to_redeem > balance {
        return Err(AppError::BadRequest(format!(
            "Khách hàng chỉ có {} điểm khả dụng, không thể đổi {} điểm.",
            balance, points_to_redeem
        )));
    }
    if points_to_redeem > 0 && redeem_rate <= 0 {
        return Err(AppError::BadRequest(
            "Chính sách quy đổi điểm hiện đang tắt (giá trị quy đổi = 0₫).".to_string(),
        ));
    }
    Ok(points_to_redeem.saturating_mul(i64::from(redeem_rate)))
}

pub async fn check_customer_for_order_pg(
    tx: &mut Transaction<'_, Postgres>,
    customer_id: &str,
    points_to_redeem: i64,
    redeem_rate: i32,
) -> AppResult<i64> {
    if points_to_redeem < 0 {
        return Err(AppError::BadRequest(
            "Số điểm đổi không được âm.".to_string(),
        ));
    }
    let row: Option<(i64, bool)> = sqlx::query_as(
        "SELECT points_balance, is_active FROM customers WHERE id = $1 FOR UPDATE",
    )
    .bind(customer_id)
    .fetch_optional(&mut **tx)
    .await?;
    let Some((balance, is_active)) = row else {
        return Err(AppError::BadRequest(
            "Không tìm thấy khách hàng được chọn.".to_string(),
        ));
    };
    if !is_active {
        return Err(AppError::BadRequest(
            "Tài khoản khách hàng đang bị tạm khóa.".to_string(),
        ));
    }
    if points_to_redeem > balance {
        return Err(AppError::BadRequest(format!(
            "Khách hàng chỉ có {} điểm khả dụng, không thể đổi {} điểm.",
            balance, points_to_redeem
        )));
    }
    if points_to_redeem > 0 && redeem_rate <= 0 {
        return Err(AppError::BadRequest(
            "Chính sách quy đổi điểm hiện đang tắt (giá trị quy đổi = 0₫).".to_string(),
        ));
    }
    Ok(points_to_redeem.saturating_mul(i64::from(redeem_rate)))
}

pub async fn apply_loyalty_on_pay_sqlite(
    tx: &mut Transaction<'_, Sqlite>,
    order_id: &str,
    invoice_number: &str,
    customer_id: &str,
    points_redeemed: i64,
    total_amount: i64,
    settings: &StoreSettings,
    actor_id: &str,
    now: DateTime<Utc>,
) -> AppResult<i64> {
    let (mut balance, mut lifetime, total_spent, visit_count, is_active): (i64, i64, i64, i32, bool) =
        sqlx::query_as(
            "SELECT points_balance, lifetime_points, total_spent, visit_count, is_active
             FROM customers WHERE id = ?",
        )
        .bind(customer_id)
        .fetch_optional(&mut **tx)
        .await?
        .ok_or_else(|| AppError::BadRequest("Không tìm thấy khách hàng.".to_string()))?;

    if !is_active {
        return Err(AppError::BadRequest(
            "Tài khoản khách hàng đang bị tạm khóa.".to_string(),
        ));
    }
    if points_redeemed > balance {
        return Err(AppError::BadRequest(format!(
            "Khách hàng chỉ có {} điểm khả dụng, không thể đổi {} điểm.",
            balance, points_redeemed
        )));
    }

    if points_redeemed > 0 {
        balance -= points_redeemed;
        sqlx::query(
            "INSERT INTO loyalty_transactions (
                id, customer_id, order_id, tx_type, points_delta, balance_after,
                note, created_by, created_at
            ) VALUES (?, ?, ?, 'redeem', ?, ?, ?, ?, ?)",
        )
        .bind(Uuid::new_v4().to_string())
        .bind(customer_id)
        .bind(order_id)
        .bind(-points_redeemed)
        .bind(balance)
        .bind(format!("Đổi {} điểm thanh toán {}", points_redeemed, invoice_number))
        .bind(actor_id)
        .bind(now)
        .execute(&mut **tx)
        .await?;
    }

    let points_earned = if settings.loyalty_earn_vnd_per_point > 0 && total_amount > 0 {
        total_amount / i64::from(settings.loyalty_earn_vnd_per_point)
    } else {
        0
    };

    if points_earned > 0 {
        balance = balance.saturating_add(points_earned);
        lifetime = lifetime.saturating_add(points_earned);
        sqlx::query(
            "INSERT INTO loyalty_transactions (
                id, customer_id, order_id, tx_type, points_delta, balance_after,
                note, created_by, created_at
            ) VALUES (?, ?, ?, 'earn', ?, ?, ?, ?, ?)",
        )
        .bind(Uuid::new_v4().to_string())
        .bind(customer_id)
        .bind(order_id)
        .bind(points_earned)
        .bind(balance)
        .bind(format!("Tích điểm từ hóa đơn {}", invoice_number))
        .bind(actor_id)
        .bind(now + chrono::Duration::milliseconds(1))
        .execute(&mut **tx)
        .await?;
    }

    let new_total_spent = total_spent.saturating_add(total_amount.max(0));
    let new_visit_count = visit_count.saturating_add(1);
    let new_tier = derive_customer_tier(
        new_total_spent,
        settings.loyalty_silver_threshold,
        settings.loyalty_gold_threshold,
    );

    sqlx::query(
        "UPDATE customers
         SET points_balance = ?, lifetime_points = ?, total_spent = ?, visit_count = ?,
             tier = ?, last_visit_at = ?, updated_at = ?
         WHERE id = ?",
    )
    .bind(balance)
    .bind(lifetime)
    .bind(new_total_spent)
    .bind(new_visit_count)
    .bind(new_tier)
    .bind(now)
    .bind(now)
    .bind(customer_id)
    .execute(&mut **tx)
    .await?;

    sqlx::query("UPDATE orders SET points_earned = ? WHERE id = ?")
        .bind(points_earned)
        .bind(order_id)
        .execute(&mut **tx)
        .await?;

    Ok(points_earned)
}

pub async fn apply_loyalty_on_pay_pg(
    tx: &mut Transaction<'_, Postgres>,
    order_id: &str,
    invoice_number: &str,
    customer_id: &str,
    points_redeemed: i64,
    total_amount: i64,
    settings: &StoreSettings,
    actor_id: &str,
    now: DateTime<Utc>,
) -> AppResult<i64> {
    let (mut balance, mut lifetime, total_spent, visit_count, is_active): (i64, i64, i64, i32, bool) =
        sqlx::query_as(
            "SELECT points_balance, lifetime_points, total_spent, visit_count, is_active
             FROM customers WHERE id = $1 FOR UPDATE",
        )
        .bind(customer_id)
        .fetch_optional(&mut **tx)
        .await?
        .ok_or_else(|| AppError::BadRequest("Không tìm thấy khách hàng.".to_string()))?;

    if !is_active {
        return Err(AppError::BadRequest(
            "Tài khoản khách hàng đang bị tạm khóa.".to_string(),
        ));
    }
    if points_redeemed > balance {
        return Err(AppError::BadRequest(format!(
            "Khách hàng chỉ có {} điểm khả dụng, không thể đổi {} điểm.",
            balance, points_redeemed
        )));
    }

    if points_redeemed > 0 {
        balance -= points_redeemed;
        sqlx::query(
            "INSERT INTO loyalty_transactions (
                id, customer_id, order_id, tx_type, points_delta, balance_after,
                note, created_by, created_at
            ) VALUES ($1, $2, $3, 'redeem', $4, $5, $6, $7, $8)",
        )
        .bind(Uuid::new_v4().to_string())
        .bind(customer_id)
        .bind(order_id)
        .bind(-points_redeemed)
        .bind(balance)
        .bind(format!("Đổi {} điểm thanh toán {}", points_redeemed, invoice_number))
        .bind(actor_id)
        .bind(now)
        .execute(&mut **tx)
        .await?;
    }

    let points_earned = if settings.loyalty_earn_vnd_per_point > 0 && total_amount > 0 {
        total_amount / i64::from(settings.loyalty_earn_vnd_per_point)
    } else {
        0
    };

    if points_earned > 0 {
        balance = balance.saturating_add(points_earned);
        lifetime = lifetime.saturating_add(points_earned);
        sqlx::query(
            "INSERT INTO loyalty_transactions (
                id, customer_id, order_id, tx_type, points_delta, balance_after,
                note, created_by, created_at
            ) VALUES ($1, $2, $3, 'earn', $4, $5, $6, $7, $8)",
        )
        .bind(Uuid::new_v4().to_string())
        .bind(customer_id)
        .bind(order_id)
        .bind(points_earned)
        .bind(balance)
        .bind(format!("Tích điểm từ hóa đơn {}", invoice_number))
        .bind(actor_id)
        .bind(now + chrono::Duration::milliseconds(1))
        .execute(&mut **tx)
        .await?;
    }

    let new_total_spent = total_spent.saturating_add(total_amount.max(0));
    let new_visit_count = visit_count.saturating_add(1);
    let new_tier = derive_customer_tier(
        new_total_spent,
        settings.loyalty_silver_threshold,
        settings.loyalty_gold_threshold,
    );

    sqlx::query(
        "UPDATE customers
         SET points_balance = $1, lifetime_points = $2, total_spent = $3, visit_count = $4,
             tier = $5, last_visit_at = $6, updated_at = $7
         WHERE id = $8",
    )
    .bind(balance)
    .bind(lifetime)
    .bind(new_total_spent)
    .bind(new_visit_count)
    .bind(new_tier)
    .bind(now)
    .bind(now)
    .bind(customer_id)
    .execute(&mut **tx)
    .await?;

    sqlx::query("UPDATE orders SET points_earned = $1 WHERE id = $2")
        .bind(points_earned)
        .bind(order_id)
        .execute(&mut **tx)
        .await?;

    Ok(points_earned)
}

pub async fn reverse_loyalty_on_refund_sqlite(
    tx: &mut Transaction<'_, Sqlite>,
    order_id: &str,
    invoice_number: &str,
    customer_id: &str,
    points_redeemed: i64,
    points_earned: i64,
    total_amount: i64,
    settings: &StoreSettings,
    reason: &str,
    actor_id: &str,
    now: DateTime<Utc>,
) -> AppResult<()> {
    let row: Option<(i64, i64)> =
        sqlx::query_as("SELECT points_balance, total_spent FROM customers WHERE id = ?")
            .bind(customer_id)
            .fetch_optional(&mut **tx)
            .await?;
    let Some((mut balance, total_spent)) = row else {
        return Ok(());
    };

    if points_redeemed > 0 {
        balance = balance.saturating_add(points_redeemed);
        sqlx::query(
            "INSERT INTO loyalty_transactions (
                id, customer_id, order_id, tx_type, points_delta, balance_after,
                note, created_by, created_at
            ) VALUES (?, ?, ?, 'refund_restore', ?, ?, ?, ?, ?)",
        )
        .bind(Uuid::new_v4().to_string())
        .bind(customer_id)
        .bind(order_id)
        .bind(points_redeemed)
        .bind(balance)
        .bind(format!("Hoàn điểm đã đổi từ {}: {}", invoice_number, reason))
        .bind(actor_id)
        .bind(now)
        .execute(&mut **tx)
        .await?;
    }

    if points_earned > 0 {
        let clawback = balance.min(points_earned);
        if clawback > 0 {
            balance -= clawback;
            sqlx::query(
                "INSERT INTO loyalty_transactions (
                    id, customer_id, order_id, tx_type, points_delta, balance_after,
                    note, created_by, created_at
                ) VALUES (?, ?, ?, 'refund_clawback', ?, ?, ?, ?, ?)",
            )
            .bind(Uuid::new_v4().to_string())
            .bind(customer_id)
            .bind(order_id)
            .bind(-clawback)
            .bind(balance)
            .bind(format!("Thu hồi điểm tích từ {}: {}", invoice_number, reason))
            .bind(actor_id)
            .bind(now + chrono::Duration::milliseconds(1))
            .execute(&mut **tx)
            .await?;
        }
    }

    let new_total_spent = (total_spent - total_amount.max(0)).max(0);
    let new_tier = derive_customer_tier(
        new_total_spent,
        settings.loyalty_silver_threshold,
        settings.loyalty_gold_threshold,
    );

    sqlx::query(
        "UPDATE customers
         SET points_balance = ?, total_spent = ?, tier = ?, updated_at = ?
         WHERE id = ?",
    )
    .bind(balance)
    .bind(new_total_spent)
    .bind(new_tier)
    .bind(now)
    .bind(customer_id)
    .execute(&mut **tx)
    .await?;

    Ok(())
}

pub async fn reverse_loyalty_on_refund_pg(
    tx: &mut Transaction<'_, Postgres>,
    order_id: &str,
    invoice_number: &str,
    customer_id: &str,
    points_redeemed: i64,
    points_earned: i64,
    total_amount: i64,
    settings: &StoreSettings,
    reason: &str,
    actor_id: &str,
    now: DateTime<Utc>,
) -> AppResult<()> {
    let row: Option<(i64, i64)> =
        sqlx::query_as("SELECT points_balance, total_spent FROM customers WHERE id = $1 FOR UPDATE")
            .bind(customer_id)
            .fetch_optional(&mut **tx)
            .await?;
    let Some((mut balance, total_spent)) = row else {
        return Ok(());
    };

    if points_redeemed > 0 {
        balance = balance.saturating_add(points_redeemed);
        sqlx::query(
            "INSERT INTO loyalty_transactions (
                id, customer_id, order_id, tx_type, points_delta, balance_after,
                note, created_by, created_at
            ) VALUES ($1, $2, $3, 'refund_restore', $4, $5, $6, $7, $8)",
        )
        .bind(Uuid::new_v4().to_string())
        .bind(customer_id)
        .bind(order_id)
        .bind(points_redeemed)
        .bind(balance)
        .bind(format!("Hoàn điểm đã đổi từ {}: {}", invoice_number, reason))
        .bind(actor_id)
        .bind(now)
        .execute(&mut **tx)
        .await?;
    }

    if points_earned > 0 {
        let clawback = balance.min(points_earned);
        if clawback > 0 {
            balance -= clawback;
            sqlx::query(
                "INSERT INTO loyalty_transactions (
                    id, customer_id, order_id, tx_type, points_delta, balance_after,
                    note, created_by, created_at
                ) VALUES ($1, $2, $3, 'refund_clawback', $4, $5, $6, $7, $8)",
            )
            .bind(Uuid::new_v4().to_string())
            .bind(customer_id)
            .bind(order_id)
            .bind(-clawback)
            .bind(balance)
            .bind(format!("Thu hồi điểm tích từ {}: {}", invoice_number, reason))
            .bind(actor_id)
            .bind(now + chrono::Duration::milliseconds(1))
            .execute(&mut **tx)
            .await?;
        }
    }

    let new_total_spent = (total_spent - total_amount.max(0)).max(0);
    let new_tier = derive_customer_tier(
        new_total_spent,
        settings.loyalty_silver_threshold,
        settings.loyalty_gold_threshold,
    );

    sqlx::query(
        "UPDATE customers
         SET points_balance = $1, total_spent = $2, tier = $3, updated_at = $4
         WHERE id = $5",
    )
    .bind(balance)
    .bind(new_total_spent)
    .bind(new_tier)
    .bind(now)
    .bind(customer_id)
    .execute(&mut **tx)
    .await?;

    Ok(())
}

// ----------------------------------------------------------------------
// Internal helpers
// ----------------------------------------------------------------------
async fn customer_summary_sqlite(pool: &sqlx::SqlitePool) -> AppResult<CustomerSummaryStats> {
    let row: (i64, i64, i64, i64) = sqlx::query_as(
        "SELECT CAST(COUNT(*) AS BIGINT),
                CAST(COALESCE(SUM(CASE WHEN tier = 'member' THEN 1 ELSE 0 END), 0) AS BIGINT),
                CAST(COALESCE(SUM(CASE WHEN tier = 'silver' THEN 1 ELSE 0 END), 0) AS BIGINT),
                CAST(COALESCE(SUM(CASE WHEN tier = 'gold' THEN 1 ELSE 0 END), 0) AS BIGINT)
         FROM customers",
    )
    .fetch_one(pool)
    .await?;
    Ok(CustomerSummaryStats {
        total_customers: row.0,
        member_count: row.1,
        silver_count: row.2,
        gold_count: row.3,
    })
}

async fn customer_summary_pg(pool: &sqlx::PgPool) -> AppResult<CustomerSummaryStats> {
    let row: (i64, i64, i64, i64) = sqlx::query_as(
        "SELECT CAST(COUNT(*) AS BIGINT),
                CAST(COALESCE(SUM(CASE WHEN tier = 'member' THEN 1 ELSE 0 END), 0) AS BIGINT),
                CAST(COALESCE(SUM(CASE WHEN tier = 'silver' THEN 1 ELSE 0 END), 0) AS BIGINT),
                CAST(COALESCE(SUM(CASE WHEN tier = 'gold' THEN 1 ELSE 0 END), 0) AS BIGINT)
         FROM customers",
    )
    .fetch_one(pool)
    .await?;
    Ok(CustomerSummaryStats {
        total_customers: row.0,
        member_count: row.1,
        silver_count: row.2,
        gold_count: row.3,
    })
}

fn push_customer_filters_pg<'a>(
    qb: &mut QueryBuilder<'a, Postgres>,
    tier: Option<&'a str>,
    is_active: Option<bool>,
    search: Option<&'a str>,
    search_phone: Option<&'a str>,
) {
    if let Some(t) = tier {
        qb.push(" AND tier = ").push_bind(t);
    }
    if let Some(active) = is_active {
        qb.push(" AND is_active = ").push_bind(active);
    }
    if let Some(term) = search {
        let pattern = format!("%{}%", term);
        let phone_pattern = format!("%{}%", search_phone.unwrap_or(term));
        qb.push(" AND (full_name ILIKE ")
            .push_bind(pattern.clone())
            .push(" OR notes ILIKE ")
            .push_bind(pattern)
            .push(" OR phone ILIKE ")
            .push_bind(phone_pattern)
            .push(")");
    }
}

fn map_unique_customer_err(err: sqlx::Error) -> AppError {
    if let sqlx::Error::Database(ref db_err) = err {
        let code = db_err.code().as_deref().unwrap_or("").to_string();
        let msg = db_err.message().to_lowercase();
        if code == "23505" || msg.contains("unique constraint") {
            return AppError::Conflict("Số điện thoại khách hàng đã tồn tại.".to_string());
        }
    }
    AppError::Database(err)
}
