use std::path::{Component, Path, PathBuf};

use chrono::Utc;
use serde_json::{Map, Value, json};
use sqlx::{
    Column, Row,
    sqlite::{SqliteConnectOptions, SqlitePoolOptions},
};
use uuid::Uuid;

use crate::{
    db::{DbPool, time},
    error::{AppError, AppResult},
    models::{BackupRecordRow, BackupRecordView, BackupVerifyResponse},
};

const LOGICAL_SNAPSHOT_TABLES: &[&str] = &[
    "users",
    "store_settings",
    "categories",
    "products",
    "product_variants",
    "modifier_groups",
    "modifier_options",
    "zones",
    "cafe_tables",
    "orders",
    "order_items",
    "payments",
    "cash_ledger",
    "shifts",
    "cash_movements",
    "suppliers",
    "ingredients",
    "recipes",
    "purchase_orders",
    "customers",
    "promotions",
    "fund_accounts",
    "financial_transactions",
    "expense_categories",
    "expenses",
    "staff_profiles",
    "work_schedules",
    "attendances",
    "qr_order_requests",
    "audit_logs",
];

fn validate_safe_filename(filename: &str) -> AppResult<&str> {
    if filename.is_empty()
        || filename.contains('\0')
        || filename.contains('/')
        || filename.contains('\\')
        || filename.contains("..")
    {
        return Err(AppError::BadRequest("Tên file sao lưu không hợp lệ.".to_string()));
    }
    let path = Path::new(filename);
    let mut comps = path.components();
    match (comps.next(), comps.next()) {
        (Some(Component::Normal(_)), None) => Ok(filename),
        _ => Err(AppError::BadRequest("Tên file sao lưu không hợp lệ.".to_string())),
    }
}

pub fn resolve_existing_backup_path(backup_dir: &str, filename: &str) -> AppResult<PathBuf> {
    let safe_name = validate_safe_filename(filename)?;
    let dir_path = Path::new(backup_dir);
    let canonical_dir = std::fs::canonicalize(dir_path)
        .map_err(|_| AppError::NotFound)?;
    let candidate = canonical_dir.join(safe_name);
    let canonical_file = std::fs::canonicalize(&candidate)
        .map_err(|_| AppError::NotFound)?;
    if !canonical_file.starts_with(&canonical_dir) {
        return Err(AppError::Forbidden(
            "Truy cập đường dẫn sao lưu ngoài thư mục cho phép bị chặn.".to_string(),
        ));
    }
    Ok(canonical_file)
}

fn check_backup_exists(backup_dir: &str, filename: &str) -> bool {
    resolve_existing_backup_path(backup_dir, filename)
        .map(|p| p.is_file())
        .unwrap_or(false)
}

fn is_sqlite_in_memory(database_url: &str) -> bool {
    let lower = database_url.to_lowercase();
    lower.contains(":memory:") || lower.contains("mode=memory")
}

impl DbPool {
    pub async fn count_backups(&self) -> AppResult<i64> {
        let count: i64 = match self {
            Self::Sqlite(pool) => {
                sqlx::query_scalar("SELECT CAST(COUNT(*) AS BIGINT) FROM backup_records")
                    .fetch_one(pool)
                    .await?
            }
            Self::Postgres(pool) => {
                sqlx::query_scalar("SELECT CAST(COUNT(*) AS BIGINT) FROM backup_records")
                    .fetch_one(pool)
                    .await?
            }
        };
        Ok(count)
    }

    pub async fn list_backups(&self, backup_dir: &str) -> AppResult<Vec<BackupRecordView>> {
        let rows = match self {
            Self::Sqlite(pool) => {
                sqlx::query_as::<_, BackupRecordRow>(
                    "SELECT b.id, b.filename, b.driver, b.size_bytes, b.created_by,
                            u.full_name AS created_by_name, b.note, b.created_at
                     FROM backup_records b
                     LEFT JOIN users u ON u.id = b.created_by
                     ORDER BY b.created_at DESC",
                )
                .fetch_all(pool)
                .await?
            }
            Self::Postgres(pool) => {
                sqlx::query_as::<_, BackupRecordRow>(
                    "SELECT b.id, b.filename, b.driver, b.size_bytes, b.created_by,
                            u.full_name AS created_by_name, b.note, b.created_at
                     FROM backup_records b
                     LEFT JOIN users u ON u.id = b.created_by
                     ORDER BY b.created_at DESC",
                )
                .fetch_all(pool)
                .await?
            }
        };

        Ok(rows
            .into_iter()
            .map(|r| {
                let exists = check_backup_exists(backup_dir, &r.filename);
                BackupRecordView {
                    id: r.id,
                    filename: r.filename,
                    driver: r.driver,
                    size_bytes: r.size_bytes,
                    created_by: r.created_by,
                    created_by_name: r.created_by_name,
                    note: r.note,
                    file_exists: exists,
                    created_at: r.created_at,
                }
            })
            .collect())
    }

    pub async fn get_backup_record(&self, id: &str) -> AppResult<BackupRecordRow> {
        let row = match self {
            Self::Sqlite(pool) => {
                sqlx::query_as::<_, BackupRecordRow>(
                    "SELECT b.id, b.filename, b.driver, b.size_bytes, b.created_by,
                            u.full_name AS created_by_name, b.note, b.created_at
                     FROM backup_records b
                     LEFT JOIN users u ON u.id = b.created_by
                     WHERE b.id = ?",
                )
                .bind(id)
                .fetch_optional(pool)
                .await?
            }
            Self::Postgres(pool) => {
                sqlx::query_as::<_, BackupRecordRow>(
                    "SELECT b.id, b.filename, b.driver, b.size_bytes, b.created_by,
                            u.full_name AS created_by_name, b.note, b.created_at
                     FROM backup_records b
                     LEFT JOIN users u ON u.id = b.created_by
                     WHERE b.id = $1",
                )
                .bind(id)
                .fetch_optional(pool)
                .await?
            }
        };
        row.ok_or(AppError::NotFound)
    }

    pub async fn create_backup(
        &self,
        database_url: &str,
        backup_dir: &str,
        note: &str,
        actor_id: &str,
        tz: &str,
    ) -> AppResult<BackupRecordView> {
        std::fs::create_dir_all(backup_dir).map_err(|e| {
            AppError::Internal(format!("Không thể tạo thư mục sao lưu '{}': {}", backup_dir, e))
        })?;
        let canonical_dir = std::fs::canonicalize(backup_dir).map_err(|e| {
            AppError::Internal(format!("Không thể xác định đường dẫn thư mục sao lưu: {}", e))
        })?;

        let now = Utc::now();
        let offset = time::parse_timezone_offset(tz);
        let stamp = now.with_timezone(&offset).format("%Y%m%d-%H%M%S").to_string();
        let id = Uuid::new_v4().to_string();
        let short = &id[..8];
        let driver = self.driver_name().to_string();

        let (filename, target_path) = match self {
            Self::Sqlite(pool) => {
                if !is_sqlite_in_memory(database_url) {
                    let fname = format!("backup-sqlite-{}-{}.db", stamp, short);
                    let path = canonical_dir.join(&fname);
                    let path_str = path.to_string_lossy().to_string();
                    sqlx::query("VACUUM INTO ?")
                        .bind(&path_str)
                        .execute(pool)
                        .await
                        .map_err(|e| {
                            AppError::Internal(format!("Lỗi SQLite VACUUM INTO: {}", e))
                        })?;
                    (fname, path)
                } else {
                    let fname = format!("backup-sqlite-{}-{}.json", stamp, short);
                    let path = canonical_dir.join(&fname);
                    let payload = self.build_logical_json_snapshot(now).await?;
                    let bytes = serde_json::to_vec_pretty(&payload).map_err(|e| {
                        AppError::Internal(format!("Lỗi tạo bản sao lưu JSON: {}", e))
                    })?;
                    std::fs::write(&path, bytes).map_err(|e| {
                        AppError::Internal(format!("Không thể ghi file sao lưu: {}", e))
                    })?;
                    (fname, path)
                }
            }
            Self::Postgres(_) => {
                let sql_fname = format!("backup-postgres-{}-{}.sql", stamp, short);
                let sql_path = canonical_dir.join(&sql_fname);
                let pg_dump_ok = try_run_pg_dump(database_url, &sql_path).await;
                if pg_dump_ok {
                    (sql_fname, sql_path)
                } else {
                    let _ = std::fs::remove_file(&sql_path);
                    let json_fname = format!("backup-postgres-{}-{}.json", stamp, short);
                    let json_path = canonical_dir.join(&json_fname);
                    let payload = self.build_logical_json_snapshot(now).await?;
                    let bytes = serde_json::to_vec_pretty(&payload).map_err(|e| {
                        AppError::Internal(format!("Lỗi tạo bản sao lưu JSON PostgreSQL: {}", e))
                    })?;
                    std::fs::write(&json_path, bytes).map_err(|e| {
                        AppError::Internal(format!("Không thể ghi file sao lưu JSON: {}", e))
                    })?;
                    (json_fname, json_path)
                }
            }
        };

        let size_bytes = std::fs::metadata(&target_path)
            .map(|m| m.len() as i64)
            .unwrap_or(0);
        let clean_note = note.trim().chars().take(300).collect::<String>();

        match self {
            Self::Sqlite(pool) => {
                let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
                sqlx::query(
                    "INSERT INTO backup_records (id, filename, driver, size_bytes, created_by, note, created_at)
                     VALUES (?, ?, ?, ?, ?, ?, ?)",
                )
                .bind(&id)
                .bind(&filename)
                .bind(&driver)
                .bind(size_bytes)
                .bind(actor_id)
                .bind(&clean_note)
                .bind(now)
                .execute(&mut *tx)
                .await?;
                tx.commit().await?;
            }
            Self::Postgres(pool) => {
                let mut tx = pool.begin().await?;
                sqlx::query("SELECT pg_advisory_xact_lock(71007)")
                    .execute(&mut *tx)
                    .await?;
                sqlx::query(
                    "INSERT INTO backup_records (id, filename, driver, size_bytes, created_by, note, created_at)
                     VALUES ($1, $2, $3, $4, $5, $6, $7)",
                )
                .bind(&id)
                .bind(&filename)
                .bind(&driver)
                .bind(size_bytes)
                .bind(actor_id)
                .bind(&clean_note)
                .bind(now)
                .execute(&mut *tx)
                .await?;
                tx.commit().await?;
            }
        }

        let row = self.get_backup_record(&id).await?;
        Ok(BackupRecordView {
            id: row.id,
            filename: row.filename,
            driver: row.driver,
            size_bytes: row.size_bytes,
            created_by: row.created_by,
            created_by_name: row.created_by_name,
            note: row.note,
            file_exists: true,
            created_at: row.created_at,
        })
    }

    pub async fn verify_backup(&self, backup_dir: &str, id: &str) -> AppResult<BackupVerifyResponse> {
        let record = self.get_backup_record(id).await?;
        let checked_at = Utc::now();

        let safe_path = match resolve_existing_backup_path(backup_dir, &record.filename) {
            Ok(p) if p.is_file() => p,
            _ => {
                return Ok(BackupVerifyResponse {
                    id: record.id,
                    filename: record.filename,
                    driver: record.driver,
                    ok: false,
                    file_exists: false,
                    size_bytes: 0,
                    table_count: 0,
                    integrity_message: "File sao lưu không tồn tại trên đĩa.".to_string(),
                    checked_at,
                });
            }
        };

        let size_bytes = std::fs::metadata(&safe_path)
            .map(|m| m.len() as i64)
            .unwrap_or(0);

        if record.filename.ends_with(".db") {
            let options = SqliteConnectOptions::new()
                .filename(&safe_path)
                .read_only(true);
            let pool = match SqlitePoolOptions::new()
                .max_connections(1)
                .connect_with(options)
                .await
            {
                Ok(p) => p,
                Err(e) => {
                    return Ok(BackupVerifyResponse {
                        id: record.id,
                        filename: record.filename,
                        driver: record.driver,
                        ok: false,
                        file_exists: true,
                        size_bytes,
                        table_count: 0,
                        integrity_message: format!("Không thể mở file SQLite backup: {}", e),
                        checked_at,
                    });
                }
            };

            let checks: Vec<String> = sqlx::query_scalar("PRAGMA integrity_check")
                .fetch_all(&pool)
                .await
                .unwrap_or_else(|e| vec![format!("error: {}", e)]);
            let table_count: i64 = sqlx::query_scalar(
                "SELECT CAST(COUNT(*) AS BIGINT) FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'",
            )
            .fetch_one(&pool)
            .await
            .unwrap_or(0);
            pool.close().await;

            let ok = checks.len() == 1 && checks[0].eq_ignore_ascii_case("ok");
            let msg = if ok {
                format!(
                    "Toàn vẹn SQLite OK (PRAGMA integrity_check = ok, {} bảng).",
                    table_count
                )
            } else {
                format!("Phát hiện lỗi toàn vẹn SQLite: {}", checks.join("; "))
            };
            return Ok(BackupVerifyResponse {
                id: record.id,
                filename: record.filename,
                driver: record.driver,
                ok,
                file_exists: true,
                size_bytes,
                table_count,
                integrity_message: msg,
                checked_at,
            });
        }

        if record.filename.ends_with(".json") {
            let raw = std::fs::read(&safe_path).unwrap_or_default();
            match serde_json::from_slice::<Value>(&raw) {
                Ok(val) => {
                    let table_count = val
                        .get("tables")
                        .and_then(|t| t.as_object())
                        .map(|m| m.len() as i64)
                        .unwrap_or(0);
                    let ok = !raw.is_empty() && val.is_object() && table_count > 0;
                    return Ok(BackupVerifyResponse {
                        id: record.id,
                        filename: record.filename,
                        driver: record.driver,
                        ok,
                        file_exists: true,
                        size_bytes,
                        table_count,
                        integrity_message: if ok {
                            format!(
                                "Bản sao lưu JSON hợp lệ ({} bảng dữ liệu).",
                                table_count
                            )
                        } else {
                            "File JSON sao lưu thiếu cấu trúc dữ liệu bảng.".to_string()
                        },
                        checked_at,
                    });
                }
                Err(e) => {
                    return Ok(BackupVerifyResponse {
                        id: record.id,
                        filename: record.filename,
                        driver: record.driver,
                        ok: false,
                        file_exists: true,
                        size_bytes,
                        table_count: 0,
                        integrity_message: format!("File JSON bị lỗi cú pháp: {}", e),
                        checked_at,
                    });
                }
            }
        }

        // .sql dump check
        let text = std::fs::read_to_string(&safe_path).unwrap_or_default();
        let table_count = text
            .lines()
            .filter(|line| line.trim_start().starts_with("CREATE TABLE"))
            .count() as i64;
        let ok = !text.trim().is_empty()
            && (table_count > 0
                || text.contains("PostgreSQL database dump")
                || text.contains("INSERT INTO")
                || text.contains("COPY "));
        Ok(BackupVerifyResponse {
            id: record.id,
            filename: record.filename,
            driver: record.driver,
            ok,
            file_exists: true,
            size_bytes,
            table_count,
            integrity_message: if ok {
                format!(
                    "File SQL dump hợp lệ ({} lệnh CREATE TABLE).",
                    table_count
                )
            } else {
                "File SQL dump trống hoặc không đúng định dạng.".to_string()
            },
            checked_at,
        })
    }

    pub async fn delete_backup(&self, backup_dir: &str, id: &str) -> AppResult<BackupRecordRow> {
        let record = self.get_backup_record(id).await?;
        if let Ok(safe_path) = resolve_existing_backup_path(backup_dir, &record.filename) {
            if safe_path.is_file() {
                std::fs::remove_file(&safe_path).map_err(|e| {
                    AppError::Internal(format!("Không thể xóa file sao lưu trên đĩa: {}", e))
                })?;
            }
        }
        match self {
            Self::Sqlite(pool) => {
                let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
                sqlx::query("DELETE FROM backup_records WHERE id = ?")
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
                sqlx::query("DELETE FROM backup_records WHERE id = $1")
                    .bind(id)
                    .execute(&mut *tx)
                    .await?;
                tx.commit().await?;
            }
        }
        Ok(record)
    }

    async fn build_logical_json_snapshot(&self, now: chrono::DateTime<Utc>) -> AppResult<Value> {
        let mut tables_map = Map::new();
        for &table in LOGICAL_SNAPSHOT_TABLES {
            let count_sql = format!("SELECT CAST(COUNT(*) AS BIGINT) FROM {}", table);
            let rows_json = match self {
                Self::Sqlite(pool) => {
                    let count: i64 = sqlx::query_scalar(&count_sql)
                        .fetch_one(pool)
                        .await
                        .unwrap_or(0);
                    let query_sql = format!("SELECT * FROM {}", table);
                    let rows = sqlx::query(&query_sql).fetch_all(pool).await.unwrap_or_default();
                    let items: Vec<Value> = rows.into_iter().map(sqlite_row_to_json).collect();
                    json!({ "row_count": count, "rows": items })
                }
                Self::Postgres(pool) => {
                    let count: i64 = sqlx::query_scalar(&count_sql)
                        .fetch_one(pool)
                        .await
                        .unwrap_or(0);
                    let query_sql = format!("SELECT * FROM {}", table);
                    let rows = sqlx::query(&query_sql).fetch_all(pool).await.unwrap_or_default();
                    let items: Vec<Value> = rows.into_iter().map(pg_row_to_json).collect();
                    json!({ "row_count": count, "rows": items })
                }
            };
            tables_map.insert(table.to_string(), rows_json);
        }

        Ok(json!({
            "format": "cafe-logical-snapshot-v1",
            "driver": self.driver_name(),
            "created_at": now.to_rfc3339(),
            "tables": tables_map,
        }))
    }
}

async fn try_run_pg_dump(database_url: &str, out_path: &Path) -> bool {
    let status = tokio::process::Command::new("pg_dump")
        .arg("--no-owner")
        .arg("--no-privileges")
        .arg("--dbname")
        .arg(database_url)
        .arg("-f")
        .arg(out_path)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .await;
    matches!(status, Ok(s) if s.success())
        && std::fs::metadata(out_path)
            .map(|m| m.len() > 0)
            .unwrap_or(false)
}

fn sqlite_row_to_json(row: sqlx::sqlite::SqliteRow) -> Value {
    let mut obj = Map::new();
    for col in row.columns() {
        let name = col.name();
        let val = if let Ok(v) = row.try_get::<Option<String>, _>(name) {
            v.map(Value::String).unwrap_or(Value::Null)
        } else if let Ok(v) = row.try_get::<Option<i64>, _>(name) {
            v.map(|n| json!(n)).unwrap_or(Value::Null)
        } else if let Ok(v) = row.try_get::<Option<f64>, _>(name) {
            v.map(|n| json!(n)).unwrap_or(Value::Null)
        } else if let Ok(v) = row.try_get::<Option<bool>, _>(name) {
            v.map(Value::Bool).unwrap_or(Value::Null)
        } else {
            Value::Null
        };
        obj.insert(name.to_string(), val);
    }
    Value::Object(obj)
}

fn pg_row_to_json(row: sqlx::postgres::PgRow) -> Value {
    let mut obj = Map::new();
    for col in row.columns() {
        let name = col.name();
        let val = if let Ok(v) = row.try_get::<Option<String>, _>(name) {
            v.map(Value::String).unwrap_or(Value::Null)
        } else if let Ok(v) = row.try_get::<Option<i64>, _>(name) {
            v.map(|n| json!(n)).unwrap_or(Value::Null)
        } else if let Ok(v) = row.try_get::<Option<i32>, _>(name) {
            v.map(|n| json!(n)).unwrap_or(Value::Null)
        } else if let Ok(v) = row.try_get::<Option<f64>, _>(name) {
            v.map(|n| json!(n)).unwrap_or(Value::Null)
        } else if let Ok(v) = row.try_get::<Option<bool>, _>(name) {
            v.map(Value::Bool).unwrap_or(Value::Null)
        } else if let Ok(v) = row.try_get::<Option<chrono::DateTime<Utc>>, _>(name) {
            v.map(|dt| Value::String(dt.to_rfc3339())).unwrap_or(Value::Null)
        } else {
            Value::Null
        };
        obj.insert(name.to_string(), val);
    }
    Value::Object(obj)
}
