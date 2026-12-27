use std::collections::{HashMap, HashSet};

use chrono::Utc;
use uuid::Uuid;

use crate::{
    db::{DbPool, time},
    error::{AppError, AppResult},
    models::{
        AttendanceRow, ClockInRequest, ClockOutRequest, CreateWorkScheduleRequest,
        ListAttendanceQuery, ListSchedulesQuery, PayrollSummaryItem, PayrollSummaryResponse,
        StaffProfileView, UpsertStaffProfileRequest, UserRole, WorkScheduleRow,
        compute_estimated_wage, validate_employment_type, validate_hhmm, validate_shift_name,
    },
};

impl DbPool {
    pub async fn seed_demo_staff_profiles_if_empty(&self) -> AppResult<bool> {
        let count: i64 = match self {
            Self::Sqlite(pool) => {
                sqlx::query_scalar("SELECT CAST(COUNT(*) AS BIGINT) FROM staff_profiles")
                    .fetch_one(pool)
                    .await?
            }
            Self::Postgres(pool) => {
                sqlx::query_scalar("SELECT CAST(COUNT(*) AS BIGINT) FROM staff_profiles")
                    .fetch_one(pool)
                    .await?
            }
        };
        if count > 0 {
            return Ok(false);
        }

        let now = Utc::now();
        let profiles: &[(&str, &str, i64, i64, i64, i32, &str)] = &[
            ("admin", "full_time", 0, 18_000_000, 2_000_000, 208, "Chủ quán"),
            ("manager", "full_time", 0, 12_000_000, 1_500_000, 208, "Quản lý ca chính"),
            ("cashier", "part_time", 30_000, 0, 300_000, 160, "Thu ngân theo giờ"),
            ("barista", "full_time", 35_000, 8_500_000, 500_000, 208, "Barista toàn thời gian"),
        ];

        let mut inserted = false;
        for (username, emp_type, hourly, monthly, allowance, std_hours, notes) in profiles {
            let user = self.find_user_record_by_username(username).await?;
            let Some(u) = user else {
                continue;
            };
            match self {
                Self::Sqlite(pool) => {
                    sqlx::query(
                        "INSERT OR IGNORE INTO staff_profiles (
                            user_id, employment_type, hourly_rate, monthly_salary,
                            monthly_allowance, standard_hours_per_month, bank_info, notes, updated_at
                        ) VALUES (?, ?, ?, ?, ?, ?, '', ?, ?)",
                    )
                    .bind(&u.id)
                    .bind(*emp_type)
                    .bind(*hourly)
                    .bind(*monthly)
                    .bind(*allowance)
                    .bind(*std_hours)
                    .bind(*notes)
                    .bind(now)
                    .execute(pool)
                    .await?;
                }
                Self::Postgres(pool) => {
                    sqlx::query(
                        "INSERT INTO staff_profiles (
                            user_id, employment_type, hourly_rate, monthly_salary,
                            monthly_allowance, standard_hours_per_month, bank_info, notes, updated_at
                        ) VALUES ($1, $2, $3, $4, $5, $6, '', $7, $8)
                        ON CONFLICT (user_id) DO NOTHING",
                    )
                    .bind(&u.id)
                    .bind(*emp_type)
                    .bind(*hourly)
                    .bind(*monthly)
                    .bind(*allowance)
                    .bind(*std_hours)
                    .bind(*notes)
                    .bind(now)
                    .execute(pool)
                    .await?;
                }
            }
            inserted = true;
        }
        if inserted {
            tracing::info!("Đã khởi tạo hồ sơ lương mẫu (staff_profiles) cho tài khoản demo");
        }
        Ok(inserted)
    }

    pub async fn list_staff_profiles(&self) -> AppResult<Vec<StaffProfileView>> {
        let sql = "SELECT u.id AS user_id, u.username, u.full_name, u.role, u.is_active,
                          (u.pin_hash IS NOT NULL AND u.pin_hash != '') AS has_pin,
                          COALESCE(sp.employment_type, 'full_time') AS employment_type,
                          COALESCE(sp.hourly_rate, 0) AS hourly_rate,
                          COALESCE(sp.monthly_salary, 0) AS monthly_salary,
                          COALESCE(sp.monthly_allowance, 0) AS monthly_allowance,
                          COALESCE(sp.standard_hours_per_month, 208) AS standard_hours_per_month,
                          COALESCE(sp.bank_info, '') AS bank_info,
                          COALESCE(sp.notes, '') AS notes,
                          sp.updated_at
                   FROM users u
                   LEFT JOIN staff_profiles sp ON sp.user_id = u.id
                   ORDER BY CASE u.role
                       WHEN 'admin' THEN 1
                       WHEN 'manager' THEN 2
                       WHEN 'cashier' THEN 3
                       WHEN 'barista' THEN 4
                       ELSE 5
                   END, u.full_name ASC";
        let rows = match self {
            Self::Sqlite(pool) => sqlx::query_as::<_, StaffProfileView>(sql).fetch_all(pool).await?,
            Self::Postgres(pool) => sqlx::query_as::<_, StaffProfileView>(sql).fetch_all(pool).await?,
        };
        Ok(rows)
    }

    pub async fn upsert_staff_profile(
        &self,
        user_id: &str,
        req: UpsertStaffProfileRequest,
    ) -> AppResult<StaffProfileView> {
        let employment_type = validate_employment_type(&req.employment_type)?;
        if req.hourly_rate < 0 || req.monthly_salary < 0 || req.monthly_allowance < 0 {
            return Err(AppError::BadRequest(
                "Mức lương và phụ cấp không được âm.".to_string(),
            ));
        }
        if req.standard_hours_per_month <= 0 {
            return Err(AppError::BadRequest(
                "Số giờ chuẩn mỗi tháng phải lớn hơn 0.".to_string(),
            ));
        }
        let now = Utc::now();
        let bank_info = req.bank_info.trim().to_string();
        let notes = req.notes.trim().to_string();

        match self {
            Self::Sqlite(pool) => {
                let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
                let exists: Option<String> = sqlx::query_scalar("SELECT id FROM users WHERE id = ?")
                    .bind(user_id)
                    .fetch_optional(&mut *tx)
                    .await?;
                if exists.is_none() {
                    return Err(AppError::NotFound);
                }
                sqlx::query(
                    "INSERT INTO staff_profiles (
                        user_id, employment_type, hourly_rate, monthly_salary,
                        monthly_allowance, standard_hours_per_month, bank_info, notes, updated_at
                    ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)
                    ON CONFLICT(user_id) DO UPDATE SET
                        employment_type = excluded.employment_type,
                        hourly_rate = excluded.hourly_rate,
                        monthly_salary = excluded.monthly_salary,
                        monthly_allowance = excluded.monthly_allowance,
                        standard_hours_per_month = excluded.standard_hours_per_month,
                        bank_info = excluded.bank_info,
                        notes = excluded.notes,
                        updated_at = excluded.updated_at",
                )
                .bind(user_id)
                .bind(&employment_type)
                .bind(req.hourly_rate)
                .bind(req.monthly_salary)
                .bind(req.monthly_allowance)
                .bind(req.standard_hours_per_month)
                .bind(&bank_info)
                .bind(&notes)
                .bind(now)
                .execute(&mut *tx)
                .await?;
                tx.commit().await?;
            }
            Self::Postgres(pool) => {
                let mut tx = pool.begin().await?;
                sqlx::query("SELECT pg_advisory_xact_lock(71006)")
                    .execute(&mut *tx)
                    .await?;
                let exists: Option<String> =
                    sqlx::query_scalar("SELECT id FROM users WHERE id = $1")
                        .bind(user_id)
                        .fetch_optional(&mut *tx)
                        .await?;
                if exists.is_none() {
                    return Err(AppError::NotFound);
                }
                sqlx::query(
                    "INSERT INTO staff_profiles (
                        user_id, employment_type, hourly_rate, monthly_salary,
                        monthly_allowance, standard_hours_per_month, bank_info, notes, updated_at
                    ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
                    ON CONFLICT(user_id) DO UPDATE SET
                        employment_type = excluded.employment_type,
                        hourly_rate = excluded.hourly_rate,
                        monthly_salary = excluded.monthly_salary,
                        monthly_allowance = excluded.monthly_allowance,
                        standard_hours_per_month = excluded.standard_hours_per_month,
                        bank_info = excluded.bank_info,
                        notes = excluded.notes,
                        updated_at = excluded.updated_at",
                )
                .bind(user_id)
                .bind(&employment_type)
                .bind(req.hourly_rate)
                .bind(req.monthly_salary)
                .bind(req.monthly_allowance)
                .bind(req.standard_hours_per_month)
                .bind(&bank_info)
                .bind(&notes)
                .bind(now)
                .execute(&mut *tx)
                .await?;
                tx.commit().await?;
            }
        }

        let all = self.list_staff_profiles().await?;
        all.into_iter()
            .find(|p| p.user_id == user_id)
            .ok_or(AppError::NotFound)
    }

    // ----------------------------------------------------------------------
    // Work Schedules
    // ----------------------------------------------------------------------
    pub async fn list_work_schedules(
        &self,
        query: &ListSchedulesQuery,
        role: UserRole,
        requester_id: &str,
    ) -> AppResult<Vec<WorkScheduleRow>> {
        let from_filter = match query.from.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(f) => Some(time::parse_date_param(f)?.format("%Y-%m-%d").to_string()),
            None => None,
        };
        let to_filter = match query.to.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(t) => Some(time::parse_date_param(t)?.format("%Y-%m-%d").to_string()),
            None => None,
        };
        // All roles may view schedules; managers/admins can filter by any user_id.
        let user_filter = if role.is_management() {
            query
                .user_id
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
        } else {
            // Allow staff to see full team schedule when unspecified, or their own when specified.
            query
                .user_id
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty() && *s == requester_id)
        };

        let rows = match self {
            Self::Sqlite(pool) => {
                sqlx::query_as::<_, WorkScheduleRow>(
                    "SELECT ws.id, ws.user_id, u.full_name AS user_full_name, u.role AS user_role,
                            ws.work_date, ws.shift_name, ws.start_time, ws.end_time,
                            ws.note, ws.created_by, ws.created_at
                     FROM work_schedules ws
                     INNER JOIN users u ON u.id = ws.user_id
                     WHERE (? IS NULL OR ws.work_date >= ?)
                       AND (? IS NULL OR ws.work_date <= ?)
                       AND (? IS NULL OR ws.user_id = ?)
                     ORDER BY ws.work_date ASC, ws.start_time ASC, u.full_name ASC",
                )
                .bind(from_filter.as_deref())
                .bind(from_filter.as_deref())
                .bind(to_filter.as_deref())
                .bind(to_filter.as_deref())
                .bind(user_filter)
                .bind(user_filter)
                .fetch_all(pool)
                .await?
            }
            Self::Postgres(pool) => {
                sqlx::query_as::<_, WorkScheduleRow>(
                    "SELECT ws.id, ws.user_id, u.full_name AS user_full_name, u.role AS user_role,
                            ws.work_date, ws.shift_name, ws.start_time, ws.end_time,
                            ws.note, ws.created_by, ws.created_at
                     FROM work_schedules ws
                     INNER JOIN users u ON u.id = ws.user_id
                     WHERE ($1::TEXT IS NULL OR ws.work_date >= $1)
                       AND ($2::TEXT IS NULL OR ws.work_date <= $2)
                       AND ($3::TEXT IS NULL OR ws.user_id = $3)
                     ORDER BY ws.work_date ASC, ws.start_time ASC, u.full_name ASC",
                )
                .bind(from_filter.as_deref())
                .bind(to_filter.as_deref())
                .bind(user_filter)
                .fetch_all(pool)
                .await?
            }
        };
        Ok(rows)
    }

    pub async fn create_work_schedule(
        &self,
        req: CreateWorkScheduleRequest,
        actor_id: &str,
    ) -> AppResult<WorkScheduleRow> {
        let work_date = time::parse_date_param(&req.work_date)?
            .format("%Y-%m-%d")
            .to_string();
        let shift_name = validate_shift_name(&req.shift_name)?;
        let start_time = validate_hhmm(&req.start_time)?;
        let end_time = validate_hhmm(&req.end_time)?;
        let note = req.note.trim().to_string();
        let id = Uuid::new_v4().to_string();
        let now = Utc::now();

        match self {
            Self::Sqlite(pool) => {
                let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
                let exists: Option<String> = sqlx::query_scalar("SELECT id FROM users WHERE id = ?")
                    .bind(req.user_id.trim())
                    .fetch_optional(&mut *tx)
                    .await?;
                if exists.is_none() {
                    return Err(AppError::BadRequest("Nhân viên không tồn tại.".to_string()));
                }
                sqlx::query(
                    "INSERT INTO work_schedules (
                        id, user_id, work_date, shift_name, start_time, end_time, note, created_by, created_at
                    ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
                )
                .bind(&id)
                .bind(req.user_id.trim())
                .bind(&work_date)
                .bind(&shift_name)
                .bind(&start_time)
                .bind(&end_time)
                .bind(&note)
                .bind(actor_id)
                .bind(now)
                .execute(&mut *tx)
                .await?;
                tx.commit().await?;
            }
            Self::Postgres(pool) => {
                let mut tx = pool.begin().await?;
                sqlx::query("SELECT pg_advisory_xact_lock(71006)")
                    .execute(&mut *tx)
                    .await?;
                let exists: Option<String> =
                    sqlx::query_scalar("SELECT id FROM users WHERE id = $1")
                        .bind(req.user_id.trim())
                        .fetch_optional(&mut *tx)
                        .await?;
                if exists.is_none() {
                    return Err(AppError::BadRequest("Nhân viên không tồn tại.".to_string()));
                }
                sqlx::query(
                    "INSERT INTO work_schedules (
                        id, user_id, work_date, shift_name, start_time, end_time, note, created_by, created_at
                    ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
                )
                .bind(&id)
                .bind(req.user_id.trim())
                .bind(&work_date)
                .bind(&shift_name)
                .bind(&start_time)
                .bind(&end_time)
                .bind(&note)
                .bind(actor_id)
                .bind(now)
                .execute(&mut *tx)
                .await?;
                tx.commit().await?;
            }
        }

        let sql = "SELECT ws.id, ws.user_id, u.full_name AS user_full_name, u.role AS user_role,
                          ws.work_date, ws.shift_name, ws.start_time, ws.end_time,
                          ws.note, ws.created_by, ws.created_at
                   FROM work_schedules ws
                   INNER JOIN users u ON u.id = ws.user_id
                   WHERE ws.id = ";
        let row = match self {
            Self::Sqlite(pool) => {
                sqlx::query_as::<_, WorkScheduleRow>(&format!("{}?", sql))
                    .bind(&id)
                    .fetch_one(pool)
                    .await?
            }
            Self::Postgres(pool) => {
                sqlx::query_as::<_, WorkScheduleRow>(&format!("{}$1", sql))
                    .bind(&id)
                    .fetch_one(pool)
                    .await?
            }
        };
        Ok(row)
    }

    pub async fn delete_work_schedule(&self, id: &str) -> AppResult<()> {
        let affected = match self {
            Self::Sqlite(pool) => {
                sqlx::query("DELETE FROM work_schedules WHERE id = ?")
                    .bind(id)
                    .execute(pool)
                    .await?
                    .rows_affected()
            }
            Self::Postgres(pool) => {
                sqlx::query("DELETE FROM work_schedules WHERE id = $1")
                    .bind(id)
                    .execute(pool)
                    .await?
                    .rows_affected()
            }
        };
        if affected == 0 {
            return Err(AppError::NotFound);
        }
        Ok(())
    }

    // ----------------------------------------------------------------------
    // Attendance Clock-in / Clock-out (web or quick PIN — never returns 401!)
    // ----------------------------------------------------------------------
    async fn resolve_attendance_actor(
        &self,
        pin: Option<&str>,
        authenticated_user_id: &str,
    ) -> AppResult<(String, &'static str)> {
        if let Some(pin_raw) = pin.map(str::trim).filter(|s| !s.is_empty()) {
            // Return 400 (never 401) so wrong PIN at counter won't log out the cashier session.
            let matched = self.find_active_user_by_pin(pin_raw).await.map_err(|_| {
                AppError::BadRequest("Mã PIN chấm công phải gồm 4–6 chữ số (0–9).".to_string())
            })?;
            let user = matched.ok_or_else(|| {
                AppError::BadRequest(
                    "Mã PIN chấm công không đúng hoặc tài khoản đã bị khóa.".to_string(),
                )
            })?;
            Ok((user.id, "pin"))
        } else {
            Ok((authenticated_user_id.to_string(), "web"))
        }
    }

    pub async fn clock_in(
        &self,
        req: ClockInRequest,
        authenticated_user_id: &str,
        default_timezone: &str,
    ) -> AppResult<AttendanceRow> {
        let (target_user_id, method) = self
            .resolve_attendance_actor(req.pin.as_deref(), authenticated_user_id)
            .await?;
        let now = Utc::now();
        let work_date = time::local_date_key(now, default_timezone);
        let note = req.note.trim().to_string();
        let id = Uuid::new_v4().to_string();

        match self {
            Self::Sqlite(pool) => {
                let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
                let open_id: Option<String> = sqlx::query_scalar(
                    "SELECT id FROM attendances WHERE user_id = ? AND clock_out_at IS NULL LIMIT 1",
                )
                .bind(&target_user_id)
                .fetch_optional(&mut *tx)
                .await?;
                if open_id.is_some() {
                    return Err(AppError::Conflict(
                        "Nhân viên này đang có phiên chấm công chưa ra ca. Vui lòng chấm công ra trước."
                            .to_string(),
                    ));
                }
                sqlx::query(
                    "INSERT INTO attendances (
                        id, user_id, work_date, clock_in_at, clock_out_at, worked_minutes,
                        clock_in_method, note, created_at, updated_at
                    ) VALUES (?, ?, ?, ?, NULL, 0, ?, ?, ?, ?)",
                )
                .bind(&id)
                .bind(&target_user_id)
                .bind(&work_date)
                .bind(now)
                .bind(method)
                .bind(&note)
                .bind(now)
                .bind(now)
                .execute(&mut *tx)
                .await?;
                tx.commit().await?;
            }
            Self::Postgres(pool) => {
                let mut tx = pool.begin().await?;
                sqlx::query("SELECT pg_advisory_xact_lock(71006)")
                    .execute(&mut *tx)
                    .await?;
                let open_id: Option<String> = sqlx::query_scalar(
                    "SELECT id FROM attendances WHERE user_id = $1 AND clock_out_at IS NULL LIMIT 1",
                )
                .bind(&target_user_id)
                .fetch_optional(&mut *tx)
                .await?;
                if open_id.is_some() {
                    return Err(AppError::Conflict(
                        "Nhân viên này đang có phiên chấm công chưa ra ca. Vui lòng chấm công ra trước."
                            .to_string(),
                    ));
                }
                sqlx::query(
                    "INSERT INTO attendances (
                        id, user_id, work_date, clock_in_at, clock_out_at, worked_minutes,
                        clock_in_method, note, created_at, updated_at
                    ) VALUES ($1, $2, $3, $4, NULL, 0, $5, $6, $7, $8)",
                )
                .bind(&id)
                .bind(&target_user_id)
                .bind(&work_date)
                .bind(now)
                .bind(method)
                .bind(&note)
                .bind(now)
                .bind(now)
                .execute(&mut *tx)
                .await?;
                tx.commit().await?;
            }
        }

        self.get_attendance_by_id(&id).await
    }

    pub async fn clock_out(
        &self,
        req: ClockOutRequest,
        authenticated_user_id: &str,
    ) -> AppResult<AttendanceRow> {
        let (target_user_id, _) = self
            .resolve_attendance_actor(req.pin.as_deref(), authenticated_user_id)
            .await?;
        let now = Utc::now();
        let extra_note = req.note.trim();

        let att_id = match self {
            Self::Sqlite(pool) => {
                let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
                let open: Option<(String, chrono::DateTime<Utc>, String)> = sqlx::query_as(
                    "SELECT id, clock_in_at, note FROM attendances
                     WHERE user_id = ? AND clock_out_at IS NULL
                     ORDER BY clock_in_at DESC LIMIT 1",
                )
                .bind(&target_user_id)
                .fetch_optional(&mut *tx)
                .await?;
                let (id, clock_in_at, cur_note) = open.ok_or_else(|| {
                    AppError::BadRequest(
                        "Không tìm thấy phiên chấm công đang mở để ra ca.".to_string(),
                    )
                })?;
                let worked_minutes = ((now - clock_in_at).num_seconds().max(0) / 60) as i32;
                let merged_note = if extra_note.is_empty() {
                    cur_note
                } else if cur_note.is_empty() {
                    extra_note.to_string()
                } else {
                    format!("{} | {}", cur_note, extra_note)
                };
                sqlx::query(
                    "UPDATE attendances
                     SET clock_out_at = ?, worked_minutes = ?, note = ?, updated_at = ?
                     WHERE id = ?",
                )
                .bind(now)
                .bind(worked_minutes)
                .bind(&merged_note)
                .bind(now)
                .bind(&id)
                .execute(&mut *tx)
                .await?;
                tx.commit().await?;
                id
            }
            Self::Postgres(pool) => {
                let mut tx = pool.begin().await?;
                sqlx::query("SELECT pg_advisory_xact_lock(71006)")
                    .execute(&mut *tx)
                    .await?;
                let open: Option<(String, chrono::DateTime<Utc>, String)> = sqlx::query_as(
                    "SELECT id, clock_in_at, note FROM attendances
                     WHERE user_id = $1 AND clock_out_at IS NULL
                     ORDER BY clock_in_at DESC LIMIT 1 FOR UPDATE",
                )
                .bind(&target_user_id)
                .fetch_optional(&mut *tx)
                .await?;
                let (id, clock_in_at, cur_note) = open.ok_or_else(|| {
                    AppError::BadRequest(
                        "Không tìm thấy phiên chấm công đang mở để ra ca.".to_string(),
                    )
                })?;
                let worked_minutes = ((now - clock_in_at).num_seconds().max(0) / 60) as i32;
                let merged_note = if extra_note.is_empty() {
                    cur_note
                } else if cur_note.is_empty() {
                    extra_note.to_string()
                } else {
                    format!("{} | {}", cur_note, extra_note)
                };
                sqlx::query(
                    "UPDATE attendances
                     SET clock_out_at = $1, worked_minutes = $2, note = $3, updated_at = $4
                     WHERE id = $5",
                )
                .bind(now)
                .bind(worked_minutes)
                .bind(&merged_note)
                .bind(now)
                .bind(&id)
                .execute(&mut *tx)
                .await?;
                tx.commit().await?;
                id
            }
        };

        self.get_attendance_by_id(&att_id).await
    }

    pub async fn get_attendance_by_id(&self, id: &str) -> AppResult<AttendanceRow> {
        let sql = "SELECT a.id, a.user_id, u.full_name AS user_full_name, u.role AS user_role,
                          a.work_date, a.clock_in_at, a.clock_out_at, a.worked_minutes,
                          a.clock_in_method, a.note, a.created_at, a.updated_at
                   FROM attendances a
                   INNER JOIN users u ON u.id = a.user_id
                   WHERE a.id = ";
        let row = match self {
            Self::Sqlite(pool) => {
                sqlx::query_as::<_, AttendanceRow>(&format!("{}?", sql))
                    .bind(id)
                    .fetch_optional(pool)
                    .await?
            }
            Self::Postgres(pool) => {
                sqlx::query_as::<_, AttendanceRow>(&format!("{}$1", sql))
                    .bind(id)
                    .fetch_optional(pool)
                    .await?
            }
        };
        row.ok_or(AppError::NotFound)
    }

    pub async fn list_attendances(
        &self,
        query: &ListAttendanceQuery,
        role: UserRole,
        requester_id: &str,
        default_timezone: &str,
    ) -> AppResult<Vec<AttendanceRow>> {
        let (from_date, to_date, _, _) =
            time::resolve_period_dates(query.from.as_deref(), query.to.as_deref(), default_timezone)?;
        let from_str = from_date.format("%Y-%m-%d").to_string();
        let to_str = to_date.format("%Y-%m-%d").to_string();

        // Non-management roles only view their own attendance records.
        let user_filter: Option<&str> = if role.is_management() {
            query
                .user_id
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
        } else {
            Some(requester_id)
        };

        let rows = match self {
            Self::Sqlite(pool) => {
                sqlx::query_as::<_, AttendanceRow>(
                    "SELECT a.id, a.user_id, u.full_name AS user_full_name, u.role AS user_role,
                            a.work_date, a.clock_in_at, a.clock_out_at, a.worked_minutes,
                            a.clock_in_method, a.note, a.created_at, a.updated_at
                     FROM attendances a
                     INNER JOIN users u ON u.id = a.user_id
                     WHERE a.work_date >= ? AND a.work_date <= ?
                       AND (? IS NULL OR a.user_id = ?)
                     ORDER BY a.clock_in_at DESC",
                )
                .bind(&from_str)
                .bind(&to_str)
                .bind(user_filter)
                .bind(user_filter)
                .fetch_all(pool)
                .await?
            }
            Self::Postgres(pool) => {
                sqlx::query_as::<_, AttendanceRow>(
                    "SELECT a.id, a.user_id, u.full_name AS user_full_name, u.role AS user_role,
                            a.work_date, a.clock_in_at, a.clock_out_at, a.worked_minutes,
                            a.clock_in_method, a.note, a.created_at, a.updated_at
                     FROM attendances a
                     INNER JOIN users u ON u.id = a.user_id
                     WHERE a.work_date >= $1 AND a.work_date <= $2
                       AND ($3::TEXT IS NULL OR a.user_id = $3)
                     ORDER BY a.clock_in_at DESC",
                )
                .bind(&from_str)
                .bind(&to_str)
                .bind(user_filter)
                .fetch_all(pool)
                .await?
            }
        };
        Ok(rows)
    }

    pub async fn get_payroll_summary(
        &self,
        from_param: Option<&str>,
        to_param: Option<&str>,
        default_timezone: &str,
    ) -> AppResult<PayrollSummaryResponse> {
        let (from_date, to_date, _, _) =
            time::resolve_period_dates(from_param, to_param, default_timezone)?;
        let from_str = from_date.format("%Y-%m-%d").to_string();
        let to_str = to_date.format("%Y-%m-%d").to_string();
        let period_days = (to_date - from_date).num_days() + 1;

        let profiles = self.list_staff_profiles().await?;
        let attendances = match self {
            Self::Sqlite(pool) => {
                sqlx::query_as::<_, AttendanceRow>(
                    "SELECT a.id, a.user_id, u.full_name AS user_full_name, u.role AS user_role,
                            a.work_date, a.clock_in_at, a.clock_out_at, a.worked_minutes,
                            a.clock_in_method, a.note, a.created_at, a.updated_at
                     FROM attendances a
                     INNER JOIN users u ON u.id = a.user_id
                     WHERE a.work_date >= ? AND a.work_date <= ?",
                )
                .bind(&from_str)
                .bind(&to_str)
                .fetch_all(pool)
                .await?
            }
            Self::Postgres(pool) => {
                sqlx::query_as::<_, AttendanceRow>(
                    "SELECT a.id, a.user_id, u.full_name AS user_full_name, u.role AS user_role,
                            a.work_date, a.clock_in_at, a.clock_out_at, a.worked_minutes,
                            a.clock_in_method, a.note, a.created_at, a.updated_at
                     FROM attendances a
                     INNER JOIN users u ON u.id = a.user_id
                     WHERE a.work_date >= $1 AND a.work_date <= $2",
                )
                .bind(&from_str)
                .bind(&to_str)
                .fetch_all(pool)
                .await?
            }
        };

        struct Agg {
            session_count: i64,
            open_sessions_count: i64,
            worked_minutes: i64,
            days: HashSet<String>,
        }
        let mut agg_map: HashMap<String, Agg> = HashMap::new();
        for a in attendances {
            let entry = agg_map.entry(a.user_id).or_insert_with(|| Agg {
                session_count: 0,
                open_sessions_count: 0,
                worked_minutes: 0,
                days: HashSet::new(),
            });
            entry.session_count += 1;
            if a.clock_out_at.is_none() {
                entry.open_sessions_count += 1;
            } else {
                entry.worked_minutes += i64::from(a.worked_minutes);
            }
            entry.days.insert(a.work_date);
        }

        let mut total_worked_minutes: i64 = 0;
        let mut total_estimated_payroll: i64 = 0;
        let mut items = Vec::with_capacity(profiles.len());

        for p in profiles {
            if !p.is_active && !agg_map.contains_key(&p.user_id) {
                continue;
            }
            let agg = agg_map.remove(&p.user_id);
            let (session_count, open_sessions_count, attendance_days, worked_minutes) = match agg {
                Some(a) => (
                    a.session_count,
                    a.open_sessions_count,
                    a.days.len() as i64,
                    a.worked_minutes,
                ),
                None => (0, 0, 0, 0),
            };
            let worked_hours = ((worked_minutes as f64 / 60.0) * 100.0).round() / 100.0;
            let (base_pay, allowance_pay, estimated_wage) = compute_estimated_wage(
                &p.employment_type,
                p.hourly_rate,
                p.monthly_salary,
                p.monthly_allowance,
                p.standard_hours_per_month,
                worked_minutes,
                session_count,
                period_days,
            );
            total_worked_minutes += worked_minutes;
            total_estimated_payroll = total_estimated_payroll.saturating_add(estimated_wage);

            items.push(PayrollSummaryItem {
                user_id: p.user_id,
                username: p.username,
                full_name: p.full_name,
                role: p.role,
                employment_type: p.employment_type,
                hourly_rate: p.hourly_rate,
                monthly_salary: p.monthly_salary,
                monthly_allowance: p.monthly_allowance,
                standard_hours_per_month: p.standard_hours_per_month,
                session_count,
                open_sessions_count,
                attendance_days,
                worked_minutes,
                worked_hours,
                base_pay,
                allowance_pay,
                estimated_wage,
            });
        }

        let total_worked_hours = ((total_worked_minutes as f64 / 60.0) * 100.0).round() / 100.0;
        Ok(PayrollSummaryResponse {
            from: from_str,
            to: to_str,
            total_worked_minutes,
            total_worked_hours,
            total_estimated_payroll,
            items,
        })
    }
}
