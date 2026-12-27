use chrono::Utc;
use sqlx::{Postgres, QueryBuilder, Sqlite};
use uuid::Uuid;

use crate::{
    db::DbPool,
    error::{AppError, AppResult},
    models::{
        CategoryBreakdown, CreateItemRequest, DashboardSummary, Item, ListItemsQuery,
        UpdateItemRequest, validate_status,
    },
};

#[derive(sqlx::FromRow)]
struct CategoryRow {
    category: String,
    count: i64,
    total_value: f64,
}

impl DbPool {
    pub async fn seed_demo_items_if_empty(&self) -> AppResult<()> {
        let count: i64 = match self {
            Self::Sqlite(pool) => sqlx::query_scalar("SELECT COUNT(*) FROM items")
                .fetch_one(pool)
                .await?,
            Self::Postgres(pool) => sqlx::query_scalar("SELECT COUNT(*) FROM items")
                .fetch_one(pool)
                .await?,
        };

        if count > 0 {
            return Ok(());
        }

        let samples = vec![
            (
                "API Gateway Setup",
                "Engineering",
                "completed",
                4200.0,
                "Core Axum routing, CORS, and health probes configured.",
            ),
            (
                "PostgreSQL Production Migration",
                "Infrastructure",
                "active",
                6500.0,
                "Switch DATABASE_URL to postgres:// when deploying to staging/prod.",
            ),
            (
                "Q4 Revenue Analytics Module",
                "Finance",
                "active",
                12800.0,
                "Extend summary endpoint with time-series aggregations.",
            ),
            (
                "User Authentication & RBAC",
                "Security",
                "pending",
                5400.0,
                "JWT / session middleware planned on top of this base.",
            ),
            (
                "Docker Compose CI Pipeline",
                "Infrastructure",
                "completed",
                3100.0,
                "Multi-stage Rust + React/Nginx containers ready to build.",
            ),
            (
                "Customer Onboarding Funnel",
                "Operations",
                "pending",
                3900.0,
                "Track funnel conversion metrics in dashboard cards.",
            ),
        ];

        for (title, category, status, value, notes) in samples {
            self.create_item(CreateItemRequest {
                title: title.to_string(),
                category: category.to_string(),
                status: status.to_string(),
                value,
                notes: notes.to_string(),
            })
            .await?;
        }

        tracing::info!("Seeded initial demo items");
        Ok(())
    }

    pub async fn list_items(&self, filter: &ListItemsQuery) -> AppResult<Vec<Item>> {
        match self {
            Self::Sqlite(pool) => {
                let mut qb: QueryBuilder<Sqlite> = QueryBuilder::new(
                    "SELECT id, title, category, status, value, notes, created_at, updated_at FROM items WHERE 1=1",
                );

                if let Some(status) = filter.status.as_deref().filter(|s| !s.is_empty()) {
                    qb.push(" AND status = ").push_bind(status);
                }
                if let Some(category) = filter.category.as_deref().filter(|c| !c.is_empty()) {
                    qb.push(" AND category = ").push_bind(category);
                }
                if let Some(search) = filter.search.as_deref().filter(|s| !s.trim().is_empty()) {
                    let pattern = format!("%{}%", search.trim());
                    qb.push(" AND (LOWER(title) LIKE LOWER(")
                        .push_bind(pattern.clone())
                        .push(") OR LOWER(notes) LIKE LOWER(")
                        .push_bind(pattern)
                        .push("))");
                }

                qb.push(" ORDER BY created_at DESC");

                let rows = qb.build_query_as::<Item>().fetch_all(pool).await?;
                Ok(rows)
            }
            Self::Postgres(pool) => {
                let mut qb: QueryBuilder<Postgres> = QueryBuilder::new(
                    "SELECT id, title, category, status, value, notes, created_at, updated_at FROM items WHERE 1=1",
                );

                if let Some(status) = filter.status.as_deref().filter(|s| !s.is_empty()) {
                    qb.push(" AND status = ").push_bind(status);
                }
                if let Some(category) = filter.category.as_deref().filter(|c| !c.is_empty()) {
                    qb.push(" AND category = ").push_bind(category);
                }
                if let Some(search) = filter.search.as_deref().filter(|s| !s.trim().is_empty()) {
                    let pattern = format!("%{}%", search.trim());
                    qb.push(" AND (title ILIKE ")
                        .push_bind(pattern.clone())
                        .push(" OR notes ILIKE ")
                        .push_bind(pattern)
                        .push(")");
                }

                qb.push(" ORDER BY created_at DESC");

                let rows = qb.build_query_as::<Item>().fetch_all(pool).await?;
                Ok(rows)
            }
        }
    }

    pub async fn get_item(&self, id: &str) -> AppResult<Item> {
        let item = match self {
            Self::Sqlite(pool) => sqlx::query_as::<_, Item>(
                "SELECT id, title, category, status, value, notes, created_at, updated_at FROM items WHERE id = ?",
            )
            .bind(id)
            .fetch_optional(pool)
            .await?,
            Self::Postgres(pool) => sqlx::query_as::<_, Item>(
                "SELECT id, title, category, status, value, notes, created_at, updated_at FROM items WHERE id = $1",
            )
            .bind(id)
            .fetch_optional(pool)
            .await?,
        };

        item.ok_or(AppError::NotFound)
    }

    pub async fn create_item(&self, req: CreateItemRequest) -> AppResult<Item> {
        let title = req.title.trim().to_string();
        let category = req.category.trim().to_string();
        if title.is_empty() {
            return Err(AppError::BadRequest("Title is required".to_string()));
        }
        if category.is_empty() {
            return Err(AppError::BadRequest("Category is required".to_string()));
        }
        validate_status(&req.status).map_err(AppError::BadRequest)?;

        let now = Utc::now();
        let item = Item {
            id: Uuid::new_v4().to_string(),
            title,
            category,
            status: req.status,
            value: req.value,
            notes: req.notes.trim().to_string(),
            created_at: now,
            updated_at: now,
        };

        match self {
            Self::Sqlite(pool) => {
                sqlx::query(
                    "INSERT INTO items (id, title, category, status, value, notes, created_at, updated_at)
                     VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
                )
                .bind(&item.id)
                .bind(&item.title)
                .bind(&item.category)
                .bind(&item.status)
                .bind(item.value)
                .bind(&item.notes)
                .bind(item.created_at)
                .bind(item.updated_at)
                .execute(pool)
                .await?;
            }
            Self::Postgres(pool) => {
                sqlx::query(
                    "INSERT INTO items (id, title, category, status, value, notes, created_at, updated_at)
                     VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
                )
                .bind(&item.id)
                .bind(&item.title)
                .bind(&item.category)
                .bind(&item.status)
                .bind(item.value)
                .bind(&item.notes)
                .bind(item.created_at)
                .bind(item.updated_at)
                .execute(pool)
                .await?;
            }
        }

        Ok(item)
    }

    pub async fn update_item(&self, id: &str, req: UpdateItemRequest) -> AppResult<Item> {
        let mut current = self.get_item(id).await?;

        if let Some(title) = req.title {
            let trimmed = title.trim().to_string();
            if trimmed.is_empty() {
                return Err(AppError::BadRequest("Title cannot be empty".to_string()));
            }
            current.title = trimmed;
        }
        if let Some(category) = req.category {
            let trimmed = category.trim().to_string();
            if trimmed.is_empty() {
                return Err(AppError::BadRequest("Category cannot be empty".to_string()));
            }
            current.category = trimmed;
        }
        if let Some(status) = req.status {
            validate_status(&status).map_err(AppError::BadRequest)?;
            current.status = status;
        }
        if let Some(value) = req.value {
            current.value = value;
        }
        if let Some(notes) = req.notes {
            current.notes = notes.trim().to_string();
        }
        current.updated_at = Utc::now();

        match self {
            Self::Sqlite(pool) => {
                sqlx::query(
                    "UPDATE items
                     SET title = ?, category = ?, status = ?, value = ?, notes = ?, updated_at = ?
                     WHERE id = ?",
                )
                .bind(&current.title)
                .bind(&current.category)
                .bind(&current.status)
                .bind(current.value)
                .bind(&current.notes)
                .bind(current.updated_at)
                .bind(&current.id)
                .execute(pool)
                .await?;
            }
            Self::Postgres(pool) => {
                sqlx::query(
                    "UPDATE items
                     SET title = $1, category = $2, status = $3, value = $4, notes = $5, updated_at = $6
                     WHERE id = $7",
                )
                .bind(&current.title)
                .bind(&current.category)
                .bind(&current.status)
                .bind(current.value)
                .bind(&current.notes)
                .bind(current.updated_at)
                .bind(&current.id)
                .execute(pool)
                .await?;
            }
        }

        Ok(current)
    }

    pub async fn delete_item(&self, id: &str) -> AppResult<()> {
        let affected = match self {
            Self::Sqlite(pool) => sqlx::query("DELETE FROM items WHERE id = ?")
                .bind(id)
                .execute(pool)
                .await?
                .rows_affected(),
            Self::Postgres(pool) => sqlx::query("DELETE FROM items WHERE id = $1")
                .bind(id)
                .execute(pool)
                .await?
                .rows_affected(),
        };

        if affected == 0 {
            return Err(AppError::NotFound);
        }

        Ok(())
    }

    pub async fn dashboard_summary(&self) -> AppResult<DashboardSummary> {
        let summary_sql = "
            SELECT
                CAST(COUNT(*) AS BIGINT) AS total_items,
                CAST(COALESCE(SUM(CASE WHEN status = 'active' THEN 1 ELSE 0 END), 0) AS BIGINT) AS active_items,
                CAST(COALESCE(SUM(CASE WHEN status = 'pending' THEN 1 ELSE 0 END), 0) AS BIGINT) AS pending_items,
                CAST(COALESCE(SUM(CASE WHEN status = 'completed' THEN 1 ELSE 0 END), 0) AS BIGINT) AS completed_items,
                CAST(COALESCE(SUM(value), 0) AS DOUBLE PRECISION) AS total_value
            FROM items
        ";

        let category_sql = "
            SELECT
                category,
                CAST(COUNT(*) AS BIGINT) AS count,
                CAST(COALESCE(SUM(value), 0) AS DOUBLE PRECISION) AS total_value
            FROM items
            GROUP BY category
            ORDER BY total_value DESC, category ASC
        ";

        let (total_items, active_items, pending_items, completed_items, total_value): (
            i64,
            i64,
            i64,
            i64,
            f64,
        ) = match self {
            Self::Sqlite(pool) => sqlx::query_as(summary_sql).fetch_one(pool).await?,
            Self::Postgres(pool) => sqlx::query_as(summary_sql).fetch_one(pool).await?,
        };

        let categories: Vec<CategoryRow> = match self {
            Self::Sqlite(pool) => sqlx::query_as(category_sql).fetch_all(pool).await?,
            Self::Postgres(pool) => sqlx::query_as(category_sql).fetch_all(pool).await?,
        };

        Ok(DashboardSummary {
            total_items,
            active_items,
            pending_items,
            completed_items,
            total_value,
            by_category: categories
                .into_iter()
                .map(|row| CategoryBreakdown {
                    category: row.category,
                    count: row.count,
                    total_value: row.total_value,
                })
                .collect(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn sqlite_crud_and_summary_work() {
        let db = DbPool::connect("sqlite::memory:").await.unwrap();
        db.run_migrations().await.unwrap();

        let created = db
            .create_item(CreateItemRequest {
                title: "Test metric".into(),
                category: "Engineering".into(),
                status: "active".into(),
                value: 1500.0,
                notes: "Initial test item".into(),
            })
            .await
            .unwrap();

        let listed = db
            .list_items(&ListItemsQuery {
                search: Some("metric".into()),
                ..Default::default()
            })
            .await
            .unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].id, created.id);

        let updated = db
            .update_item(
                &created.id,
                UpdateItemRequest {
                    title: None,
                    category: None,
                    status: Some("completed".into()),
                    value: Some(2000.0),
                    notes: None,
                },
            )
            .await
            .unwrap();
        assert_eq!(updated.status, "completed");
        assert_eq!(updated.value, 2000.0);

        let summary = db.dashboard_summary().await.unwrap();
        assert_eq!(summary.total_items, 1);
        assert_eq!(summary.completed_items, 1);
        assert_eq!(summary.total_value, 2000.0);
        assert_eq!(summary.by_category.len(), 1);

        db.delete_item(&created.id).await.unwrap();
        let after = db.list_items(&ListItemsQuery::default()).await.unwrap();
        assert!(after.is_empty());
    }
}
