use chrono::Utc;
use sqlx::{Postgres, QueryBuilder, Sqlite};
use uuid::Uuid;

use crate::{
    auth::{hash_secret, validate_password, validate_pin, verify_secret},
    db::DbPool,
    error::{AppError, AppResult},
    models::{CreateUserRequest, ListUsersQuery, UpdateUserRequest, UserPublic, UserRecord, UserRole},
};

impl DbPool {
    pub async fn seed_demo_users_if_empty(&self) -> AppResult<bool> {
        let count: i64 = match self {
            Self::Sqlite(pool) => {
                sqlx::query_scalar("SELECT CAST(COUNT(*) AS BIGINT) FROM users")
                    .fetch_one(pool)
                    .await?
            }
            Self::Postgres(pool) => {
                sqlx::query_scalar("SELECT CAST(COUNT(*) AS BIGINT) FROM users")
                    .fetch_one(pool)
                    .await?
            }
        };

        if count > 0 {
            return Ok(false);
        }

        let demo_users = vec![
            (
                "admin",
                "Nguyễn Minh Quản",
                UserRole::Admin,
                "admin123",
                "1111",
            ),
            (
                "manager",
                "Trần Thị Hương",
                UserRole::Manager,
                "manager123",
                "2222",
            ),
            (
                "cashier",
                "Lê Hoàng Nam",
                UserRole::Cashier,
                "cashier123",
                "3333",
            ),
            (
                "barista",
                "Phạm Ngọc Anh",
                UserRole::Barista,
                "barista123",
                "4444",
            ),
        ];

        for (username, full_name, role, password, pin) in demo_users {
            self.create_user(CreateUserRequest {
                username: username.to_string(),
                full_name: full_name.to_string(),
                role,
                password: password.to_string(),
                pin: Some(pin.to_string()),
                is_active: true,
            })
            .await?;
        }

        tracing::info!("Đã khởi tạo 4 tài khoản demo (admin, manager, cashier, barista)");
        Ok(true)
    }

    pub async fn find_user_record_by_id(&self, id: &str) -> AppResult<Option<UserRecord>> {
        let row = match self {
            Self::Sqlite(pool) => {
                sqlx::query_as::<_, UserRecord>(
                    "SELECT id, username, full_name, role, password_hash, pin_hash, is_active, created_at, updated_at
                     FROM users WHERE id = ?",
                )
                .bind(id)
                .fetch_optional(pool)
                .await?
            }
            Self::Postgres(pool) => {
                sqlx::query_as::<_, UserRecord>(
                    "SELECT id, username, full_name, role, password_hash, pin_hash, is_active, created_at, updated_at
                     FROM users WHERE id = $1",
                )
                .bind(id)
                .fetch_optional(pool)
                .await?
            }
        };
        Ok(row)
    }

    pub async fn find_user_record_by_username(
        &self,
        username: &str,
    ) -> AppResult<Option<UserRecord>> {
        let normalized = username.trim().to_lowercase();
        let row = match self {
            Self::Sqlite(pool) => {
                sqlx::query_as::<_, UserRecord>(
                    "SELECT id, username, full_name, role, password_hash, pin_hash, is_active, created_at, updated_at
                     FROM users WHERE LOWER(username) = ?",
                )
                .bind(normalized)
                .fetch_optional(pool)
                .await?
            }
            Self::Postgres(pool) => {
                sqlx::query_as::<_, UserRecord>(
                    "SELECT id, username, full_name, role, password_hash, pin_hash, is_active, created_at, updated_at
                     FROM users WHERE LOWER(username) = $1",
                )
                .bind(normalized)
                .fetch_optional(pool)
                .await?
            }
        };
        Ok(row)
    }

    pub async fn list_users(&self, filter: &ListUsersQuery) -> AppResult<Vec<UserPublic>> {
        let records = match self {
            Self::Sqlite(pool) => {
                let mut qb: QueryBuilder<Sqlite> = QueryBuilder::new(
                    "SELECT id, username, full_name, role, password_hash, pin_hash, is_active, created_at, updated_at
                     FROM users WHERE 1=1",
                );

                if let Some(role) = filter.role.as_deref().filter(|s| !s.trim().is_empty()) {
                    let parsed = UserRole::from_db(role.trim())?;
                    qb.push(" AND role = ").push_bind(parsed.as_str());
                }
                if let Some(is_active) = filter.is_active {
                    qb.push(" AND is_active = ").push_bind(is_active);
                }
                let search_needle = filter
                    .search
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_lowercase);

                qb.push(" ORDER BY created_at ASC");
                let rows = qb.build_query_as::<UserRecord>().fetch_all(pool).await?;
                // SQLite's built-in LOWER()/LIKE only case-folds ASCII, so filter Unicode search in Rust.
                if let Some(needle) = search_needle {
                    rows.into_iter()
                        .filter(|u| {
                            u.username.to_lowercase().contains(&needle)
                                || u.full_name.to_lowercase().contains(&needle)
                        })
                        .collect()
                } else {
                    rows
                }
            }
            Self::Postgres(pool) => {
                let mut qb: QueryBuilder<Postgres> = QueryBuilder::new(
                    "SELECT id, username, full_name, role, password_hash, pin_hash, is_active, created_at, updated_at
                     FROM users WHERE 1=1",
                );

                if let Some(role) = filter.role.as_deref().filter(|s| !s.trim().is_empty()) {
                    let parsed = UserRole::from_db(role.trim())?;
                    qb.push(" AND role = ").push_bind(parsed.as_str());
                }
                if let Some(is_active) = filter.is_active {
                    qb.push(" AND is_active = ").push_bind(is_active);
                }
                if let Some(search) = filter.search.as_deref().filter(|s| !s.trim().is_empty()) {
                    let pattern = format!("%{}%", search.trim());
                    qb.push(" AND (username ILIKE ")
                        .push_bind(pattern.clone())
                        .push(" OR full_name ILIKE ")
                        .push_bind(pattern)
                        .push(")");
                }

                qb.push(" ORDER BY created_at ASC");
                qb.build_query_as::<UserRecord>().fetch_all(pool).await?
            }
        };

        records.into_iter().map(UserPublic::try_from).collect()
    }

    pub async fn get_user_by_id(&self, id: &str) -> AppResult<UserPublic> {
        let record = self
            .find_user_record_by_id(id)
            .await?
            .ok_or(AppError::NotFound)?;
        UserPublic::try_from(record)
    }

    pub async fn user_stats(&self) -> AppResult<(i64, i64, i64)> {
        let sql = "
            SELECT
                CAST(COUNT(*) AS BIGINT) AS total_users,
                CAST(COALESCE(SUM(CASE WHEN is_active THEN 1 ELSE 0 END), 0) AS BIGINT) AS active_users,
                CAST(COALESCE(SUM(CASE WHEN pin_hash IS NOT NULL THEN 1 ELSE 0 END), 0) AS BIGINT) AS pin_enabled_users
            FROM users
        ";

        // SQLite treats `WHEN is_active` as truthy for INTEGER 1/0; Postgres treats BOOLEAN directly.
        let row: (i64, i64, i64) = match self {
            Self::Sqlite(pool) => sqlx::query_as(sql).fetch_one(pool).await?,
            Self::Postgres(pool) => sqlx::query_as(sql).fetch_one(pool).await?,
        };
        Ok(row)
    }

    pub async fn count_active_admins(&self) -> AppResult<i64> {
        let count: i64 = match self {
            Self::Sqlite(pool) => sqlx::query_scalar(
                "SELECT CAST(COUNT(*) AS BIGINT) FROM users WHERE role = 'admin' AND is_active = 1",
            )
            .fetch_one(pool)
            .await?,
            Self::Postgres(pool) => sqlx::query_scalar(
                "SELECT CAST(COUNT(*) AS BIGINT) FROM users WHERE role = 'admin' AND is_active = TRUE",
            )
            .fetch_one(pool)
            .await?,
        };
        Ok(count)
    }

    pub async fn find_active_user_by_pin(&self, pin: &str) -> AppResult<Option<UserRecord>> {
        validate_pin(pin)?;
        let candidates = match self {
            Self::Sqlite(pool) => {
                sqlx::query_as::<_, UserRecord>(
                    "SELECT id, username, full_name, role, password_hash, pin_hash, is_active, created_at, updated_at
                     FROM users WHERE is_active = 1 AND pin_hash IS NOT NULL",
                )
                .fetch_all(pool)
                .await?
            }
            Self::Postgres(pool) => {
                sqlx::query_as::<_, UserRecord>(
                    "SELECT id, username, full_name, role, password_hash, pin_hash, is_active, created_at, updated_at
                     FROM users WHERE is_active = TRUE AND pin_hash IS NOT NULL",
                )
                .fetch_all(pool)
                .await?
            }
        };

        let pin_owned = pin.to_string();
        let matched = tokio::task::spawn_blocking(move || {
            candidates.into_iter().find(|user| {
                user.pin_hash
                    .as_deref()
                    .map(|hash| verify_secret(&pin_owned, hash))
                    .unwrap_or(false)
            })
        })
        .await
        .map_err(|e| AppError::Internal(format!("Lỗi xác thực mã PIN: {}", e)))?;

        Ok(matched)
    }

    async fn ensure_pin_unique(&self, pin: &str, exclude_user_id: Option<&str>) -> AppResult<()> {
        let records = match self {
            Self::Sqlite(pool) => {
                sqlx::query_as::<_, UserRecord>(
                    "SELECT id, username, full_name, role, password_hash, pin_hash, is_active, created_at, updated_at
                     FROM users WHERE pin_hash IS NOT NULL",
                )
                .fetch_all(pool)
                .await?
            }
            Self::Postgres(pool) => {
                sqlx::query_as::<_, UserRecord>(
                    "SELECT id, username, full_name, role, password_hash, pin_hash, is_active, created_at, updated_at
                     FROM users WHERE pin_hash IS NOT NULL",
                )
                .fetch_all(pool)
                .await?
            }
        };

        let pin_owned = pin.to_string();
        let exclude = exclude_user_id.map(ToOwned::to_owned);
        let duplicate = tokio::task::spawn_blocking(move || {
            records.into_iter().any(|u| {
                if exclude.as_deref() == Some(u.id.as_str()) {
                    return false;
                }
                u.pin_hash
                    .as_deref()
                    .map(|hash| verify_secret(&pin_owned, hash))
                    .unwrap_or(false)
            })
        })
        .await
        .map_err(|e| AppError::Internal(format!("Lỗi kiểm tra trùng mã PIN: {}", e)))?;

        if duplicate {
            return Err(AppError::Conflict(
                "Mã PIN này đã được sử dụng bởi nhân viên khác. Vui lòng chọn mã PIN khác."
                    .to_string(),
            ));
        }
        Ok(())
    }

    pub async fn create_user(&self, req: CreateUserRequest) -> AppResult<UserPublic> {
        let username = req.username.trim().to_lowercase();
        let full_name = req.full_name.trim().to_string();

        validate_username(&username)?;
        if full_name.is_empty() {
            return Err(AppError::BadRequest(
                "Họ và tên nhân viên không được để trống.".to_string(),
            ));
        }
        validate_password(&req.password)?;

        if self.find_user_record_by_username(&username).await?.is_some() {
            return Err(AppError::Conflict(format!(
                "Tên đăng nhập '{}' đã tồn tại.",
                username
            )));
        }

        let clean_pin = req
            .pin
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);

        if let Some(ref pin) = clean_pin {
            validate_pin(pin)?;
            self.ensure_pin_unique(pin, None).await?;
        }

        let password_plain = req.password;
        let (password_hash, pin_hash) = tokio::task::spawn_blocking(move || -> AppResult<_> {
            let pw_hash = hash_secret(&password_plain)?;
            let p_hash = match clean_pin {
                Some(ref pin) => Some(hash_secret(pin)?),
                None => None,
            };
            Ok((pw_hash, p_hash))
        })
        .await
        .map_err(|e| AppError::Internal(format!("Lỗi mã hóa thông tin tài khoản: {}", e)))??;

        let now = Utc::now();
        let record = UserRecord {
            id: Uuid::new_v4().to_string(),
            username,
            full_name,
            role: req.role.as_str().to_string(),
            password_hash,
            pin_hash,
            is_active: req.is_active,
            created_at: now,
            updated_at: now,
        };

        match self {
            Self::Sqlite(pool) => {
                sqlx::query(
                    "INSERT INTO users (id, username, full_name, role, password_hash, pin_hash, is_active, created_at, updated_at)
                     VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
                )
                .bind(&record.id)
                .bind(&record.username)
                .bind(&record.full_name)
                .bind(&record.role)
                .bind(&record.password_hash)
                .bind(&record.pin_hash)
                .bind(record.is_active)
                .bind(record.created_at)
                .bind(record.updated_at)
                .execute(pool)
                .await?;
            }
            Self::Postgres(pool) => {
                sqlx::query(
                    "INSERT INTO users (id, username, full_name, role, password_hash, pin_hash, is_active, created_at, updated_at)
                     VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
                )
                .bind(&record.id)
                .bind(&record.username)
                .bind(&record.full_name)
                .bind(&record.role)
                .bind(&record.password_hash)
                .bind(&record.pin_hash)
                .bind(record.is_active)
                .bind(record.created_at)
                .bind(record.updated_at)
                .execute(pool)
                .await?;
            }
        }

        UserPublic::try_from(record)
    }

    pub async fn update_user(&self, id: &str, req: UpdateUserRequest) -> AppResult<UserPublic> {
        let mut record = self
            .find_user_record_by_id(id)
            .await?
            .ok_or(AppError::NotFound)?;

        let current_role = UserRole::from_db(&record.role)?;
        let next_role = req.role.unwrap_or(current_role);
        let next_active = req.is_active.unwrap_or(record.is_active);

        // Protect the last active admin from being demoted or deactivated
        if current_role == UserRole::Admin
            && record.is_active
            && (next_role != UserRole::Admin || !next_active)
            && self.count_active_admins().await? <= 1
        {
            return Err(AppError::BadRequest(
                "Không thể hạ quyền hoặc khóa tài khoản Chủ quán (Admin) cuối cùng đang hoạt động."
                    .to_string(),
            ));
        }

        if let Some(full_name) = req.full_name {
            let trimmed = full_name.trim().to_string();
            if trimmed.is_empty() {
                return Err(AppError::BadRequest(
                    "Họ và tên nhân viên không được để trống.".to_string(),
                ));
            }
            record.full_name = trimmed;
        }

        record.role = next_role.as_str().to_string();
        record.is_active = next_active;

        let new_password = req
            .password
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);
        if let Some(ref pw) = new_password {
            validate_password(pw)?;
        }

        let new_pin = if req.clear_pin {
            None
        } else {
            req.pin
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned)
        };
        if let Some(ref pin) = new_pin {
            validate_pin(pin)?;
            self.ensure_pin_unique(pin, Some(id)).await?;
        }

        if new_password.is_some() || new_pin.is_some() {
            let (pw_hash, p_hash) = tokio::task::spawn_blocking(move || -> AppResult<_> {
                let pw_h = match new_password {
                    Some(ref pw) => Some(hash_secret(pw)?),
                    None => None,
                };
                let p_h = match new_pin {
                    Some(ref p) => Some(hash_secret(p)?),
                    None => None,
                };
                Ok((pw_h, p_h))
            })
            .await
            .map_err(|e| AppError::Internal(format!("Lỗi mã hóa thông tin cập nhật: {}", e)))??;

            if let Some(h) = pw_hash {
                record.password_hash = h;
            }
            if let Some(h) = p_hash {
                record.pin_hash = Some(h);
            }
        }

        if req.clear_pin {
            record.pin_hash = None;
        }

        record.updated_at = Utc::now();

        match self {
            Self::Sqlite(pool) => {
                sqlx::query(
                    "UPDATE users
                     SET full_name = ?, role = ?, password_hash = ?, pin_hash = ?, is_active = ?, updated_at = ?
                     WHERE id = ?",
                )
                .bind(&record.full_name)
                .bind(&record.role)
                .bind(&record.password_hash)
                .bind(&record.pin_hash)
                .bind(record.is_active)
                .bind(record.updated_at)
                .bind(&record.id)
                .execute(pool)
                .await?;
            }
            Self::Postgres(pool) => {
                sqlx::query(
                    "UPDATE users
                     SET full_name = $1, role = $2, password_hash = $3, pin_hash = $4, is_active = $5, updated_at = $6
                     WHERE id = $7",
                )
                .bind(&record.full_name)
                .bind(&record.role)
                .bind(&record.password_hash)
                .bind(&record.pin_hash)
                .bind(record.is_active)
                .bind(record.updated_at)
                .bind(&record.id)
                .execute(pool)
                .await?;
            }
        }

        UserPublic::try_from(record)
    }

    pub async fn set_user_password(&self, id: &str, password: &str) -> AppResult<UserPublic> {
        self.update_user(
            id,
            UpdateUserRequest {
                password: Some(password.to_string()),
                ..Default::default()
            },
        )
        .await
    }

    pub async fn set_user_pin(&self, id: &str, pin: Option<String>) -> AppResult<UserPublic> {
        let cleaned = pin
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);

        match cleaned {
            Some(p) => {
                self.update_user(
                    id,
                    UpdateUserRequest {
                        pin: Some(p),
                        clear_pin: false,
                        ..Default::default()
                    },
                )
                .await
            }
            None => {
                self.update_user(
                    id,
                    UpdateUserRequest {
                        pin: None,
                        clear_pin: true,
                        ..Default::default()
                    },
                )
                .await
            }
        }
    }

    pub async fn set_user_active(&self, id: &str, is_active: bool) -> AppResult<UserPublic> {
        self.update_user(
            id,
            UpdateUserRequest {
                is_active: Some(is_active),
                ..Default::default()
            },
        )
        .await
    }
}

fn validate_username(username: &str) -> AppResult<()> {
    if username.len() < 3 || username.len() > 32 {
        return Err(AppError::BadRequest(
            "Tên đăng nhập phải dài từ 3 đến 32 ký tự.".to_string(),
        ));
    }
    if !username
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '.' || c == '-')
    {
        return Err(AppError::BadRequest(
            "Tên đăng nhập chỉ chấp nhận chữ thường không dấu, số và ký tự . _ -".to_string(),
        ));
    }
    Ok(())
}
