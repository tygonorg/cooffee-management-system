use chrono::Utc;
use sqlx::{Postgres, QueryBuilder, Sqlite};
use uuid::Uuid;

use crate::{
    db::DbPool,
    error::AppResult,
    models::{AuditLogEntry, AuditLogListResponse, AuditLogQuery, NewAuditLog},
};

impl DbPool {
    pub async fn record_audit_log(&self, entry: NewAuditLog) -> AppResult<()> {
        let id = Uuid::new_v4().to_string();
        let details_json =
            serde_json::to_string(&entry.details).unwrap_or_else(|_| "{}".to_string());
        let created_at = Utc::now();

        match self {
            Self::Sqlite(pool) => {
                sqlx::query(
                    "INSERT INTO audit_logs (id, user_id, action, entity_type, entity_id, details_json, created_at)
                     VALUES (?, ?, ?, ?, ?, ?, ?)",
                )
                .bind(&id)
                .bind(&entry.user_id)
                .bind(&entry.action)
                .bind(&entry.entity_type)
                .bind(&entry.entity_id)
                .bind(&details_json)
                .bind(created_at)
                .execute(pool)
                .await?;
            }
            Self::Postgres(pool) => {
                sqlx::query(
                    "INSERT INTO audit_logs (id, user_id, action, entity_type, entity_id, details_json, created_at)
                     VALUES ($1, $2, $3, $4, $5, $6, $7)",
                )
                .bind(&id)
                .bind(&entry.user_id)
                .bind(&entry.action)
                .bind(&entry.entity_type)
                .bind(&entry.entity_id)
                .bind(&details_json)
                .bind(created_at)
                .execute(pool)
                .await?;
            }
        }
        Ok(())
    }

    pub async fn count_audit_logs(&self) -> AppResult<i64> {
        let count: i64 = match self {
            Self::Sqlite(pool) => {
                sqlx::query_scalar("SELECT CAST(COUNT(*) AS BIGINT) FROM audit_logs")
                    .fetch_one(pool)
                    .await?
            }
            Self::Postgres(pool) => {
                sqlx::query_scalar("SELECT CAST(COUNT(*) AS BIGINT) FROM audit_logs")
                    .fetch_one(pool)
                    .await?
            }
        };
        Ok(count)
    }

    pub async fn list_audit_logs(&self, query: &AuditLogQuery) -> AppResult<AuditLogListResponse> {
        let page = query.page.unwrap_or(1).max(1);
        let page_size = query.page_size.unwrap_or(20).clamp(1, 100);
        let offset = (page - 1).saturating_mul(page_size);

        let (items, total) = match self {
            Self::Sqlite(pool) => {
                let search_needle = query
                    .search
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_lowercase);

                if let Some(needle) = search_needle {
                    // SQLite's built-in LOWER()/LIKE only case-folds ASCII, so filter Unicode search in Rust.
                    let mut data_qb: QueryBuilder<Sqlite> = QueryBuilder::new(
                        "SELECT a.id, a.user_id, u.username, u.full_name AS user_full_name,
                                a.action, a.entity_type, a.entity_id, a.details_json, a.created_at
                         FROM audit_logs a
                         LEFT JOIN users u ON u.id = a.user_id
                         WHERE 1=1",
                    );
                    push_sqlite_filters(&mut data_qb, query);
                    data_qb.push(" ORDER BY a.created_at DESC");

                    let rows = data_qb
                        .build_query_as::<AuditLogEntry>()
                        .fetch_all(pool)
                        .await?;
                    let filtered: Vec<AuditLogEntry> = rows
                        .into_iter()
                        .filter(|entry| matches_audit_search(entry, &needle))
                        .collect();
                    let total = filtered.len() as i64;
                    let start = usize::try_from(offset).unwrap_or(usize::MAX);
                    let limit = usize::try_from(page_size).unwrap_or(0);
                    let items = filtered.into_iter().skip(start).take(limit).collect();
                    (items, total)
                } else {
                    let mut count_qb: QueryBuilder<Sqlite> = QueryBuilder::new(
                        "SELECT CAST(COUNT(*) AS BIGINT)
                         FROM audit_logs a
                         LEFT JOIN users u ON u.id = a.user_id
                         WHERE 1=1",
                    );
                    push_sqlite_filters(&mut count_qb, query);
                    let total: i64 = count_qb.build_query_scalar().fetch_one(pool).await?;

                    let mut data_qb: QueryBuilder<Sqlite> = QueryBuilder::new(
                        "SELECT a.id, a.user_id, u.username, u.full_name AS user_full_name,
                                a.action, a.entity_type, a.entity_id, a.details_json, a.created_at
                         FROM audit_logs a
                         LEFT JOIN users u ON u.id = a.user_id
                         WHERE 1=1",
                    );
                    push_sqlite_filters(&mut data_qb, query);
                    data_qb
                        .push(" ORDER BY a.created_at DESC LIMIT ")
                        .push_bind(page_size)
                        .push(" OFFSET ")
                        .push_bind(offset);

                    let items = data_qb
                        .build_query_as::<AuditLogEntry>()
                        .fetch_all(pool)
                        .await?;
                    (items, total)
                }
            }
            Self::Postgres(pool) => {
                let mut count_qb: QueryBuilder<Postgres> = QueryBuilder::new(
                    "SELECT CAST(COUNT(*) AS BIGINT)
                     FROM audit_logs a
                     LEFT JOIN users u ON u.id = a.user_id
                     WHERE 1=1",
                );
                push_postgres_filters(&mut count_qb, query);
                let total: i64 = count_qb.build_query_scalar().fetch_one(pool).await?;

                let mut data_qb: QueryBuilder<Postgres> = QueryBuilder::new(
                    "SELECT a.id, a.user_id, u.username, u.full_name AS user_full_name,
                            a.action, a.entity_type, a.entity_id, a.details_json, a.created_at
                     FROM audit_logs a
                     LEFT JOIN users u ON u.id = a.user_id
                     WHERE 1=1",
                );
                push_postgres_filters(&mut data_qb, query);
                data_qb
                    .push(" ORDER BY a.created_at DESC LIMIT ")
                    .push_bind(page_size)
                    .push(" OFFSET ")
                    .push_bind(offset);

                let items = data_qb
                    .build_query_as::<AuditLogEntry>()
                    .fetch_all(pool)
                    .await?;
                (items, total)
            }
        };

        let total_pages = if total == 0 {
            1
        } else {
            (total + page_size - 1) / page_size
        };

        Ok(AuditLogListResponse {
            items,
            total,
            page,
            page_size,
            total_pages,
        })
    }
}

fn push_sqlite_filters<'a>(qb: &mut QueryBuilder<'a, Sqlite>, query: &'a AuditLogQuery) {
    if let Some(action) = query.action.as_deref().filter(|s| !s.trim().is_empty()) {
        qb.push(" AND a.action = ").push_bind(action.trim());
    }
    if let Some(entity_type) = query.entity_type.as_deref().filter(|s| !s.trim().is_empty()) {
        qb.push(" AND a.entity_type = ")
            .push_bind(entity_type.trim());
    }
    if let Some(user_id) = query.user_id.as_deref().filter(|s| !s.trim().is_empty()) {
        qb.push(" AND a.user_id = ").push_bind(user_id.trim());
    }
}

fn matches_audit_search(entry: &AuditLogEntry, needle: &str) -> bool {
    entry.action.to_lowercase().contains(needle)
        || entry.details_json.to_lowercase().contains(needle)
        || entry
            .username
            .as_deref()
            .map(|s| s.to_lowercase().contains(needle))
            .unwrap_or(false)
        || entry
            .user_full_name
            .as_deref()
            .map(|s| s.to_lowercase().contains(needle))
            .unwrap_or(false)
}

fn push_postgres_filters<'a>(qb: &mut QueryBuilder<'a, Postgres>, query: &'a AuditLogQuery) {
    if let Some(action) = query.action.as_deref().filter(|s| !s.trim().is_empty()) {
        qb.push(" AND a.action = ").push_bind(action.trim());
    }
    if let Some(entity_type) = query.entity_type.as_deref().filter(|s| !s.trim().is_empty()) {
        qb.push(" AND a.entity_type = ")
            .push_bind(entity_type.trim());
    }
    if let Some(user_id) = query.user_id.as_deref().filter(|s| !s.trim().is_empty()) {
        qb.push(" AND a.user_id = ").push_bind(user_id.trim());
    }
    if let Some(search) = query.search.as_deref().filter(|s| !s.trim().is_empty()) {
        let pattern = format!("%{}%", search.trim());
        qb.push(" AND (a.action ILIKE ")
            .push_bind(pattern.clone())
            .push(" OR a.details_json ILIKE ")
            .push_bind(pattern.clone())
            .push(" OR COALESCE(u.username, '') ILIKE ")
            .push_bind(pattern.clone())
            .push(" OR COALESCE(u.full_name, '') ILIKE ")
            .push_bind(pattern)
            .push(")");
    }
}
