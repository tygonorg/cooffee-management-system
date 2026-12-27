use std::collections::HashMap;

use chrono::{DateTime, Utc};
use sqlx::{FromRow, Postgres, QueryBuilder, Sqlite};
use uuid::Uuid;

use crate::{
    db::DbPool,
    error::{AppError, AppResult},
    models::{
        CafeTableRow, CafeTableWithOrder, CreateTableRequest, CreateZoneRequest, ListTablesQuery,
        MergeTablesRequest, TableMergeResponse, TableTransferResponse, TransferTableRequest,
        UpdateTableRequest, UpdateZoneRequest, Zone, compute_order_totals, generate_qr_token,
        validate_table_status,
    },
};

#[derive(Debug, FromRow)]
struct ActiveOrderSummaryRow {
    id: String,
    invoice_number: String,
    table_id: String,
    total_amount: i64,
    created_at: DateTime<Utc>,
}

impl DbPool {
    // ------------------------------------------------------------------
    // Demo Seed (idempotent): 3 zones, 12 tables
    // ------------------------------------------------------------------
    pub async fn seed_demo_zones_tables_if_empty(&self) -> AppResult<bool> {
        let count: i64 = match self {
            Self::Sqlite(pool) => {
                sqlx::query_scalar("SELECT CAST(COUNT(*) AS BIGINT) FROM zones")
                    .fetch_one(pool)
                    .await?
            }
            Self::Postgres(pool) => {
                sqlx::query_scalar("SELECT CAST(COUNT(*) AS BIGINT) FROM zones")
                    .fetch_one(pool)
                    .await?
            }
        };
        if count > 0 {
            return Ok(false);
        }

        let zones_spec = vec![
            ("Tầng 1", 1, vec![("Bàn 101", 2), ("Bàn 102", 4), ("Bàn 103", 4), ("Bàn 104", 6)]),
            ("Tầng 2", 2, vec![("Bàn 201", 2), ("Bàn 202", 4), ("Bàn 203", 4), ("Bàn 204", 6)]),
            ("Sân vườn", 3, vec![("Sân vườn 01", 2), ("Sân vườn 02", 4), ("Sân vườn 03", 4), ("Sân vườn 04", 8)]),
        ];

        for (zone_name, z_order, tables) in zones_spec {
            let zone = self
                .create_zone(CreateZoneRequest {
                    name: zone_name.to_string(),
                    sort_order: z_order,
                    is_active: true,
                })
                .await?;
            for (idx, (t_name, capacity)) in tables.into_iter().enumerate() {
                self.create_table(CreateTableRequest {
                    zone_id: zone.id.clone(),
                    name: t_name.to_string(),
                    capacity,
                    status: "available".to_string(),
                    sort_order: (idx + 1) as i32,
                    is_active: true,
                })
                .await?;
            }
        }

        tracing::info!("Đã khởi tạo dữ liệu mẫu khu vực & bàn (3 khu vực, 12 bàn)");
        Ok(true)
    }

    // ------------------------------------------------------------------
    // Zones
    // ------------------------------------------------------------------
    pub async fn list_zones(&self, include_inactive: bool) -> AppResult<Vec<Zone>> {
        let rows = match self {
            Self::Sqlite(pool) => {
                if include_inactive {
                    sqlx::query_as::<_, Zone>(
                        "SELECT id, name, sort_order, is_active, created_at, updated_at
                         FROM zones ORDER BY sort_order ASC, name ASC",
                    )
                    .fetch_all(pool)
                    .await?
                } else {
                    sqlx::query_as::<_, Zone>(
                        "SELECT id, name, sort_order, is_active, created_at, updated_at
                         FROM zones WHERE is_active = 1 ORDER BY sort_order ASC, name ASC",
                    )
                    .fetch_all(pool)
                    .await?
                }
            }
            Self::Postgres(pool) => {
                if include_inactive {
                    sqlx::query_as::<_, Zone>(
                        "SELECT id, name, sort_order, is_active, created_at, updated_at
                         FROM zones ORDER BY sort_order ASC, name ASC",
                    )
                    .fetch_all(pool)
                    .await?
                } else {
                    sqlx::query_as::<_, Zone>(
                        "SELECT id, name, sort_order, is_active, created_at, updated_at
                         FROM zones WHERE is_active = TRUE ORDER BY sort_order ASC, name ASC",
                    )
                    .fetch_all(pool)
                    .await?
                }
            }
        };
        Ok(rows)
    }

    pub async fn get_zone_by_id(&self, id: &str) -> AppResult<Zone> {
        let row = match self {
            Self::Sqlite(pool) => {
                sqlx::query_as::<_, Zone>(
                    "SELECT id, name, sort_order, is_active, created_at, updated_at
                     FROM zones WHERE id = ?",
                )
                .bind(id)
                .fetch_optional(pool)
                .await?
            }
            Self::Postgres(pool) => {
                sqlx::query_as::<_, Zone>(
                    "SELECT id, name, sort_order, is_active, created_at, updated_at
                     FROM zones WHERE id = $1",
                )
                .bind(id)
                .fetch_optional(pool)
                .await?
            }
        };
        row.ok_or(AppError::NotFound)
    }

    pub async fn create_zone(&self, req: CreateZoneRequest) -> AppResult<Zone> {
        let name = req.name.trim().to_string();
        if name.is_empty() {
            return Err(AppError::BadRequest(
                "Tên khu vực không được để trống.".to_string(),
            ));
        }
        let now = Utc::now();
        let zone = Zone {
            id: Uuid::new_v4().to_string(),
            name,
            sort_order: req.sort_order,
            is_active: req.is_active,
            created_at: now,
            updated_at: now,
        };
        match self {
            Self::Sqlite(pool) => {
                sqlx::query(
                    "INSERT INTO zones (id, name, sort_order, is_active, created_at, updated_at)
                     VALUES (?, ?, ?, ?, ?, ?)",
                )
                .bind(&zone.id)
                .bind(&zone.name)
                .bind(zone.sort_order)
                .bind(zone.is_active)
                .bind(zone.created_at)
                .bind(zone.updated_at)
                .execute(pool)
                .await?;
            }
            Self::Postgres(pool) => {
                sqlx::query(
                    "INSERT INTO zones (id, name, sort_order, is_active, created_at, updated_at)
                     VALUES ($1, $2, $3, $4, $5, $6)",
                )
                .bind(&zone.id)
                .bind(&zone.name)
                .bind(zone.sort_order)
                .bind(zone.is_active)
                .bind(zone.created_at)
                .bind(zone.updated_at)
                .execute(pool)
                .await?;
            }
        }
        Ok(zone)
    }

    pub async fn update_zone(&self, id: &str, req: UpdateZoneRequest) -> AppResult<Zone> {
        let mut zone = self.get_zone_by_id(id).await?;
        if let Some(name) = req.name {
            let trimmed = name.trim().to_string();
            if trimmed.is_empty() {
                return Err(AppError::BadRequest(
                    "Tên khu vực không được để trống.".to_string(),
                ));
            }
            zone.name = trimmed;
        }
        if let Some(sort_order) = req.sort_order {
            zone.sort_order = sort_order;
        }
        if let Some(is_active) = req.is_active {
            zone.is_active = is_active;
        }
        zone.updated_at = Utc::now();
        match self {
            Self::Sqlite(pool) => {
                sqlx::query(
                    "UPDATE zones SET name = ?, sort_order = ?, is_active = ?, updated_at = ? WHERE id = ?",
                )
                .bind(&zone.name)
                .bind(zone.sort_order)
                .bind(zone.is_active)
                .bind(zone.updated_at)
                .bind(&zone.id)
                .execute(pool)
                .await?;
            }
            Self::Postgres(pool) => {
                sqlx::query(
                    "UPDATE zones SET name = $1, sort_order = $2, is_active = $3, updated_at = $4 WHERE id = $5",
                )
                .bind(&zone.name)
                .bind(zone.sort_order)
                .bind(zone.is_active)
                .bind(zone.updated_at)
                .bind(&zone.id)
                .execute(pool)
                .await?;
            }
        }
        Ok(zone)
    }

    pub async fn delete_zone(&self, id: &str) -> AppResult<()> {
        let _ = self.get_zone_by_id(id).await?;
        let count: i64 = match self {
            Self::Sqlite(pool) => {
                sqlx::query_scalar(
                    "SELECT CAST(COUNT(*) AS BIGINT) FROM cafe_tables WHERE zone_id = ?",
                )
                .bind(id)
                .fetch_one(pool)
                .await?
            }
            Self::Postgres(pool) => {
                sqlx::query_scalar(
                    "SELECT CAST(COUNT(*) AS BIGINT) FROM cafe_tables WHERE zone_id = $1",
                )
                .bind(id)
                .fetch_one(pool)
                .await?
            }
        };
        if count > 0 {
            return Err(AppError::Conflict(format!(
                "Không thể xóa khu vực vì vẫn còn {} bàn trực thuộc.",
                count
            )));
        }
        match self {
            Self::Sqlite(pool) => {
                sqlx::query("DELETE FROM zones WHERE id = ?")
                    .bind(id)
                    .execute(pool)
                    .await?;
            }
            Self::Postgres(pool) => {
                sqlx::query("DELETE FROM zones WHERE id = $1")
                    .bind(id)
                    .execute(pool)
                    .await?;
            }
        }
        Ok(())
    }

    // ------------------------------------------------------------------
    // Tables
    // ------------------------------------------------------------------
    pub async fn list_tables(&self, query: &ListTablesQuery) -> AppResult<Vec<CafeTableWithOrder>> {
        let status_filter = match query.status.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(s) => Some(validate_table_status(s)?),
            None => None,
        };
        let include_inactive = query.include_inactive.unwrap_or(false);

        let (rows, active_orders) = match self {
            Self::Sqlite(pool) => {
                let mut qb: QueryBuilder<Sqlite> = QueryBuilder::new(
                    "SELECT t.id, t.zone_id, z.name AS zone_name, t.name, t.capacity, t.status, t.sort_order, t.is_active, t.qr_token, t.created_at, t.updated_at
                     FROM cafe_tables t
                     INNER JOIN zones z ON z.id = t.zone_id
                     WHERE 1=1",
                );
                if !include_inactive {
                    qb.push(" AND t.is_active = 1");
                }
                if let Some(zid) = query.zone_id.as_deref().filter(|s| !s.trim().is_empty()) {
                    qb.push(" AND t.zone_id = ").push_bind(zid.trim());
                }
                if let Some(ref st) = status_filter {
                    qb.push(" AND t.status = ").push_bind(st.as_str());
                }
                qb.push(" ORDER BY z.sort_order ASC, t.sort_order ASC, t.name ASC");
                let tables = qb.build_query_as::<CafeTableRow>().fetch_all(pool).await?;

                let open_orders = sqlx::query_as::<_, ActiveOrderSummaryRow>(
                    "SELECT id, invoice_number, table_id, total_amount, created_at
                     FROM orders
                     WHERE status = 'open' AND table_id IS NOT NULL
                     ORDER BY created_at ASC",
                )
                .fetch_all(pool)
                .await?;
                (tables, open_orders)
            }
            Self::Postgres(pool) => {
                let mut qb: QueryBuilder<Postgres> = QueryBuilder::new(
                    "SELECT t.id, t.zone_id, z.name AS zone_name, t.name, t.capacity, t.status, t.sort_order, t.is_active, t.qr_token, t.created_at, t.updated_at
                     FROM cafe_tables t
                     INNER JOIN zones z ON z.id = t.zone_id
                     WHERE 1=1",
                );
                if !include_inactive {
                    qb.push(" AND t.is_active = TRUE");
                }
                if let Some(zid) = query.zone_id.as_deref().filter(|s| !s.trim().is_empty()) {
                    qb.push(" AND t.zone_id = ").push_bind(zid.trim());
                }
                if let Some(ref st) = status_filter {
                    qb.push(" AND t.status = ").push_bind(st.as_str());
                }
                qb.push(" ORDER BY z.sort_order ASC, t.sort_order ASC, t.name ASC");
                let tables = qb.build_query_as::<CafeTableRow>().fetch_all(pool).await?;

                let open_orders = sqlx::query_as::<_, ActiveOrderSummaryRow>(
                    "SELECT id, invoice_number, table_id, total_amount, created_at
                     FROM orders
                     WHERE status = 'open' AND table_id IS NOT NULL
                     ORDER BY created_at ASC",
                )
                .fetch_all(pool)
                .await?;
                (tables, open_orders)
            }
        };

        let mut order_map: HashMap<String, Vec<ActiveOrderSummaryRow>> = HashMap::new();
        for o in active_orders {
            order_map.entry(o.table_id.clone()).or_default().push(o);
        }

        Ok(rows
            .into_iter()
            .map(|t| {
                let orders = order_map.remove(&t.id).unwrap_or_default();
                let count = orders.len() as i64;
                let primary = orders.first();
                let total_sum: i64 = orders.iter().map(|o| o.total_amount).sum();
                CafeTableWithOrder {
                    id: t.id,
                    zone_id: t.zone_id,
                    zone_name: t.zone_name,
                    name: t.name,
                    capacity: t.capacity,
                    status: t.status,
                    sort_order: t.sort_order,
                    is_active: t.is_active,
                    qr_token: t.qr_token,
                    active_order_id: primary.map(|o| o.id.clone()),
                    active_invoice_number: primary.map(|o| o.invoice_number.clone()),
                    active_order_count: count,
                    opened_at: primary.map(|o| o.created_at),
                    current_total: if count > 0 { Some(total_sum) } else { None },
                    created_at: t.created_at,
                    updated_at: t.updated_at,
                }
            })
            .collect())
    }

    pub async fn get_table_row(&self, id: &str) -> AppResult<CafeTableRow> {
        let row = match self {
            Self::Sqlite(pool) => {
                sqlx::query_as::<_, CafeTableRow>(
                    "SELECT t.id, t.zone_id, z.name AS zone_name, t.name, t.capacity, t.status, t.sort_order, t.is_active, t.qr_token, t.created_at, t.updated_at
                     FROM cafe_tables t
                     INNER JOIN zones z ON z.id = t.zone_id
                     WHERE t.id = ?",
                )
                .bind(id)
                .fetch_optional(pool)
                .await?
            }
            Self::Postgres(pool) => {
                sqlx::query_as::<_, CafeTableRow>(
                    "SELECT t.id, t.zone_id, z.name AS zone_name, t.name, t.capacity, t.status, t.sort_order, t.is_active, t.qr_token, t.created_at, t.updated_at
                     FROM cafe_tables t
                     INNER JOIN zones z ON z.id = t.zone_id
                     WHERE t.id = $1",
                )
                .bind(id)
                .fetch_optional(pool)
                .await?
            }
        };
        row.ok_or(AppError::NotFound)
    }

    pub async fn get_table_with_order(&self, id: &str) -> AppResult<CafeTableWithOrder> {
        let all = self
            .list_tables(&ListTablesQuery {
                include_inactive: Some(true),
                ..Default::default()
            })
            .await?;
        all.into_iter().find(|t| t.id == id).ok_or(AppError::NotFound)
    }

    pub async fn create_table(&self, req: CreateTableRequest) -> AppResult<CafeTableWithOrder> {
        let name = req.name.trim().to_string();
        if name.is_empty() {
            return Err(AppError::BadRequest(
                "Tên bàn không được để trống.".to_string(),
            ));
        }
        if req.capacity <= 0 {
            return Err(AppError::BadRequest(
                "Sức chứa bàn phải lớn hơn 0.".to_string(),
            ));
        }
        let status = validate_table_status(&req.status)?;
        let _ = self
            .get_zone_by_id(&req.zone_id)
            .await
            .map_err(|_| AppError::BadRequest("Khu vực không tồn tại.".to_string()))?;

        let id = Uuid::new_v4().to_string();
        let qr_token = generate_qr_token();
        let now = Utc::now();
        match self {
            Self::Sqlite(pool) => {
                sqlx::query(
                    "INSERT INTO cafe_tables (id, zone_id, name, capacity, status, sort_order, is_active, qr_token, created_at, updated_at)
                     VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                )
                .bind(&id)
                .bind(&req.zone_id)
                .bind(&name)
                .bind(req.capacity)
                .bind(&status)
                .bind(req.sort_order)
                .bind(req.is_active)
                .bind(&qr_token)
                .bind(now)
                .bind(now)
                .execute(pool)
                .await?;
            }
            Self::Postgres(pool) => {
                sqlx::query(
                    "INSERT INTO cafe_tables (id, zone_id, name, capacity, status, sort_order, is_active, qr_token, created_at, updated_at)
                     VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
                )
                .bind(&id)
                .bind(&req.zone_id)
                .bind(&name)
                .bind(req.capacity)
                .bind(&status)
                .bind(req.sort_order)
                .bind(req.is_active)
                .bind(&qr_token)
                .bind(now)
                .bind(now)
                .execute(pool)
                .await?;
            }
        }
        self.get_table_with_order(&id).await
    }

    pub async fn ensure_all_tables_have_qr_tokens(&self) -> AppResult<usize> {
        let missing_ids: Vec<String> = match self {
            Self::Sqlite(pool) => {
                sqlx::query_scalar(
                    "SELECT id FROM cafe_tables WHERE qr_token IS NULL OR TRIM(qr_token) = ''",
                )
                .fetch_all(pool)
                .await?
            }
            Self::Postgres(pool) => {
                sqlx::query_scalar(
                    "SELECT id FROM cafe_tables WHERE qr_token IS NULL OR TRIM(qr_token) = ''",
                )
                .fetch_all(pool)
                .await?
            }
        };
        if missing_ids.is_empty() {
            return Ok(0);
        }
        let now = Utc::now();
        let mut updated = 0usize;
        match self {
            Self::Sqlite(pool) => {
                let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
                for id in &missing_ids {
                    let token = generate_qr_token();
                    sqlx::query("UPDATE cafe_tables SET qr_token = ?, updated_at = ? WHERE id = ? AND (qr_token IS NULL OR TRIM(qr_token) = '')")
                        .bind(&token)
                        .bind(now)
                        .bind(id)
                        .execute(&mut *tx)
                        .await?;
                    updated += 1;
                }
                tx.commit().await?;
            }
            Self::Postgres(pool) => {
                let mut tx = pool.begin().await?;
                sqlx::query("SELECT pg_advisory_xact_lock(71007)")
                    .execute(&mut *tx)
                    .await?;
                for id in &missing_ids {
                    let token = generate_qr_token();
                    sqlx::query("UPDATE cafe_tables SET qr_token = $1, updated_at = $2 WHERE id = $3 AND (qr_token IS NULL OR TRIM(qr_token) = '')")
                        .bind(&token)
                        .bind(now)
                        .bind(id)
                        .execute(&mut *tx)
                        .await?;
                    updated += 1;
                }
                tx.commit().await?;
            }
        }
        Ok(updated)
    }

    pub async fn rotate_table_qr_token(&self, id: &str) -> AppResult<CafeTableWithOrder> {
        let _ = self.get_table_row(id).await?;
        let new_token = generate_qr_token();
        let now = Utc::now();
        match self {
            Self::Sqlite(pool) => {
                let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
                sqlx::query("UPDATE cafe_tables SET qr_token = ?, updated_at = ? WHERE id = ?")
                    .bind(&new_token)
                    .bind(now)
                    .bind(id)
                    .execute(&mut *tx)
                    .await?;
                tx.commit().await?;
            }
            Self::Postgres(pool) => {
                let mut tx = pool.begin().await?;
                sqlx::query("SELECT pg_advisory_xact_lock(71007)")
                    .execute(&mut *tx)
                    .await?;
                sqlx::query("UPDATE cafe_tables SET qr_token = $1, updated_at = $2 WHERE id = $3")
                    .bind(&new_token)
                    .bind(now)
                    .bind(id)
                    .execute(&mut *tx)
                    .await?;
                tx.commit().await?;
            }
        }
        self.get_table_with_order(id).await
    }

    pub async fn update_table(
        &self,
        id: &str,
        req: UpdateTableRequest,
    ) -> AppResult<CafeTableWithOrder> {
        let mut table = self.get_table_row(id).await?;
        if let Some(zone_id) = req.zone_id {
            let _ = self
                .get_zone_by_id(&zone_id)
                .await
                .map_err(|_| AppError::BadRequest("Khu vực không tồn tại.".to_string()))?;
            table.zone_id = zone_id;
        }
        if let Some(name) = req.name {
            let trimmed = name.trim().to_string();
            if trimmed.is_empty() {
                return Err(AppError::BadRequest(
                    "Tên bàn không được để trống.".to_string(),
                ));
            }
            table.name = trimmed;
        }
        if let Some(capacity) = req.capacity {
            if capacity <= 0 {
                return Err(AppError::BadRequest(
                    "Sức chứa bàn phải lớn hơn 0.".to_string(),
                ));
            }
            table.capacity = capacity;
        }
        if let Some(status) = req.status {
            table.status = validate_table_status(&status)?;
        }
        if let Some(sort_order) = req.sort_order {
            table.sort_order = sort_order;
        }
        if let Some(is_active) = req.is_active {
            table.is_active = is_active;
        }
        table.updated_at = Utc::now();

        match self {
            Self::Sqlite(pool) => {
                sqlx::query(
                    "UPDATE cafe_tables
                     SET zone_id = ?, name = ?, capacity = ?, status = ?, sort_order = ?, is_active = ?, updated_at = ?
                     WHERE id = ?",
                )
                .bind(&table.zone_id)
                .bind(&table.name)
                .bind(table.capacity)
                .bind(&table.status)
                .bind(table.sort_order)
                .bind(table.is_active)
                .bind(table.updated_at)
                .bind(&table.id)
                .execute(pool)
                .await?;
            }
            Self::Postgres(pool) => {
                sqlx::query(
                    "UPDATE cafe_tables
                     SET zone_id = $1, name = $2, capacity = $3, status = $4, sort_order = $5, is_active = $6, updated_at = $7
                     WHERE id = $8",
                )
                .bind(&table.zone_id)
                .bind(&table.name)
                .bind(table.capacity)
                .bind(&table.status)
                .bind(table.sort_order)
                .bind(table.is_active)
                .bind(table.updated_at)
                .bind(&table.id)
                .execute(pool)
                .await?;
            }
        }
        self.get_table_with_order(id).await
    }

    pub async fn count_open_tables(&self) -> AppResult<(i64, i64)> {
        let row: (i64, i64) = match self {
            Self::Sqlite(pool) => {
                sqlx::query_as(
                    "SELECT
                        CAST(COALESCE(SUM(CASE WHEN status IN ('occupied', 'waiting_payment') THEN 1 ELSE 0 END), 0) AS BIGINT),
                        CAST(COUNT(*) AS BIGINT)
                     FROM cafe_tables WHERE is_active = 1",
                )
                .fetch_one(pool)
                .await?
            }
            Self::Postgres(pool) => {
                sqlx::query_as(
                    "SELECT
                        CAST(COALESCE(SUM(CASE WHEN status IN ('occupied', 'waiting_payment') THEN 1 ELSE 0 END), 0) AS BIGINT),
                        CAST(COUNT(*) AS BIGINT)
                     FROM cafe_tables WHERE is_active = TRUE",
                )
                .fetch_one(pool)
                .await?
            }
        };
        Ok(row)
    }

    // ------------------------------------------------------------------
    // Transfer table (atomic transaction)
    // ------------------------------------------------------------------
    pub async fn transfer_table(
        &self,
        source_table_id: &str,
        req: TransferTableRequest,
    ) -> AppResult<TableTransferResponse> {
        let target_table_id = req.target_table_id.trim().to_string();
        if source_table_id == target_table_id {
            return Err(AppError::BadRequest(
                "Bàn đích phải khác bàn nguồn.".to_string(),
            ));
        }
        let _ = self.get_table_row(source_table_id).await?;
        let target = self.get_table_row(&target_table_id).await?;
        if !target.is_active {
            return Err(AppError::BadRequest(
                "Bàn đích đang tạm ngưng hoạt động.".to_string(),
            ));
        }
        let now = Utc::now();

        let moved_order_ids = match self {
            Self::Sqlite(pool) => {
                let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
                let order_ids: Vec<String> = if let Some(ref oid) = req.order_id {
                    let exists: Option<String> = sqlx::query_scalar(
                        "SELECT id FROM orders WHERE id = ? AND table_id = ? AND status = 'open'",
                    )
                    .bind(oid)
                    .bind(source_table_id)
                    .fetch_optional(&mut *tx)
                    .await?;
                    let id = exists.ok_or_else(|| {
                        AppError::BadRequest(
                            "Không tìm thấy đơn hàng đang mở tương ứng trên bàn nguồn.".to_string(),
                        )
                    })?;
                    vec![id]
                } else {
                    sqlx::query_scalar(
                        "SELECT id FROM orders WHERE table_id = ? AND status = 'open'",
                    )
                    .bind(source_table_id)
                    .fetch_all(&mut *tx)
                    .await?
                };
                if order_ids.is_empty() {
                    return Err(AppError::BadRequest(
                        "Bàn nguồn hiện không có đơn hàng nào đang mở để chuyển.".to_string(),
                    ));
                }

                for oid in &order_ids {
                    sqlx::query(
                        "UPDATE orders SET table_id = ?, channel = 'dine_in', updated_at = ? WHERE id = ?",
                    )
                    .bind(&target_table_id)
                    .bind(now)
                    .bind(oid)
                    .execute(&mut *tx)
                    .await?;
                }

                let remaining: i64 = sqlx::query_scalar(
                    "SELECT CAST(COUNT(*) AS BIGINT) FROM orders WHERE table_id = ? AND status = 'open'",
                )
                .bind(source_table_id)
                .fetch_one(&mut *tx)
                .await?;
                let src_status = if remaining == 0 { "available" } else { "occupied" };
                sqlx::query("UPDATE cafe_tables SET status = ?, updated_at = ? WHERE id = ?")
                    .bind(src_status)
                    .bind(now)
                    .bind(source_table_id)
                    .execute(&mut *tx)
                    .await?;
                sqlx::query("UPDATE cafe_tables SET status = 'occupied', updated_at = ? WHERE id = ?")
                    .bind(now)
                    .bind(&target_table_id)
                    .execute(&mut *tx)
                    .await?;
                tx.commit().await?;
                order_ids
            }
            Self::Postgres(pool) => {
                let mut tx = pool.begin().await?;
                let order_ids: Vec<String> = if let Some(ref oid) = req.order_id {
                    let exists: Option<String> = sqlx::query_scalar(
                        "SELECT id FROM orders WHERE id = $1 AND table_id = $2 AND status = 'open'",
                    )
                    .bind(oid)
                    .bind(source_table_id)
                    .fetch_optional(&mut *tx)
                    .await?;
                    let id = exists.ok_or_else(|| {
                        AppError::BadRequest(
                            "Không tìm thấy đơn hàng đang mở tương ứng trên bàn nguồn.".to_string(),
                        )
                    })?;
                    vec![id]
                } else {
                    sqlx::query_scalar(
                        "SELECT id FROM orders WHERE table_id = $1 AND status = 'open'",
                    )
                    .bind(source_table_id)
                    .fetch_all(&mut *tx)
                    .await?
                };
                if order_ids.is_empty() {
                    return Err(AppError::BadRequest(
                        "Bàn nguồn hiện không có đơn hàng nào đang mở để chuyển.".to_string(),
                    ));
                }

                for oid in &order_ids {
                    sqlx::query(
                        "UPDATE orders SET table_id = $1, channel = 'dine_in', updated_at = $2 WHERE id = $3",
                    )
                    .bind(&target_table_id)
                    .bind(now)
                    .bind(oid)
                    .execute(&mut *tx)
                    .await?;
                }

                let remaining: i64 = sqlx::query_scalar(
                    "SELECT CAST(COUNT(*) AS BIGINT) FROM orders WHERE table_id = $1 AND status = 'open'",
                )
                .bind(source_table_id)
                .fetch_one(&mut *tx)
                .await?;
                let src_status = if remaining == 0 { "available" } else { "occupied" };
                sqlx::query("UPDATE cafe_tables SET status = $1, updated_at = $2 WHERE id = $3")
                    .bind(src_status)
                    .bind(now)
                    .bind(source_table_id)
                    .execute(&mut *tx)
                    .await?;
                sqlx::query("UPDATE cafe_tables SET status = 'occupied', updated_at = $1 WHERE id = $2")
                    .bind(now)
                    .bind(&target_table_id)
                    .execute(&mut *tx)
                    .await?;
                tx.commit().await?;
                order_ids
            }
        };

        Ok(TableTransferResponse {
            source_table_id: source_table_id.to_string(),
            target_table_id,
            moved_order_ids,
        })
    }

    // ------------------------------------------------------------------
    // Merge tables (atomic transaction)
    // Moves all order_items from source open order into target open order
    // and marks source order cancelled with clear merge reason.
    // ------------------------------------------------------------------
    pub async fn merge_tables(
        &self,
        source_table_id: &str,
        req: MergeTablesRequest,
        actor_id: &str,
    ) -> AppResult<TableMergeResponse> {
        let target_table_id = req.target_table_id.trim().to_string();
        if source_table_id == target_table_id {
            return Err(AppError::BadRequest(
                "Bàn đích để ghép phải khác bàn nguồn.".to_string(),
            ));
        }
        let src_table = self.get_table_row(source_table_id).await?;
        let tgt_table = self.get_table_row(&target_table_id).await?;
        let now = Utc::now();

        let (src_order_id, tgt_order_id, merged_count) = match self {
            Self::Sqlite(pool) => {
                let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
                let src_oid: String = if let Some(ref oid) = req.source_order_id {
                    sqlx::query_scalar(
                        "SELECT id FROM orders WHERE id = ? AND table_id = ? AND status = 'open'",
                    )
                    .bind(oid)
                    .bind(source_table_id)
                    .fetch_optional(&mut *tx)
                    .await?
                    .ok_or_else(|| {
                        AppError::BadRequest("Không tìm thấy đơn mở ở bàn nguồn.".to_string())
                    })?
                } else {
                    sqlx::query_scalar(
                        "SELECT id FROM orders WHERE table_id = ? AND status = 'open' ORDER BY created_at ASC LIMIT 1",
                    )
                    .bind(source_table_id)
                    .fetch_optional(&mut *tx)
                    .await?
                    .ok_or_else(|| {
                        AppError::BadRequest("Bàn nguồn không có đơn hàng đang mở.".to_string())
                    })?
                };
                let tgt_oid: String = if let Some(ref oid) = req.target_order_id {
                    sqlx::query_scalar(
                        "SELECT id FROM orders WHERE id = ? AND table_id = ? AND status = 'open'",
                    )
                    .bind(oid)
                    .bind(&target_table_id)
                    .fetch_optional(&mut *tx)
                    .await?
                    .ok_or_else(|| {
                        AppError::BadRequest("Không tìm thấy đơn mở ở bàn đích.".to_string())
                    })?
                } else {
                    sqlx::query_scalar(
                        "SELECT id FROM orders WHERE table_id = ? AND status = 'open' ORDER BY created_at ASC LIMIT 1",
                    )
                    .bind(&target_table_id)
                    .fetch_optional(&mut *tx)
                    .await?
                    .ok_or_else(|| {
                        AppError::BadRequest(
                            "Bàn đích không có đơn hàng đang mở để ghép. Hãy dùng chức năng Chuyển bàn.".to_string(),
                        )
                    })?
                };
                if src_oid == tgt_oid {
                    return Err(AppError::BadRequest("Không thể ghép cùng một đơn hàng.".to_string()));
                }

                let tgt_inv: String =
                    sqlx::query_scalar("SELECT invoice_number FROM orders WHERE id = ?")
                        .bind(&tgt_oid)
                        .fetch_one(&mut *tx)
                        .await?;

                let moved = sqlx::query("UPDATE order_items SET order_id = ? WHERE order_id = ?")
                    .bind(&tgt_oid)
                    .bind(&src_oid)
                    .execute(&mut *tx)
                    .await?
                    .rows_affected() as i64;

                let reason = format!(
                    "Đã ghép từ {} sang {} ({})",
                    src_table.name, tgt_table.name, tgt_inv
                );
                sqlx::query(
                    "UPDATE orders
                     SET status = 'cancelled', subtotal = 0, discount_amount = 0, vat_amount = 0, total_amount = 0,
                         cancelled_at = ?, cancelled_by = ?, cancelled_reason = ?, updated_at = ?
                     WHERE id = ?",
                )
                .bind(now)
                .bind(actor_id)
                .bind(&reason)
                .bind(now)
                .bind(&src_oid)
                .execute(&mut *tx)
                .await?;

                // Recompute target totals
                let (subtotal, disc_type, disc_val, vat_pct): (i64, String, i64, i32) = (
                    sqlx::query_scalar(
                        "SELECT CAST(COALESCE(SUM(line_total), 0) AS BIGINT) FROM order_items WHERE order_id = ?",
                    )
                    .bind(&tgt_oid)
                    .fetch_one(&mut *tx)
                    .await?,
                    sqlx::query_scalar("SELECT discount_type FROM orders WHERE id = ?")
                        .bind(&tgt_oid)
                        .fetch_one(&mut *tx)
                        .await?,
                    sqlx::query_scalar("SELECT discount_value FROM orders WHERE id = ?")
                        .bind(&tgt_oid)
                        .fetch_one(&mut *tx)
                        .await?,
                    sqlx::query_scalar("SELECT vat_percent FROM orders WHERE id = ?")
                        .bind(&tgt_oid)
                        .fetch_one(&mut *tx)
                        .await?,
                );
                let (disc_amt, vat_amt, total_amt) =
                    compute_order_totals(subtotal, &disc_type, disc_val, vat_pct);
                sqlx::query(
                    "UPDATE orders
                     SET subtotal = ?, discount_amount = ?, vat_amount = ?, total_amount = ?, updated_at = ?
                     WHERE id = ?",
                )
                .bind(subtotal)
                .bind(disc_amt)
                .bind(vat_amt)
                .bind(total_amt)
                .bind(now)
                .bind(&tgt_oid)
                .execute(&mut *tx)
                .await?;

                let remaining: i64 = sqlx::query_scalar(
                    "SELECT CAST(COUNT(*) AS BIGINT) FROM orders WHERE table_id = ? AND status = 'open'",
                )
                .bind(source_table_id)
                .fetch_one(&mut *tx)
                .await?;
                let src_status = if remaining == 0 { "available" } else { "occupied" };
                sqlx::query("UPDATE cafe_tables SET status = ?, updated_at = ? WHERE id = ?")
                    .bind(src_status)
                    .bind(now)
                    .bind(source_table_id)
                    .execute(&mut *tx)
                    .await?;
                sqlx::query("UPDATE cafe_tables SET status = 'occupied', updated_at = ? WHERE id = ?")
                    .bind(now)
                    .bind(&target_table_id)
                    .execute(&mut *tx)
                    .await?;
                tx.commit().await?;
                (src_oid, tgt_oid, moved)
            }
            Self::Postgres(pool) => {
                let mut tx = pool.begin().await?;
                let src_oid: String = if let Some(ref oid) = req.source_order_id {
                    sqlx::query_scalar(
                        "SELECT id FROM orders WHERE id = $1 AND table_id = $2 AND status = 'open'",
                    )
                    .bind(oid)
                    .bind(source_table_id)
                    .fetch_optional(&mut *tx)
                    .await?
                    .ok_or_else(|| {
                        AppError::BadRequest("Không tìm thấy đơn mở ở bàn nguồn.".to_string())
                    })?
                } else {
                    sqlx::query_scalar(
                        "SELECT id FROM orders WHERE table_id = $1 AND status = 'open' ORDER BY created_at ASC LIMIT 1",
                    )
                    .bind(source_table_id)
                    .fetch_optional(&mut *tx)
                    .await?
                    .ok_or_else(|| {
                        AppError::BadRequest("Bàn nguồn không có đơn hàng đang mở.".to_string())
                    })?
                };
                let tgt_oid: String = if let Some(ref oid) = req.target_order_id {
                    sqlx::query_scalar(
                        "SELECT id FROM orders WHERE id = $1 AND table_id = $2 AND status = 'open'",
                    )
                    .bind(oid)
                    .bind(&target_table_id)
                    .fetch_optional(&mut *tx)
                    .await?
                    .ok_or_else(|| {
                        AppError::BadRequest("Không tìm thấy đơn mở ở bàn đích.".to_string())
                    })?
                } else {
                    sqlx::query_scalar(
                        "SELECT id FROM orders WHERE table_id = $1 AND status = 'open' ORDER BY created_at ASC LIMIT 1",
                    )
                    .bind(&target_table_id)
                    .fetch_optional(&mut *tx)
                    .await?
                    .ok_or_else(|| {
                        AppError::BadRequest(
                            "Bàn đích không có đơn hàng đang mở để ghép. Hãy dùng chức năng Chuyển bàn.".to_string(),
                        )
                    })?
                };
                if src_oid == tgt_oid {
                    return Err(AppError::BadRequest("Không thể ghép cùng một đơn hàng.".to_string()));
                }

                let tgt_inv: String =
                    sqlx::query_scalar("SELECT invoice_number FROM orders WHERE id = $1")
                        .bind(&tgt_oid)
                        .fetch_one(&mut *tx)
                        .await?;

                let moved = sqlx::query("UPDATE order_items SET order_id = $1 WHERE order_id = $2")
                    .bind(&tgt_oid)
                    .bind(&src_oid)
                    .execute(&mut *tx)
                    .await?
                    .rows_affected() as i64;

                let reason = format!(
                    "Đã ghép từ {} sang {} ({})",
                    src_table.name, tgt_table.name, tgt_inv
                );
                sqlx::query(
                    "UPDATE orders
                     SET status = 'cancelled', subtotal = 0, discount_amount = 0, vat_amount = 0, total_amount = 0,
                         cancelled_at = $1, cancelled_by = $2, cancelled_reason = $3, updated_at = $4
                     WHERE id = $5",
                )
                .bind(now)
                .bind(actor_id)
                .bind(&reason)
                .bind(now)
                .bind(&src_oid)
                .execute(&mut *tx)
                .await?;

                let subtotal: i64 = sqlx::query_scalar(
                    "SELECT CAST(COALESCE(SUM(line_total), 0) AS BIGINT) FROM order_items WHERE order_id = $1",
                )
                .bind(&tgt_oid)
                .fetch_one(&mut *tx)
                .await?;
                let (disc_type, disc_val, vat_pct): (String, i64, i32) = sqlx::query_as(
                    "SELECT discount_type, discount_value, vat_percent FROM orders WHERE id = $1",
                )
                .bind(&tgt_oid)
                .fetch_one(&mut *tx)
                .await?;
                let (disc_amt, vat_amt, total_amt) =
                    compute_order_totals(subtotal, &disc_type, disc_val, vat_pct);
                sqlx::query(
                    "UPDATE orders
                     SET subtotal = $1, discount_amount = $2, vat_amount = $3, total_amount = $4, updated_at = $5
                     WHERE id = $6",
                )
                .bind(subtotal)
                .bind(disc_amt)
                .bind(vat_amt)
                .bind(total_amt)
                .bind(now)
                .bind(&tgt_oid)
                .execute(&mut *tx)
                .await?;

                let remaining: i64 = sqlx::query_scalar(
                    "SELECT CAST(COUNT(*) AS BIGINT) FROM orders WHERE table_id = $1 AND status = 'open'",
                )
                .bind(source_table_id)
                .fetch_one(&mut *tx)
                .await?;
                let src_status = if remaining == 0 { "available" } else { "occupied" };
                sqlx::query("UPDATE cafe_tables SET status = $1, updated_at = $2 WHERE id = $3")
                    .bind(src_status)
                    .bind(now)
                    .bind(source_table_id)
                    .execute(&mut *tx)
                    .await?;
                sqlx::query("UPDATE cafe_tables SET status = 'occupied', updated_at = $1 WHERE id = $2")
                    .bind(now)
                    .bind(&target_table_id)
                    .execute(&mut *tx)
                    .await?;
                tx.commit().await?;
                (src_oid, tgt_oid, moved)
            }
        };

        let order = self.get_order_detail(&tgt_order_id).await?;
        Ok(TableMergeResponse {
            source_order_id: src_order_id,
            target_order_id: tgt_order_id,
            merged_item_count: merged_count,
            order,
        })
    }
}
