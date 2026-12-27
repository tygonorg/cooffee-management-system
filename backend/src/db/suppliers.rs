use std::collections::HashMap;

use chrono::{Duration, Utc};
use sqlx::{Postgres, QueryBuilder, Sqlite, Transaction};
use uuid::Uuid;

use crate::{
    db::{DbPool, finance, time},
    error::{AppError, AppResult},
    models::{
        CancelPurchaseOrderRequest, CreatePurchaseOrderRequest, CreateSupplierPaymentRequest,
        CreateSupplierRequest, ListPurchaseOrdersQuery, ListSuppliersQuery,
        PayablesSummaryResponse, PurchaseOrderDetail, PurchaseOrderItemRow, PurchaseOrderListItem,
        PurchaseOrderListResponse, PurchaseOrderRow, ReceivePurchaseOrderRequest, Supplier,
        SupplierDetail, SupplierIngredientRow, SupplierPayableItem, SupplierPaymentRow,
        UpdateSupplierIngredientsRequest, UpdateSupplierRequest, compute_wac,
        fund_source_to_account_code, round_qty_3dp, validate_fund_source, validate_payment_method,
        validate_po_payment_status, validate_po_status,
    },
};

const PO_SELECT_BASE: &str = "
    SELECT po.id, po.po_number, po.supplier_id,
           s.code AS supplier_code, s.name AS supplier_name,
           s.bank_bin AS supplier_bank_bin,
           s.bank_account_no AS supplier_bank_account_no,
           s.bank_account_name AS supplier_bank_account_name,
           po.status, po.payment_status, po.subtotal, po.discount_amount,
           po.vat_amount, po.total_amount, po.paid_amount, po.due_date,
           po.received_at, po.notes,
           po.created_by, u1.full_name AS created_by_name,
           po.received_by, u2.full_name AS received_by_name,
           po.created_at, po.updated_at
    FROM purchase_orders po
    INNER JOIN suppliers s ON s.id = po.supplier_id
    LEFT JOIN users u1 ON u1.id = po.created_by
    LEFT JOIN users u2 ON u2.id = po.received_by
";

impl DbPool {
    // ------------------------------------------------------------------
    // Suppliers CRUD
    // ------------------------------------------------------------------
    pub async fn list_suppliers(&self, query: &ListSuppliersQuery) -> AppResult<Vec<Supplier>> {
        let is_active_filter = parse_optional_bool(query.is_active.as_deref())?;
        let search_needle = query
            .search
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_lowercase);

        let rows = match self {
            Self::Sqlite(pool) => {
                let mut qb: QueryBuilder<Sqlite> = QueryBuilder::new(
                    "SELECT id, code, name, contact_name, phone, email, address,
                            bank_bin, bank_account_no, bank_account_name,
                            payment_term_days, notes, is_active, created_at, updated_at
                     FROM suppliers WHERE 1=1",
                );
                if let Some(active) = is_active_filter {
                    qb.push(" AND is_active = ").push_bind(if active { 1 } else { 0 });
                }
                qb.push(" ORDER BY code ASC, name ASC");
                let all = qb.build_query_as::<Supplier>().fetch_all(pool).await?;
                if let Some(needle) = search_needle {
                    all.into_iter()
                        .filter(|s| {
                            s.code.to_lowercase().contains(&needle)
                                || s.name.to_lowercase().contains(&needle)
                                || s.contact_name.to_lowercase().contains(&needle)
                                || s.phone.to_lowercase().contains(&needle)
                        })
                        .collect()
                } else {
                    all
                }
            }
            Self::Postgres(pool) => {
                let mut qb: QueryBuilder<Postgres> = QueryBuilder::new(
                    "SELECT id, code, name, contact_name, phone, email, address,
                            bank_bin, bank_account_no, bank_account_name,
                            payment_term_days, notes, is_active, created_at, updated_at
                     FROM suppliers WHERE 1=1",
                );
                if let Some(active) = is_active_filter {
                    qb.push(" AND is_active = ").push_bind(active);
                }
                if let Some(term) = query.search.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                    let pattern = format!("%{}%", term);
                    qb.push(" AND (code ILIKE ")
                        .push_bind(pattern.clone())
                        .push(" OR name ILIKE ")
                        .push_bind(pattern.clone())
                        .push(" OR contact_name ILIKE ")
                        .push_bind(pattern.clone())
                        .push(" OR phone ILIKE ")
                        .push_bind(pattern)
                        .push(")");
                }
                qb.push(" ORDER BY code ASC, name ASC");
                qb.build_query_as::<Supplier>().fetch_all(pool).await?
            }
        };
        Ok(rows)
    }

    pub async fn get_supplier_row(&self, id: &str) -> AppResult<Supplier> {
        let row = match self {
            Self::Sqlite(pool) => {
                sqlx::query_as::<_, Supplier>(
                    "SELECT id, code, name, contact_name, phone, email, address,
                            bank_bin, bank_account_no, bank_account_name,
                            payment_term_days, notes, is_active, created_at, updated_at
                     FROM suppliers WHERE id = ?",
                )
                .bind(id)
                .fetch_optional(pool)
                .await?
            }
            Self::Postgres(pool) => {
                sqlx::query_as::<_, Supplier>(
                    "SELECT id, code, name, contact_name, phone, email, address,
                            bank_bin, bank_account_no, bank_account_name,
                            payment_term_days, notes, is_active, created_at, updated_at
                     FROM suppliers WHERE id = $1",
                )
                .bind(id)
                .fetch_optional(pool)
                .await?
            }
        };
        row.ok_or(AppError::NotFound)
    }

    pub async fn get_supplier_detail(
        &self,
        id: &str,
        default_timezone: &str,
    ) -> AppResult<SupplierDetail> {
        let supplier = self.get_supplier_row(id).await?;
        let settings = self.get_store_settings(default_timezone).await?;
        let today = time::local_today(&settings.timezone)
            .format("%Y-%m-%d")
            .to_string();

        let (ingredients, po_stats) = match self {
            Self::Sqlite(pool) => {
                let ings = sqlx::query_as::<_, SupplierIngredientRow>(
                    "SELECT si.supplier_id, si.ingredient_id,
                            i.sku AS ingredient_sku, i.name AS ingredient_name,
                            i.purchase_unit, i.base_unit, i.conversion_factor,
                            si.last_unit_price, si.lead_time_days, si.notes, si.updated_at
                     FROM supplier_ingredients si
                     INNER JOIN ingredients i ON i.id = si.ingredient_id
                     WHERE si.supplier_id = ?
                     ORDER BY i.name ASC",
                )
                .bind(id)
                .fetch_all(pool)
                .await?;

                let stats: Vec<(String, i64, i64, Option<String>)> = sqlx::query_as(
                    "SELECT payment_status, total_amount, paid_amount, due_date
                     FROM purchase_orders
                     WHERE supplier_id = ? AND status = 'received'",
                )
                .bind(id)
                .fetch_all(pool)
                .await?;
                (ings, stats)
            }
            Self::Postgres(pool) => {
                let ings = sqlx::query_as::<_, SupplierIngredientRow>(
                    "SELECT si.supplier_id, si.ingredient_id,
                            i.sku AS ingredient_sku, i.name AS ingredient_name,
                            i.purchase_unit, i.base_unit, i.conversion_factor,
                            si.last_unit_price, si.lead_time_days, si.notes, si.updated_at
                     FROM supplier_ingredients si
                     INNER JOIN ingredients i ON i.id = si.ingredient_id
                     WHERE si.supplier_id = $1
                     ORDER BY i.name ASC",
                )
                .bind(id)
                .fetch_all(pool)
                .await?;

                let stats: Vec<(String, i64, i64, Option<String>)> = sqlx::query_as(
                    "SELECT payment_status, total_amount, paid_amount, due_date
                     FROM purchase_orders
                     WHERE supplier_id = $1 AND status = 'received'",
                )
                .bind(id)
                .fetch_all(pool)
                .await?;
                (ings, stats)
            }
        };

        let mut total_orders_count: i64 = 0;
        let mut unpaid_po_count: i64 = 0;
        let mut overdue_po_count: i64 = 0;
        let mut total_purchased_amount: i64 = 0;
        let mut total_paid_amount: i64 = 0;

        for (pay_status, total_amt, paid_amt, due_date) in po_stats {
            total_orders_count += 1;
            total_purchased_amount = total_purchased_amount.saturating_add(total_amt);
            total_paid_amount = total_paid_amount.saturating_add(paid_amt);
            let rem = total_amt.saturating_sub(paid_amt);
            if pay_status != "paid" && rem > 0 {
                unpaid_po_count += 1;
                if due_date.as_deref().map(|d| d < today.as_str()).unwrap_or(false) {
                    overdue_po_count += 1;
                }
            }
        }

        let outstanding_balance = total_purchased_amount.saturating_sub(total_paid_amount);

        Ok(SupplierDetail {
            supplier,
            ingredients,
            total_orders_count,
            unpaid_po_count,
            overdue_po_count,
            total_purchased_amount,
            total_paid_amount,
            outstanding_balance,
        })
    }

    pub async fn create_supplier(&self, req: CreateSupplierRequest) -> AppResult<Supplier> {
        let code = req.code.trim().to_uppercase();
        let name = req.name.trim().to_string();
        if code.is_empty() || name.is_empty() {
            return Err(AppError::BadRequest(
                "Mã và tên nhà cung cấp không được để trống.".to_string(),
            ));
        }
        if req.payment_term_days < 0 {
            return Err(AppError::BadRequest(
                "Số ngày công nợ không được âm.".to_string(),
            ));
        }

        let now = Utc::now();
        let supplier = Supplier {
            id: Uuid::new_v4().to_string(),
            code,
            name,
            contact_name: req.contact_name.trim().to_string(),
            phone: req.phone.trim().to_string(),
            email: req.email.trim().to_string(),
            address: req.address.trim().to_string(),
            bank_bin: req.bank_bin.trim().to_string(),
            bank_account_no: req.bank_account_no.trim().replace(' ', ""),
            bank_account_name: req.bank_account_name.trim().to_uppercase(),
            payment_term_days: req.payment_term_days,
            notes: req.notes.trim().to_string(),
            is_active: req.is_active,
            created_at: now,
            updated_at: now,
        };

        let result = match self {
            Self::Sqlite(pool) => {
                sqlx::query(
                    "INSERT INTO suppliers (
                        id, code, name, contact_name, phone, email, address,
                        bank_bin, bank_account_no, bank_account_name,
                        payment_term_days, notes, is_active, created_at, updated_at
                    ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                )
                .bind(&supplier.id)
                .bind(&supplier.code)
                .bind(&supplier.name)
                .bind(&supplier.contact_name)
                .bind(&supplier.phone)
                .bind(&supplier.email)
                .bind(&supplier.address)
                .bind(&supplier.bank_bin)
                .bind(&supplier.bank_account_no)
                .bind(&supplier.bank_account_name)
                .bind(supplier.payment_term_days)
                .bind(&supplier.notes)
                .bind(supplier.is_active)
                .bind(supplier.created_at)
                .bind(supplier.updated_at)
                .execute(pool)
                .await
                .map(|_| ())
            }
            Self::Postgres(pool) => {
                sqlx::query(
                    "INSERT INTO suppliers (
                        id, code, name, contact_name, phone, email, address,
                        bank_bin, bank_account_no, bank_account_name,
                        payment_term_days, notes, is_active, created_at, updated_at
                    ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15)",
                )
                .bind(&supplier.id)
                .bind(&supplier.code)
                .bind(&supplier.name)
                .bind(&supplier.contact_name)
                .bind(&supplier.phone)
                .bind(&supplier.email)
                .bind(&supplier.address)
                .bind(&supplier.bank_bin)
                .bind(&supplier.bank_account_no)
                .bind(&supplier.bank_account_name)
                .bind(supplier.payment_term_days)
                .bind(&supplier.notes)
                .bind(supplier.is_active)
                .bind(supplier.created_at)
                .bind(supplier.updated_at)
                .execute(pool)
                .await
                .map(|_| ())
            }
        };

        if let Err(err) = result {
            if is_unique_violation(&err) {
                return Err(AppError::Conflict(format!(
                    "Mã nhà cung cấp '{}' đã tồn tại.",
                    supplier.code
                )));
            }
            return Err(err.into());
        }

        Ok(supplier)
    }

    pub async fn update_supplier(
        &self,
        id: &str,
        req: UpdateSupplierRequest,
    ) -> AppResult<Supplier> {
        let mut s = self.get_supplier_row(id).await?;
        if let Some(code) = req.code {
            let trimmed = code.trim().to_uppercase();
            if trimmed.is_empty() {
                return Err(AppError::BadRequest(
                    "Mã nhà cung cấp không được để trống.".to_string(),
                ));
            }
            s.code = trimmed;
        }
        if let Some(name) = req.name {
            let trimmed = name.trim().to_string();
            if trimmed.is_empty() {
                return Err(AppError::BadRequest(
                    "Tên nhà cung cấp không được để trống.".to_string(),
                ));
            }
            s.name = trimmed;
        }
        if let Some(v) = req.contact_name {
            s.contact_name = v.trim().to_string();
        }
        if let Some(v) = req.phone {
            s.phone = v.trim().to_string();
        }
        if let Some(v) = req.email {
            s.email = v.trim().to_string();
        }
        if let Some(v) = req.address {
            s.address = v.trim().to_string();
        }
        if let Some(v) = req.bank_bin {
            s.bank_bin = v.trim().to_string();
        }
        if let Some(v) = req.bank_account_no {
            s.bank_account_no = v.trim().replace(' ', "");
        }
        if let Some(v) = req.bank_account_name {
            s.bank_account_name = v.trim().to_uppercase();
        }
        if let Some(days) = req.payment_term_days {
            if days < 0 {
                return Err(AppError::BadRequest(
                    "Số ngày công nợ không được âm.".to_string(),
                ));
            }
            s.payment_term_days = days;
        }
        if let Some(v) = req.notes {
            s.notes = v.trim().to_string();
        }
        if let Some(v) = req.is_active {
            s.is_active = v;
        }
        s.updated_at = Utc::now();

        let result = match self {
            Self::Sqlite(pool) => {
                sqlx::query(
                    "UPDATE suppliers
                     SET code = ?, name = ?, contact_name = ?, phone = ?, email = ?, address = ?,
                         bank_bin = ?, bank_account_no = ?, bank_account_name = ?,
                         payment_term_days = ?, notes = ?, is_active = ?, updated_at = ?
                     WHERE id = ?",
                )
                .bind(&s.code)
                .bind(&s.name)
                .bind(&s.contact_name)
                .bind(&s.phone)
                .bind(&s.email)
                .bind(&s.address)
                .bind(&s.bank_bin)
                .bind(&s.bank_account_no)
                .bind(&s.bank_account_name)
                .bind(s.payment_term_days)
                .bind(&s.notes)
                .bind(s.is_active)
                .bind(s.updated_at)
                .bind(&s.id)
                .execute(pool)
                .await
                .map(|_| ())
            }
            Self::Postgres(pool) => {
                sqlx::query(
                    "UPDATE suppliers
                     SET code = $1, name = $2, contact_name = $3, phone = $4, email = $5, address = $6,
                         bank_bin = $7, bank_account_no = $8, bank_account_name = $9,
                         payment_term_days = $10, notes = $11, is_active = $12, updated_at = $13
                     WHERE id = $14",
                )
                .bind(&s.code)
                .bind(&s.name)
                .bind(&s.contact_name)
                .bind(&s.phone)
                .bind(&s.email)
                .bind(&s.address)
                .bind(&s.bank_bin)
                .bind(&s.bank_account_no)
                .bind(&s.bank_account_name)
                .bind(s.payment_term_days)
                .bind(&s.notes)
                .bind(s.is_active)
                .bind(s.updated_at)
                .bind(&s.id)
                .execute(pool)
                .await
                .map(|_| ())
            }
        };

        if let Err(err) = result {
            if is_unique_violation(&err) {
                return Err(AppError::Conflict(format!(
                    "Mã nhà cung cấp '{}' đã tồn tại.",
                    s.code
                )));
            }
            return Err(err.into());
        }

        Ok(s)
    }

    pub async fn update_supplier_ingredients(
        &self,
        supplier_id: &str,
        req: UpdateSupplierIngredientsRequest,
        default_timezone: &str,
    ) -> AppResult<SupplierDetail> {
        let _ = self.get_supplier_row(supplier_id).await?;
        for item in &req.items {
            if item.last_unit_price < 0 {
                return Err(AppError::BadRequest(
                    "Đơn giá nhập theo NCC không được âm.".to_string(),
                ));
            }
            if item.lead_time_days < 0 {
                return Err(AppError::BadRequest(
                    "Thời gian giao hàng (lead time) không được âm.".to_string(),
                ));
            }
            let _ = self.get_ingredient_row(&item.ingredient_id).await.map_err(|_| {
                AppError::BadRequest(format!("Không tìm thấy nguyên liệu '{}'.", item.ingredient_id))
            })?;
        }

        let now = Utc::now();
        match self {
            Self::Sqlite(pool) => {
                let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
                sqlx::query("DELETE FROM supplier_ingredients WHERE supplier_id = ?")
                    .bind(supplier_id)
                    .execute(&mut *tx)
                    .await?;
                for item in &req.items {
                    sqlx::query(
                        "INSERT INTO supplier_ingredients (
                            supplier_id, ingredient_id, last_unit_price, lead_time_days, notes, updated_at
                        ) VALUES (?, ?, ?, ?, ?, ?)
                        ON CONFLICT (supplier_id, ingredient_id) DO UPDATE SET
                            last_unit_price = excluded.last_unit_price,
                            lead_time_days = excluded.lead_time_days,
                            notes = excluded.notes,
                            updated_at = excluded.updated_at",
                    )
                    .bind(supplier_id)
                    .bind(&item.ingredient_id)
                    .bind(item.last_unit_price)
                    .bind(item.lead_time_days)
                    .bind(item.notes.trim())
                    .bind(now)
                    .execute(&mut *tx)
                    .await?;
                }
                tx.commit().await?;
            }
            Self::Postgres(pool) => {
                let mut tx = pool.begin().await?;
                sqlx::query("DELETE FROM supplier_ingredients WHERE supplier_id = $1")
                    .bind(supplier_id)
                    .execute(&mut *tx)
                    .await?;
                for item in &req.items {
                    sqlx::query(
                        "INSERT INTO supplier_ingredients (
                            supplier_id, ingredient_id, last_unit_price, lead_time_days, notes, updated_at
                        ) VALUES ($1, $2, $3, $4, $5, $6)
                        ON CONFLICT (supplier_id, ingredient_id) DO UPDATE SET
                            last_unit_price = excluded.last_unit_price,
                            lead_time_days = excluded.lead_time_days,
                            notes = excluded.notes,
                            updated_at = excluded.updated_at",
                    )
                    .bind(supplier_id)
                    .bind(&item.ingredient_id)
                    .bind(item.last_unit_price)
                    .bind(item.lead_time_days)
                    .bind(item.notes.trim())
                    .bind(now)
                    .execute(&mut *tx)
                    .await?;
                }
                tx.commit().await?;
            }
        }

        self.get_supplier_detail(supplier_id, default_timezone).await
    }

    pub async fn get_payables_summary(
        &self,
        default_timezone: &str,
    ) -> AppResult<PayablesSummaryResponse> {
        let settings = self.get_store_settings(default_timezone).await?;
        let today = time::local_today(&settings.timezone)
            .format("%Y-%m-%d")
            .to_string();

        let suppliers = self.list_suppliers(&ListSuppliersQuery::default()).await?;
        let po_rows: Vec<(String, String, i64, i64, Option<String>)> = match self {
            Self::Sqlite(pool) => {
                sqlx::query_as(
                    "SELECT supplier_id, payment_status, total_amount, paid_amount, due_date
                     FROM purchase_orders WHERE status = 'received'",
                )
                .fetch_all(pool)
                .await?
            }
            Self::Postgres(pool) => {
                sqlx::query_as(
                    "SELECT supplier_id, payment_status, total_amount, paid_amount, due_date
                     FROM purchase_orders WHERE status = 'received'",
                )
                .fetch_all(pool)
                .await?
            }
        };

        let mut agg: HashMap<String, (i64, i64, i64, i64, i64, i64, Option<String>)> = HashMap::new();
        for (sid, pay_status, total_amt, paid_amt, due_date) in po_rows {
            let entry = agg.entry(sid).or_insert((0, 0, 0, 0, 0, 0, None));
            entry.0 += 1;
            entry.3 = entry.3.saturating_add(total_amt);
            entry.4 = entry.4.saturating_add(paid_amt);
            let rem = total_amt.saturating_sub(paid_amt);
            if pay_status != "paid" && rem > 0 {
                entry.1 += 1;
                if let Some(ref d) = due_date {
                    if d < &today {
                        entry.2 += 1;
                        entry.5 = entry.5.saturating_add(rem);
                    }
                    let replace = entry.6.as_ref().map(|cur| d < cur).unwrap_or(true);
                    if replace {
                        entry.6 = Some(d.clone());
                    }
                }
            }
        }

        let mut total_outstanding: i64 = 0;
        let mut total_overdue: i64 = 0;
        let mut total_unpaid_po_count: i64 = 0;
        let mut total_overdue_po_count: i64 = 0;

        let mut items: Vec<SupplierPayableItem> = suppliers
            .into_iter()
            .map(|s| {
                let (
                    total_po_count,
                    unpaid_po_count,
                    overdue_po_count,
                    total_amount,
                    paid_amount,
                    overdue_amount,
                    earliest_due_date,
                ) = agg.remove(&s.id).unwrap_or((0, 0, 0, 0, 0, 0, None));
                let outstanding_balance = total_amount.saturating_sub(paid_amount);
                total_outstanding = total_outstanding.saturating_add(outstanding_balance);
                total_overdue = total_overdue.saturating_add(overdue_amount);
                total_unpaid_po_count += unpaid_po_count;
                total_overdue_po_count += overdue_po_count;

                SupplierPayableItem {
                    supplier_id: s.id,
                    supplier_code: s.code,
                    supplier_name: s.name,
                    bank_bin: s.bank_bin,
                    bank_account_no: s.bank_account_no,
                    bank_account_name: s.bank_account_name,
                    payment_term_days: s.payment_term_days,
                    total_po_count,
                    unpaid_po_count,
                    overdue_po_count,
                    total_amount,
                    paid_amount,
                    outstanding_balance,
                    overdue_amount,
                    earliest_due_date,
                }
            })
            .collect();

        items.sort_by(|a, b| {
            b.outstanding_balance
                .cmp(&a.outstanding_balance)
                .then_with(|| a.supplier_code.cmp(&b.supplier_code))
        });

        Ok(PayablesSummaryResponse {
            today,
            total_outstanding,
            total_overdue,
            total_unpaid_po_count,
            total_overdue_po_count,
            suppliers: items,
        })
    }

    // ------------------------------------------------------------------
    // Purchase Orders
    // ------------------------------------------------------------------
    pub async fn list_purchase_orders(
        &self,
        query: &ListPurchaseOrdersQuery,
        default_timezone: &str,
    ) -> AppResult<PurchaseOrderListResponse> {
        let settings = self.get_store_settings(default_timezone).await?;
        let today = time::local_today(&settings.timezone)
            .format("%Y-%m-%d")
            .to_string();

        let page = query.page.unwrap_or(1).max(1);
        let page_size = query.page_size.unwrap_or(20).clamp(1, 100);
        let offset = (page - 1).saturating_mul(page_size);

        let status_filter = match query.status.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(s) => Some(validate_po_status(s)?),
            None => None,
        };
        let pay_status_filter = match query
            .payment_status
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(s) => Some(validate_po_payment_status(s)?),
            None => None,
        };
        let overdue_only = parse_optional_bool(query.overdue_only.as_deref())?.unwrap_or(false);
        let search_needle = query
            .search
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_lowercase);

        let rows = match self {
            Self::Sqlite(pool) => {
                let mut qb: QueryBuilder<Sqlite> = QueryBuilder::new(PO_SELECT_BASE);
                qb.push(" WHERE 1=1");
                if let Some(ref sid) = query.supplier_id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                    qb.push(" AND po.supplier_id = ").push_bind(*sid);
                }
                if let Some(ref st) = status_filter {
                    qb.push(" AND po.status = ").push_bind(st);
                }
                if let Some(ref ps) = pay_status_filter {
                    qb.push(" AND po.payment_status = ").push_bind(ps);
                }
                qb.push(" ORDER BY po.created_at DESC, po.po_number DESC");
                qb.build_query_as::<PurchaseOrderRow>()
                    .fetch_all(pool)
                    .await?
            }
            Self::Postgres(pool) => {
                let mut qb: QueryBuilder<Postgres> = QueryBuilder::new(PO_SELECT_BASE);
                qb.push(" WHERE 1=1");
                if let Some(ref sid) = query.supplier_id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                    qb.push(" AND po.supplier_id = ").push_bind(*sid);
                }
                if let Some(ref st) = status_filter {
                    qb.push(" AND po.status = ").push_bind(st);
                }
                if let Some(ref ps) = pay_status_filter {
                    qb.push(" AND po.payment_status = ").push_bind(ps);
                }
                qb.push(" ORDER BY po.created_at DESC, po.po_number DESC");
                qb.build_query_as::<PurchaseOrderRow>()
                    .fetch_all(pool)
                    .await?
            }
        };

        let filtered: Vec<PurchaseOrderRow> = rows
            .into_iter()
            .filter(|po| {
                let rem = po.total_amount.saturating_sub(po.paid_amount);
                let is_overdue = po.status == "received"
                    && po.payment_status != "paid"
                    && rem > 0
                    && po
                        .due_date
                        .as_deref()
                        .map(|d| d < today.as_str())
                        .unwrap_or(false);
                if overdue_only && !is_overdue {
                    return false;
                }
                if let Some(ref needle) = search_needle {
                    return po.po_number.to_lowercase().contains(needle)
                        || po.supplier_name.to_lowercase().contains(needle)
                        || po.supplier_code.to_lowercase().contains(needle)
                        || po.notes.to_lowercase().contains(needle);
                }
                true
            })
            .collect();

        let total = filtered.len() as i64;
        let start = usize::try_from(offset).unwrap_or(usize::MAX);
        let limit = usize::try_from(page_size).unwrap_or(0);
        let page_rows: Vec<PurchaseOrderRow> = filtered.into_iter().skip(start).take(limit).collect();

        let mut item_counts: HashMap<String, i64> = HashMap::new();
        if !page_rows.is_empty() {
            let ids: Vec<String> = page_rows.iter().map(|r| r.id.clone()).collect();
            match self {
                Self::Sqlite(pool) => {
                    let mut qb: QueryBuilder<Sqlite> = QueryBuilder::new(
                        "SELECT purchase_order_id, CAST(COUNT(*) AS BIGINT) FROM purchase_order_items WHERE purchase_order_id IN (",
                    );
                    let mut sep = qb.separated(", ");
                    for id in &ids {
                        sep.push_bind(id);
                    }
                    sep.push_unseparated(") GROUP BY purchase_order_id");
                    for (pid, cnt) in qb.build_query_as::<(String, i64)>().fetch_all(pool).await? {
                        item_counts.insert(pid, cnt);
                    }
                }
                Self::Postgres(pool) => {
                    let mut qb: QueryBuilder<Postgres> = QueryBuilder::new(
                        "SELECT purchase_order_id, CAST(COUNT(*) AS BIGINT) FROM purchase_order_items WHERE purchase_order_id IN (",
                    );
                    let mut sep = qb.separated(", ");
                    for id in &ids {
                        sep.push_bind(id);
                    }
                    sep.push_unseparated(") GROUP BY purchase_order_id");
                    for (pid, cnt) in qb.build_query_as::<(String, i64)>().fetch_all(pool).await? {
                        item_counts.insert(pid, cnt);
                    }
                }
            }
        }

        let items = page_rows
            .into_iter()
            .map(|po| {
                let remaining_amount = po.total_amount.saturating_sub(po.paid_amount);
                let is_overdue = po.status == "received"
                    && po.payment_status != "paid"
                    && remaining_amount > 0
                    && po
                        .due_date
                        .as_deref()
                        .map(|d| d < today.as_str())
                        .unwrap_or(false);
                let item_count = item_counts.get(&po.id).copied().unwrap_or(0);
                PurchaseOrderListItem {
                    po,
                    remaining_amount,
                    is_overdue,
                    item_count,
                }
            })
            .collect();

        let total_pages = if total == 0 {
            1
        } else {
            (total + page_size - 1) / page_size
        };

        Ok(PurchaseOrderListResponse {
            items,
            total,
            page,
            page_size,
            total_pages,
        })
    }

    pub async fn get_purchase_order_detail(
        &self,
        id: &str,
        default_timezone: &str,
    ) -> AppResult<PurchaseOrderDetail> {
        let settings = self.get_store_settings(default_timezone).await?;
        let today = time::local_today(&settings.timezone)
            .format("%Y-%m-%d")
            .to_string();

        let (po, items, payments) = match self {
            Self::Sqlite(pool) => {
                let sql = format!("{} WHERE po.id = ?", PO_SELECT_BASE);
                let po = sqlx::query_as::<_, PurchaseOrderRow>(&sql)
                    .bind(id)
                    .fetch_optional(pool)
                    .await?
                    .ok_or(AppError::NotFound)?;

                let items = sqlx::query_as::<_, PurchaseOrderItemRow>(
                    "SELECT poi.id, poi.purchase_order_id, poi.ingredient_id,
                            i.sku AS ingredient_sku, i.name AS ingredient_name,
                            i.purchase_unit, i.base_unit,
                            poi.quantity_in_purchase_unit, poi.conversion_factor_snapshot,
                            poi.base_quantity, poi.unit_price, poi.line_total,
                            poi.batch_number, poi.expiry_date
                     FROM purchase_order_items poi
                     INNER JOIN ingredients i ON i.id = poi.ingredient_id
                     WHERE poi.purchase_order_id = ?
                     ORDER BY i.name ASC, poi.id ASC",
                )
                .bind(id)
                .fetch_all(pool)
                .await?;

                let payments = sqlx::query_as::<_, SupplierPaymentRow>(
                    "SELECT sp.id, sp.purchase_order_id, sp.supplier_id, sp.amount,
                            sp.payment_method, sp.fund_source, sp.reference_code,
                            sp.note, sp.paid_by, u.full_name AS paid_by_name, sp.paid_at
                     FROM supplier_payments sp
                     LEFT JOIN users u ON u.id = sp.paid_by
                     WHERE sp.purchase_order_id = ?
                     ORDER BY sp.paid_at ASC, sp.id ASC",
                )
                .bind(id)
                .fetch_all(pool)
                .await?;

                (po, items, payments)
            }
            Self::Postgres(pool) => {
                let sql = format!("{} WHERE po.id = $1", PO_SELECT_BASE);
                let po = sqlx::query_as::<_, PurchaseOrderRow>(&sql)
                    .bind(id)
                    .fetch_optional(pool)
                    .await?
                    .ok_or(AppError::NotFound)?;

                let items = sqlx::query_as::<_, PurchaseOrderItemRow>(
                    "SELECT poi.id, poi.purchase_order_id, poi.ingredient_id,
                            i.sku AS ingredient_sku, i.name AS ingredient_name,
                            i.purchase_unit, i.base_unit,
                            poi.quantity_in_purchase_unit, poi.conversion_factor_snapshot,
                            poi.base_quantity, poi.unit_price, poi.line_total,
                            poi.batch_number, poi.expiry_date
                     FROM purchase_order_items poi
                     INNER JOIN ingredients i ON i.id = poi.ingredient_id
                     WHERE poi.purchase_order_id = $1
                     ORDER BY i.name ASC, poi.id ASC",
                )
                .bind(id)
                .fetch_all(pool)
                .await?;

                let payments = sqlx::query_as::<_, SupplierPaymentRow>(
                    "SELECT sp.id, sp.purchase_order_id, sp.supplier_id, sp.amount,
                            sp.payment_method, sp.fund_source, sp.reference_code,
                            sp.note, sp.paid_by, u.full_name AS paid_by_name, sp.paid_at
                     FROM supplier_payments sp
                     LEFT JOIN users u ON u.id = sp.paid_by
                     WHERE sp.purchase_order_id = $1
                     ORDER BY sp.paid_at ASC, sp.id ASC",
                )
                .bind(id)
                .fetch_all(pool)
                .await?;

                (po, items, payments)
            }
        };

        let remaining_amount = po.total_amount.saturating_sub(po.paid_amount);
        let is_overdue = po.status == "received"
            && po.payment_status != "paid"
            && remaining_amount > 0
            && po
                .due_date
                .as_deref()
                .map(|d| d < today.as_str())
                .unwrap_or(false);

        Ok(PurchaseOrderDetail {
            po,
            remaining_amount,
            is_overdue,
            items,
            payments,
        })
    }

    pub async fn create_purchase_order(
        &self,
        req: CreatePurchaseOrderRequest,
        actor_id: &str,
        default_timezone: &str,
    ) -> AppResult<PurchaseOrderDetail> {
        if req.items.is_empty() {
            return Err(AppError::BadRequest(
                "Phiếu nhập hàng phải có ít nhất 1 nguyên liệu.".to_string(),
            ));
        }
        if req.discount_amount < 0 || req.vat_amount < 0 {
            return Err(AppError::BadRequest(
                "Chiết khấu và VAT không được âm.".to_string(),
            ));
        }
        let supplier = self.get_supplier_row(&req.supplier_id).await.map_err(|_| {
            AppError::BadRequest("Không tìm thấy nhà cung cấp đã chọn.".to_string())
        })?;
        let due_date = normalize_optional_date(req.due_date.as_deref())?;

        struct PreparedPoLine {
            ingredient_id: String,
            qty_purchase: f64,
            factor: f64,
            base_qty: f64,
            unit_price: i64,
            line_total: i64,
            batch_number: String,
            expiry_date: Option<String>,
        }

        let mut lines = Vec::with_capacity(req.items.len());
        let mut subtotal: i64 = 0;
        for item in &req.items {
            if !item.quantity_in_purchase_unit.is_finite() || item.quantity_in_purchase_unit <= 0.0 {
                return Err(AppError::BadRequest(
                    "Số lượng nhập phải lớn hơn 0.".to_string(),
                ));
            }
            if item.unit_price < 0 {
                return Err(AppError::BadRequest(
                    "Đơn giá nhập không được âm.".to_string(),
                ));
            }
            let expiry_date = normalize_optional_date(item.expiry_date.as_deref())?;
            let ing = self
                .get_ingredient_row(&item.ingredient_id)
                .await
                .map_err(|_| {
                    AppError::BadRequest(format!(
                        "Không tìm thấy nguyên liệu '{}'.",
                        item.ingredient_id
                    ))
                })?;
            let base_qty = round_qty_3dp(item.quantity_in_purchase_unit * ing.conversion_factor);
            let line_total = (item.quantity_in_purchase_unit * item.unit_price as f64).round() as i64;
            subtotal = subtotal.saturating_add(line_total);
            lines.push(PreparedPoLine {
                ingredient_id: ing.id,
                qty_purchase: item.quantity_in_purchase_unit,
                factor: ing.conversion_factor,
                base_qty,
                unit_price: item.unit_price,
                line_total,
                batch_number: item.batch_number.trim().to_string(),
                expiry_date,
            });
        }

        if req.discount_amount > subtotal {
            return Err(AppError::BadRequest(
                "Chiết khấu phiếu nhập không được lớn hơn tạm tính.".to_string(),
            ));
        }
        let total_amount = subtotal
            .saturating_sub(req.discount_amount)
            .saturating_add(req.vat_amount);

        let settings = self.get_store_settings(default_timezone).await?;
        let now = Utc::now();
        let prefix = time::format_po_date_prefix(now, &settings.timezone);
        let po_id = Uuid::new_v4().to_string();

        match self {
            Self::Sqlite(pool) => {
                let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
                let po_number = next_po_number_sqlite(&mut tx, &prefix).await?;
                sqlx::query(
                    "INSERT INTO purchase_orders (
                        id, po_number, supplier_id, status, payment_status,
                        subtotal, discount_amount, vat_amount, total_amount, paid_amount,
                        due_date, notes, created_by, created_at, updated_at
                    ) VALUES (?, ?, ?, 'draft', 'unpaid', ?, ?, ?, ?, 0, ?, ?, ?, ?, ?)",
                )
                .bind(&po_id)
                .bind(&po_number)
                .bind(&supplier.id)
                .bind(subtotal)
                .bind(req.discount_amount)
                .bind(req.vat_amount)
                .bind(total_amount)
                .bind(&due_date)
                .bind(req.notes.trim())
                .bind(actor_id)
                .bind(now)
                .bind(now)
                .execute(&mut *tx)
                .await?;

                for line in &lines {
                    sqlx::query(
                        "INSERT INTO purchase_order_items (
                            id, purchase_order_id, ingredient_id, quantity_in_purchase_unit,
                            conversion_factor_snapshot, base_quantity, unit_price, line_total,
                            batch_number, expiry_date
                        ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                    )
                    .bind(Uuid::new_v4().to_string())
                    .bind(&po_id)
                    .bind(&line.ingredient_id)
                    .bind(line.qty_purchase)
                    .bind(line.factor)
                    .bind(line.base_qty)
                    .bind(line.unit_price)
                    .bind(line.line_total)
                    .bind(&line.batch_number)
                    .bind(&line.expiry_date)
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
                let po_number = next_po_number_pg(&mut tx, &prefix).await?;
                sqlx::query(
                    "INSERT INTO purchase_orders (
                        id, po_number, supplier_id, status, payment_status,
                        subtotal, discount_amount, vat_amount, total_amount, paid_amount,
                        due_date, notes, created_by, created_at, updated_at
                    ) VALUES ($1, $2, $3, 'draft', 'unpaid', $4, $5, $6, $7, 0, $8, $9, $10, $11, $12)",
                )
                .bind(&po_id)
                .bind(&po_number)
                .bind(&supplier.id)
                .bind(subtotal)
                .bind(req.discount_amount)
                .bind(req.vat_amount)
                .bind(total_amount)
                .bind(&due_date)
                .bind(req.notes.trim())
                .bind(actor_id)
                .bind(now)
                .bind(now)
                .execute(&mut *tx)
                .await?;

                for line in &lines {
                    sqlx::query(
                        "INSERT INTO purchase_order_items (
                            id, purchase_order_id, ingredient_id, quantity_in_purchase_unit,
                            conversion_factor_snapshot, base_quantity, unit_price, line_total,
                            batch_number, expiry_date
                        ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
                    )
                    .bind(Uuid::new_v4().to_string())
                    .bind(&po_id)
                    .bind(&line.ingredient_id)
                    .bind(line.qty_purchase)
                    .bind(line.factor)
                    .bind(line.base_qty)
                    .bind(line.unit_price)
                    .bind(line.line_total)
                    .bind(&line.batch_number)
                    .bind(&line.expiry_date)
                    .execute(&mut *tx)
                    .await?;
                }
                tx.commit().await?;
            }
        }

        self.get_purchase_order_detail(&po_id, default_timezone).await
    }

    pub async fn receive_purchase_order(
        &self,
        po_id: &str,
        req: ReceivePurchaseOrderRequest,
        actor_id: &str,
        default_timezone: &str,
    ) -> AppResult<PurchaseOrderDetail> {
        let explicit_due = normalize_optional_date(req.due_date.as_deref())?;
        let initial_pay = match req.initial_payment {
            Some(p) if p.amount > 0 => {
                let method = validate_payment_method(&p.payment_method)?;
                let fund_source = validate_fund_source(&p.fund_source)?;
                Some((
                    p.amount,
                    method,
                    fund_source,
                    p.reference_code.trim().to_string(),
                    p.note.trim().to_string(),
                ))
            }
            Some(p) if p.amount < 0 => {
                return Err(AppError::BadRequest(
                    "Số tiền thanh toán ban đầu không được âm.".to_string(),
                ));
            }
            _ => None,
        };

        let settings = self.get_store_settings(default_timezone).await?;
        let now = Utc::now();
        let today_date = time::local_date_from_utc(now, &settings.timezone);

        match self {
            Self::Sqlite(pool) => {
                let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
                let po: (String, String, String, i64, Option<String>, String, i32) = sqlx::query_as(
                    "SELECT po.po_number, po.supplier_id, po.status, po.total_amount, po.due_date, po.notes, s.payment_term_days
                     FROM purchase_orders po
                     INNER JOIN suppliers s ON s.id = po.supplier_id
                     WHERE po.id = ?",
                )
                .bind(po_id)
                .fetch_optional(&mut *tx)
                .await?
                .ok_or(AppError::NotFound)?;

                let (po_number, supplier_id, status, total_amount, cur_due, cur_notes, term_days) = po;
                if status != "draft" {
                    return Err(AppError::BadRequest(
                        "Chỉ phiếu nhập ở trạng thái nháp (draft) mới được xác nhận nhập kho."
                            .to_string(),
                    ));
                }

                if let Some((pay_amt, _, _, _, _)) = &initial_pay {
                    if *pay_amt > total_amount {
                        return Err(AppError::BadRequest(format!(
                            "Số tiền thanh toán ngay ({}₫) vượt quá tổng phiếu nhập ({}₫).",
                            pay_amt, total_amount
                        )));
                    }
                }

                let items: Vec<(String, f64, i64, i64)> = sqlx::query_as(
                    "SELECT ingredient_id, base_quantity, unit_price, line_total
                     FROM purchase_order_items WHERE purchase_order_id = ? ORDER BY id ASC",
                )
                .bind(po_id)
                .fetch_all(&mut *tx)
                .await?;
                if items.is_empty() {
                    return Err(AppError::BadRequest(
                        "Phiếu nhập không có dòng nguyên liệu nào để nhập kho.".to_string(),
                    ));
                }

                for (ing_id, base_qty, unit_price, line_total) in items {
                    let (old_stock, old_wac, ing_name): (f64, f64, String) = sqlx::query_as(
                        "SELECT current_stock, weighted_avg_cost, name FROM ingredients WHERE id = ?",
                    )
                    .bind(&ing_id)
                    .fetch_one(&mut *tx)
                    .await?;

                    let incoming_cost_per_base = line_total as f64 / base_qty;
                    let new_wac = compute_wac(old_stock, old_wac, base_qty, incoming_cost_per_base);
                    let new_stock = round_qty_3dp(old_stock + base_qty);

                    sqlx::query(
                        "UPDATE ingredients
                         SET current_stock = ?, weighted_avg_cost = ?, last_purchase_price = ?, updated_at = ?
                         WHERE id = ?",
                    )
                    .bind(new_stock)
                    .bind(new_wac)
                    .bind(unit_price)
                    .bind(now)
                    .bind(&ing_id)
                    .execute(&mut *tx)
                    .await?;

                    sqlx::query(
                        "INSERT INTO supplier_ingredients (
                            supplier_id, ingredient_id, last_unit_price, lead_time_days, notes, updated_at
                        ) VALUES (?, ?, ?, 1, '', ?)
                        ON CONFLICT (supplier_id, ingredient_id) DO UPDATE SET
                            last_unit_price = excluded.last_unit_price,
                            updated_at = excluded.updated_at",
                    )
                    .bind(&supplier_id)
                    .bind(&ing_id)
                    .bind(unit_price)
                    .bind(now)
                    .execute(&mut *tx)
                    .await?;

                    sqlx::query(
                        "INSERT INTO inventory_transactions (
                            id, ingredient_id, tx_type, quantity_delta, stock_after,
                            unit_cost_at_tx, total_cost, reference_type, reference_id,
                            note, created_by, created_at
                        ) VALUES (?, ?, 'purchase_in', ?, ?, ?, ?, 'purchase_order', ?, ?, ?, ?)",
                    )
                    .bind(Uuid::new_v4().to_string())
                    .bind(&ing_id)
                    .bind(base_qty)
                    .bind(new_stock)
                    .bind((incoming_cost_per_base * 10_000.0).round() / 10_000.0)
                    .bind(line_total)
                    .bind(po_id)
                    .bind(format!("Nhập kho {} — {}", po_number, ing_name))
                    .bind(actor_id)
                    .bind(now)
                    .execute(&mut *tx)
                    .await?;
                }

                let final_due_date = explicit_due
                    .or(cur_due)
                    .unwrap_or_else(|| {
                        (today_date + Duration::days(i64::from(term_days)))
                            .format("%Y-%m-%d")
                            .to_string()
                    });
                let next_notes = req
                    .notes
                    .as_deref()
                    .map(|n| n.trim().to_string())
                    .unwrap_or(cur_notes);

                let (paid_amount, payment_status) = if let Some((pay_amt, method, fund_source, ref_code, note)) = initial_pay {
                    let pay_id = Uuid::new_v4().to_string();
                    let note_final = if note.is_empty() {
                        format!("Thanh toán ngay khi nhập {}", po_number)
                    } else {
                        note
                    };
                    sqlx::query(
                        "INSERT INTO supplier_payments (
                            id, purchase_order_id, supplier_id, amount, payment_method,
                            fund_source, reference_code, note, paid_by, paid_at
                        ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                    )
                    .bind(&pay_id)
                    .bind(po_id)
                    .bind(&supplier_id)
                    .bind(pay_amt)
                    .bind(&method)
                    .bind(&fund_source)
                    .bind(&ref_code)
                    .bind(&note_final)
                    .bind(actor_id)
                    .bind(now)
                    .execute(&mut *tx)
                    .await?;

                    if let Some(acc_code) = fund_source_to_account_code(&fund_source) {
                        let tx_date = time::local_date_key(now, default_timezone);
                        finance::record_fund_flow_by_code_sqlite(
                            &mut tx,
                            acc_code,
                            "outflow",
                            "supplier_payment",
                            pay_amt,
                            Some("supplier_payment"),
                            Some(&pay_id),
                            &note_final,
                            &tx_date,
                            Some(actor_id),
                            now,
                        )
                        .await?;
                    }

                    let ps = if pay_amt >= total_amount { "paid" } else { "partial" };
                    (pay_amt, ps)
                } else if total_amount == 0 {
                    (0, "paid")
                } else {
                    (0, "unpaid")
                };

                sqlx::query(
                    "UPDATE purchase_orders
                     SET status = 'received', payment_status = ?, paid_amount = ?,
                         due_date = ?, received_at = ?, received_by = ?, notes = ?, updated_at = ?
                     WHERE id = ?",
                )
                .bind(payment_status)
                .bind(paid_amount)
                .bind(&final_due_date)
                .bind(now)
                .bind(actor_id)
                .bind(&next_notes)
                .bind(now)
                .bind(po_id)
                .execute(&mut *tx)
                .await?;

                tx.commit().await?;
            }
            Self::Postgres(pool) => {
                let mut tx = pool.begin().await?;
                sqlx::query("SELECT pg_advisory_xact_lock(71004)")
                    .execute(&mut *tx)
                    .await?;
                if initial_pay.is_some() {
                    sqlx::query("SELECT pg_advisory_xact_lock(71006)")
                        .execute(&mut *tx)
                        .await?;
                }

                let po: (String, String, String, i64, Option<String>, String, i32) = sqlx::query_as(
                    "SELECT po.po_number, po.supplier_id, po.status, po.total_amount, po.due_date, po.notes, s.payment_term_days
                     FROM purchase_orders po
                     INNER JOIN suppliers s ON s.id = po.supplier_id
                     WHERE po.id = $1 FOR UPDATE OF po",
                )
                .bind(po_id)
                .fetch_optional(&mut *tx)
                .await?
                .ok_or(AppError::NotFound)?;

                let (po_number, supplier_id, status, total_amount, cur_due, cur_notes, term_days) = po;
                if status != "draft" {
                    return Err(AppError::BadRequest(
                        "Chỉ phiếu nhập ở trạng thái nháp (draft) mới được xác nhận nhập kho."
                            .to_string(),
                    ));
                }

                if let Some((pay_amt, _, _, _, _)) = &initial_pay {
                    if *pay_amt > total_amount {
                        return Err(AppError::BadRequest(format!(
                            "Số tiền thanh toán ngay ({}₫) vượt quá tổng phiếu nhập ({}₫).",
                            pay_amt, total_amount
                        )));
                    }
                }

                let items: Vec<(String, f64, i64, i64)> = sqlx::query_as(
                    "SELECT ingredient_id, base_quantity, unit_price, line_total
                     FROM purchase_order_items WHERE purchase_order_id = $1 ORDER BY id ASC",
                )
                .bind(po_id)
                .fetch_all(&mut *tx)
                .await?;
                if items.is_empty() {
                    return Err(AppError::BadRequest(
                        "Phiếu nhập không có dòng nguyên liệu nào để nhập kho.".to_string(),
                    ));
                }

                for (ing_id, base_qty, unit_price, line_total) in items {
                    let (old_stock, old_wac, ing_name): (f64, f64, String) = sqlx::query_as(
                        "SELECT current_stock, weighted_avg_cost, name FROM ingredients WHERE id = $1 FOR UPDATE",
                    )
                    .bind(&ing_id)
                    .fetch_one(&mut *tx)
                    .await?;

                    let incoming_cost_per_base = line_total as f64 / base_qty;
                    let new_wac = compute_wac(old_stock, old_wac, base_qty, incoming_cost_per_base);
                    let new_stock = round_qty_3dp(old_stock + base_qty);

                    sqlx::query(
                        "UPDATE ingredients
                         SET current_stock = $1, weighted_avg_cost = $2, last_purchase_price = $3, updated_at = $4
                         WHERE id = $5",
                    )
                    .bind(new_stock)
                    .bind(new_wac)
                    .bind(unit_price)
                    .bind(now)
                    .bind(&ing_id)
                    .execute(&mut *tx)
                    .await?;

                    sqlx::query(
                        "INSERT INTO supplier_ingredients (
                            supplier_id, ingredient_id, last_unit_price, lead_time_days, notes, updated_at
                        ) VALUES ($1, $2, $3, 1, '', $4)
                        ON CONFLICT (supplier_id, ingredient_id) DO UPDATE SET
                            last_unit_price = excluded.last_unit_price,
                            updated_at = excluded.updated_at",
                    )
                    .bind(&supplier_id)
                    .bind(&ing_id)
                    .bind(unit_price)
                    .bind(now)
                    .execute(&mut *tx)
                    .await?;

                    sqlx::query(
                        "INSERT INTO inventory_transactions (
                            id, ingredient_id, tx_type, quantity_delta, stock_after,
                            unit_cost_at_tx, total_cost, reference_type, reference_id,
                            note, created_by, created_at
                        ) VALUES ($1, $2, 'purchase_in', $3, $4, $5, $6, 'purchase_order', $7, $8, $9, $10)",
                    )
                    .bind(Uuid::new_v4().to_string())
                    .bind(&ing_id)
                    .bind(base_qty)
                    .bind(new_stock)
                    .bind((incoming_cost_per_base * 10_000.0).round() / 10_000.0)
                    .bind(line_total)
                    .bind(po_id)
                    .bind(format!("Nhập kho {} — {}", po_number, ing_name))
                    .bind(actor_id)
                    .bind(now)
                    .execute(&mut *tx)
                    .await?;
                }

                let final_due_date = explicit_due
                    .or(cur_due)
                    .unwrap_or_else(|| {
                        (today_date + Duration::days(i64::from(term_days)))
                            .format("%Y-%m-%d")
                            .to_string()
                    });
                let next_notes = req
                    .notes
                    .as_deref()
                    .map(|n| n.trim().to_string())
                    .unwrap_or(cur_notes);

                let (paid_amount, payment_status) = if let Some((pay_amt, method, fund_source, ref_code, note)) = initial_pay {
                    let pay_id = Uuid::new_v4().to_string();
                    let note_final = if note.is_empty() {
                        format!("Thanh toán ngay khi nhập {}", po_number)
                    } else {
                        note
                    };
                    sqlx::query(
                        "INSERT INTO supplier_payments (
                            id, purchase_order_id, supplier_id, amount, payment_method,
                            fund_source, reference_code, note, paid_by, paid_at
                        ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
                    )
                    .bind(&pay_id)
                    .bind(po_id)
                    .bind(&supplier_id)
                    .bind(pay_amt)
                    .bind(&method)
                    .bind(&fund_source)
                    .bind(&ref_code)
                    .bind(&note_final)
                    .bind(actor_id)
                    .bind(now)
                    .execute(&mut *tx)
                    .await?;

                    if let Some(acc_code) = fund_source_to_account_code(&fund_source) {
                        let tx_date = time::local_date_key(now, default_timezone);
                        finance::record_fund_flow_by_code_pg(
                            &mut tx,
                            acc_code,
                            "outflow",
                            "supplier_payment",
                            pay_amt,
                            Some("supplier_payment"),
                            Some(&pay_id),
                            &note_final,
                            &tx_date,
                            Some(actor_id),
                            now,
                        )
                        .await?;
                    }

                    let ps = if pay_amt >= total_amount { "paid" } else { "partial" };
                    (pay_amt, ps)
                } else if total_amount == 0 {
                    (0, "paid")
                } else {
                    (0, "unpaid")
                };

                sqlx::query(
                    "UPDATE purchase_orders
                     SET status = 'received', payment_status = $1, paid_amount = $2,
                         due_date = $3, received_at = $4, received_by = $5, notes = $6, updated_at = $7
                     WHERE id = $8",
                )
                .bind(payment_status)
                .bind(paid_amount)
                .bind(&final_due_date)
                .bind(now)
                .bind(actor_id)
                .bind(&next_notes)
                .bind(now)
                .bind(po_id)
                .execute(&mut *tx)
                .await?;

                tx.commit().await?;
            }
        }

        self.get_purchase_order_detail(po_id, default_timezone).await
    }

    pub async fn cancel_purchase_order(
        &self,
        po_id: &str,
        req: CancelPurchaseOrderRequest,
        default_timezone: &str,
    ) -> AppResult<PurchaseOrderDetail> {
        let now = Utc::now();
        let reason = req.reason.trim().to_string();

        match self {
            Self::Sqlite(pool) => {
                let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
                let (status, notes): (String, String) =
                    sqlx::query_as("SELECT status, notes FROM purchase_orders WHERE id = ?")
                        .bind(po_id)
                        .fetch_optional(&mut *tx)
                        .await?
                        .ok_or(AppError::NotFound)?;
                if status != "draft" {
                    return Err(AppError::BadRequest(
                        "Chỉ có thể hủy phiếu nhập ở trạng thái nháp (draft).".to_string(),
                    ));
                }
                let updated_notes = if reason.is_empty() {
                    notes
                } else if notes.is_empty() {
                    format!("Lý do hủy: {}", reason)
                } else {
                    format!("{} | Lý do hủy: {}", notes, reason)
                };
                sqlx::query(
                    "UPDATE purchase_orders SET status = 'cancelled', notes = ?, updated_at = ? WHERE id = ?",
                )
                .bind(&updated_notes)
                .bind(now)
                .bind(po_id)
                .execute(&mut *tx)
                .await?;
                tx.commit().await?;
            }
            Self::Postgres(pool) => {
                let mut tx = pool.begin().await?;
                sqlx::query("SELECT pg_advisory_xact_lock(71004)")
                    .execute(&mut *tx)
                    .await?;
                let (status, notes): (String, String) = sqlx::query_as(
                    "SELECT status, notes FROM purchase_orders WHERE id = $1 FOR UPDATE",
                )
                .bind(po_id)
                .fetch_optional(&mut *tx)
                .await?
                .ok_or(AppError::NotFound)?;
                if status != "draft" {
                    return Err(AppError::BadRequest(
                        "Chỉ có thể hủy phiếu nhập ở trạng thái nháp (draft).".to_string(),
                    ));
                }
                let updated_notes = if reason.is_empty() {
                    notes
                } else if notes.is_empty() {
                    format!("Lý do hủy: {}", reason)
                } else {
                    format!("{} | Lý do hủy: {}", notes, reason)
                };
                sqlx::query(
                    "UPDATE purchase_orders SET status = 'cancelled', notes = $1, updated_at = $2 WHERE id = $3",
                )
                .bind(&updated_notes)
                .bind(now)
                .bind(po_id)
                .execute(&mut *tx)
                .await?;
                tx.commit().await?;
            }
        }

        self.get_purchase_order_detail(po_id, default_timezone).await
    }

    pub async fn create_supplier_payment(
        &self,
        po_id: &str,
        req: CreateSupplierPaymentRequest,
        actor_id: &str,
        default_timezone: &str,
    ) -> AppResult<PurchaseOrderDetail> {
        if req.amount <= 0 {
            return Err(AppError::BadRequest(
                "Số tiền thanh toán công nợ phải lớn hơn 0.".to_string(),
            ));
        }
        let payment_method = validate_payment_method(&req.payment_method)?;
        let fund_source = validate_fund_source(&req.fund_source)?;
        let now = Utc::now();

        match self {
            Self::Sqlite(pool) => {
                let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
                let (po_number, supplier_id, status, total_amount, paid_amount): (String, String, String, i64, i64) =
                    sqlx::query_as(
                        "SELECT po_number, supplier_id, status, total_amount, paid_amount FROM purchase_orders WHERE id = ?",
                    )
                    .bind(po_id)
                    .fetch_optional(&mut *tx)
                    .await?
                    .ok_or(AppError::NotFound)?;

                if status != "received" {
                    return Err(AppError::BadRequest(
                        "Chỉ có thể thanh toán công nợ cho phiếu nhập đã xác nhận nhập kho."
                            .to_string(),
                    ));
                }
                let remaining = total_amount.saturating_sub(paid_amount);
                if req.amount > remaining {
                    return Err(AppError::BadRequest(format!(
                        "Số tiền thanh toán ({}₫) vượt quá công nợ còn lại ({}₫).",
                        req.amount, remaining
                    )));
                }

                let next_paid = paid_amount.saturating_add(req.amount);
                let next_pay_status = if next_paid >= total_amount {
                    "paid"
                } else {
                    "partial"
                };
                let pay_id = Uuid::new_v4().to_string();
                let note_final = if req.note.trim().is_empty() {
                    format!("Thanh toán công nợ {}", po_number)
                } else {
                    req.note.trim().to_string()
                };

                sqlx::query(
                    "INSERT INTO supplier_payments (
                        id, purchase_order_id, supplier_id, amount, payment_method,
                        fund_source, reference_code, note, paid_by, paid_at
                    ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                )
                .bind(&pay_id)
                .bind(po_id)
                .bind(&supplier_id)
                .bind(req.amount)
                .bind(&payment_method)
                .bind(&fund_source)
                .bind(req.reference_code.trim())
                .bind(req.note.trim())
                .bind(actor_id)
                .bind(now)
                .execute(&mut *tx)
                .await?;

                sqlx::query(
                    "UPDATE purchase_orders SET paid_amount = ?, payment_status = ?, updated_at = ? WHERE id = ?",
                )
                .bind(next_paid)
                .bind(next_pay_status)
                .bind(now)
                .bind(po_id)
                .execute(&mut *tx)
                .await?;

                if let Some(acc_code) = fund_source_to_account_code(&fund_source) {
                    let tx_date = time::local_date_key(now, default_timezone);
                    finance::record_fund_flow_by_code_sqlite(
                        &mut tx,
                        acc_code,
                        "outflow",
                        "supplier_payment",
                        req.amount,
                        Some("supplier_payment"),
                        Some(&pay_id),
                        &note_final,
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
                sqlx::query("SELECT pg_advisory_xact_lock(71004)")
                    .execute(&mut *tx)
                    .await?;
                sqlx::query("SELECT pg_advisory_xact_lock(71006)")
                    .execute(&mut *tx)
                    .await?;
                let (po_number, supplier_id, status, total_amount, paid_amount): (String, String, String, i64, i64) =
                    sqlx::query_as(
                        "SELECT po_number, supplier_id, status, total_amount, paid_amount FROM purchase_orders WHERE id = $1 FOR UPDATE",
                    )
                    .bind(po_id)
                    .fetch_optional(&mut *tx)
                    .await?
                    .ok_or(AppError::NotFound)?;

                if status != "received" {
                    return Err(AppError::BadRequest(
                        "Chỉ có thể thanh toán công nợ cho phiếu nhập đã xác nhận nhập kho."
                            .to_string(),
                    ));
                }
                let remaining = total_amount.saturating_sub(paid_amount);
                if req.amount > remaining {
                    return Err(AppError::BadRequest(format!(
                        "Số tiền thanh toán ({}₫) vượt quá công nợ còn lại ({}₫).",
                        req.amount, remaining
                    )));
                }

                let next_paid = paid_amount.saturating_add(req.amount);
                let next_pay_status = if next_paid >= total_amount {
                    "paid"
                } else {
                    "partial"
                };
                let pay_id = Uuid::new_v4().to_string();
                let note_final = if req.note.trim().is_empty() {
                    format!("Thanh toán công nợ {}", po_number)
                } else {
                    req.note.trim().to_string()
                };

                sqlx::query(
                    "INSERT INTO supplier_payments (
                        id, purchase_order_id, supplier_id, amount, payment_method,
                        fund_source, reference_code, note, paid_by, paid_at
                    ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
                )
                .bind(&pay_id)
                .bind(po_id)
                .bind(&supplier_id)
                .bind(req.amount)
                .bind(&payment_method)
                .bind(&fund_source)
                .bind(req.reference_code.trim())
                .bind(req.note.trim())
                .bind(actor_id)
                .bind(now)
                .execute(&mut *tx)
                .await?;

                sqlx::query(
                    "UPDATE purchase_orders SET paid_amount = $1, payment_status = $2, updated_at = $3 WHERE id = $4",
                )
                .bind(next_paid)
                .bind(next_pay_status)
                .bind(now)
                .bind(po_id)
                .execute(&mut *tx)
                .await?;

                if let Some(acc_code) = fund_source_to_account_code(&fund_source) {
                    let tx_date = time::local_date_key(now, default_timezone);
                    finance::record_fund_flow_by_code_pg(
                        &mut tx,
                        acc_code,
                        "outflow",
                        "supplier_payment",
                        req.amount,
                        Some("supplier_payment"),
                        Some(&pay_id),
                        &note_final,
                        &tx_date,
                        Some(actor_id),
                        now,
                    )
                    .await?;
                }

                tx.commit().await?;
            }
        }

        self.get_purchase_order_detail(po_id, default_timezone).await
    }
}

pub(crate) fn parse_optional_bool(raw: Option<&str>) -> AppResult<Option<bool>> {
    match raw.map(str::trim).filter(|s| !s.is_empty()) {
        None => Ok(None),
        Some("true") | Some("1") => Ok(Some(true)),
        Some("false") | Some("0") => Ok(Some(false)),
        Some(other) => Err(AppError::BadRequest(format!(
            "Giá trị boolean '{}' không hợp lệ.",
            other
        ))),
    }
}

fn normalize_optional_date(raw: Option<&str>) -> AppResult<Option<String>> {
    match raw.map(str::trim).filter(|s| !s.is_empty()) {
        None => Ok(None),
        Some(d) => {
            let parsed = time::parse_date_param(d)?;
            Ok(Some(parsed.format("%Y-%m-%d").to_string()))
        }
    }
}

fn is_unique_violation(err: &sqlx::Error) -> bool {
    if let sqlx::Error::Database(db_err) = err {
        let msg = db_err.message().to_lowercase();
        let code = db_err.code().map(|c| c.to_string()).unwrap_or_default();
        return code == "23505"
            || code == "2067"
            || code == "1555"
            || msg.contains("unique constraint")
            || msg.contains("duplicate key");
    }
    false
}

async fn next_po_number_sqlite(
    tx: &mut Transaction<'_, Sqlite>,
    prefix: &str,
) -> AppResult<String> {
    let pattern = format!("{}%", prefix);
    let last: Option<String> = sqlx::query_scalar(
        "SELECT po_number FROM purchase_orders WHERE po_number LIKE ? ORDER BY po_number DESC LIMIT 1",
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

async fn next_po_number_pg(
    tx: &mut Transaction<'_, Postgres>,
    prefix: &str,
) -> AppResult<String> {
    let pattern = format!("{}%", prefix);
    let last: Option<String> = sqlx::query_scalar(
        "SELECT po_number FROM purchase_orders WHERE po_number LIKE $1 ORDER BY po_number DESC LIMIT 1",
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
