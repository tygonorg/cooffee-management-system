use std::collections::HashMap;

use chrono::{DateTime, Utc};
use sqlx::{Postgres, QueryBuilder, Sqlite, Transaction};
use uuid::Uuid;

use crate::{
    db::{DbPool, suppliers::parse_optional_bool, time},
    error::{AppError, AppResult},
    models::{
        ComboItemRequirement, ComboItemView, CreatePromotionRequest, DeletePromotionResponse,
        EvaluatePromotionsRequest, EvaluatePromotionsResponse, EvaluatedPromotion,
        ListPromotionsQuery, PromotionRow, PromotionView, UpdatePromotionRequest,
        compute_promotion_discount, is_within_happy_hour, parse_combo_items_json, validate_hhmm,
        validate_promo_discount_type, validate_promo_type,
    },
};

impl DbPool {
    pub async fn list_promotions(&self, query: &ListPromotionsQuery) -> AppResult<Vec<PromotionView>> {
        let promo_type = match query.promo_type.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(t) => Some(validate_promo_type(t)?),
            None => None,
        };
        let active_only = parse_optional_bool(query.active_only.as_deref())?.unwrap_or(false);
        let search_needle = query
            .search
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_lowercase);

        let rows = match self {
            Self::Sqlite(pool) => {
                let mut qb: QueryBuilder<Sqlite> = QueryBuilder::new(
                    "SELECT id, code, name, description, promo_type, discount_type, discount_value,
                            max_discount_amount, min_order_amount, happy_hour_start, happy_hour_end,
                            combo_items_json, start_at, end_at, usage_limit, usage_count,
                            is_active, created_at, updated_at
                     FROM promotions WHERE 1=1",
                );
                if let Some(ref pt) = promo_type {
                    qb.push(" AND promo_type = ").push_bind(pt);
                }
                if active_only {
                    qb.push(" AND is_active = 1");
                }
                qb.push(" ORDER BY is_active DESC, created_at DESC");
                let all = qb.build_query_as::<PromotionRow>().fetch_all(pool).await?;
                if let Some(ref needle) = search_needle {
                    all.into_iter()
                        .filter(|p| {
                            p.name.to_lowercase().contains(needle)
                                || p.description.to_lowercase().contains(needle)
                                || p.code
                                    .as_deref()
                                    .map(|c| c.to_lowercase().contains(needle))
                                    .unwrap_or(false)
                        })
                        .collect()
                } else {
                    all
                }
            }
            Self::Postgres(pool) => {
                let mut qb: QueryBuilder<Postgres> = QueryBuilder::new(
                    "SELECT id, code, name, description, promo_type, discount_type, discount_value,
                            max_discount_amount, min_order_amount, happy_hour_start, happy_hour_end,
                            combo_items_json, start_at, end_at, usage_limit, usage_count,
                            is_active, created_at, updated_at
                     FROM promotions WHERE 1=1",
                );
                if let Some(ref pt) = promo_type {
                    qb.push(" AND promo_type = ").push_bind(pt);
                }
                if active_only {
                    qb.push(" AND is_active = TRUE");
                }
                if let Some(term) = query.search.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                    let pattern = format!("%{}%", term);
                    qb.push(" AND (name ILIKE ")
                        .push_bind(pattern.clone())
                        .push(" OR description ILIKE ")
                        .push_bind(pattern.clone())
                        .push(" OR COALESCE(code, '') ILIKE ")
                        .push_bind(pattern)
                        .push(")");
                }
                qb.push(" ORDER BY is_active DESC, created_at DESC");
                qb.build_query_as::<PromotionRow>().fetch_all(pool).await?
            }
        };

        self.enrich_promotion_views(rows).await
    }

    pub async fn get_promotion_by_id(&self, id: &str) -> AppResult<PromotionView> {
        let row = match self {
            Self::Sqlite(pool) => {
                sqlx::query_as::<_, PromotionRow>(
                    "SELECT id, code, name, description, promo_type, discount_type, discount_value,
                            max_discount_amount, min_order_amount, happy_hour_start, happy_hour_end,
                            combo_items_json, start_at, end_at, usage_limit, usage_count,
                            is_active, created_at, updated_at
                     FROM promotions WHERE id = ?",
                )
                .bind(id)
                .fetch_optional(pool)
                .await?
            }
            Self::Postgres(pool) => {
                sqlx::query_as::<_, PromotionRow>(
                    "SELECT id, code, name, description, promo_type, discount_type, discount_value,
                            max_discount_amount, min_order_amount, happy_hour_start, happy_hour_end,
                            combo_items_json, start_at, end_at, usage_limit, usage_count,
                            is_active, created_at, updated_at
                     FROM promotions WHERE id = $1",
                )
                .bind(id)
                .fetch_optional(pool)
                .await?
            }
        }
        .ok_or(AppError::NotFound)?;

        let mut views = self.enrich_promotion_views(vec![row]).await?;
        Ok(views.pop().expect("single row"))
    }

    pub async fn create_promotion(&self, req: CreatePromotionRequest) -> AppResult<PromotionView> {
        let promo_type = validate_promo_type(&req.promo_type)?;
        let discount_type = validate_promo_discount_type(&req.discount_type)?;
        let name = req.name.trim().to_string();
        if name.is_empty() {
            return Err(AppError::BadRequest(
                "Tên chương trình khuyến mãi không được để trống.".to_string(),
            ));
        }
        validate_discount_fields(&discount_type, req.discount_value, req.max_discount_amount, req.min_order_amount)?;
        if let Some(lim) = req.usage_limit {
            if lim <= 0 {
                return Err(AppError::BadRequest(
                    "Giới hạn lượt dùng phải lớn hơn 0.".to_string(),
                ));
            }
        }
        if let (Some(s), Some(e)) = (req.start_at, req.end_at) {
            if e < s {
                return Err(AppError::BadRequest(
                    "Thời gian kết thúc khuyến mãi phải sau thời gian bắt đầu.".to_string(),
                ));
            }
        }

        let code = match promo_type.as_str() {
            "voucher" => {
                let c = req
                    .code
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(|s| s.to_uppercase().replace(' ', ""))
                    .ok_or_else(|| {
                        AppError::BadRequest("Voucher bắt buộc có mã khuyến mãi (code).".to_string())
                    })?;
                Some(c)
            }
            _ => None,
        };

        let (hh_start, hh_end) = if promo_type == "happy_hour" {
            let s = validate_hhmm(req.happy_hour_start.as_deref().ok_or_else(|| {
                AppError::BadRequest("Happy Hour bắt buộc nhập giờ bắt đầu (HH:MM).".to_string())
            })?)?;
            let e = validate_hhmm(req.happy_hour_end.as_deref().ok_or_else(|| {
                AppError::BadRequest("Happy Hour bắt buộc nhập giờ kết thúc (HH:MM).".to_string())
            })?)?;
            if s == e {
                return Err(AppError::BadRequest(
                    "Giờ bắt đầu và giờ kết thúc Happy Hour không được trùng nhau.".to_string(),
                ));
            }
            (Some(s), Some(e))
        } else {
            (None, None)
        };

        let combo_items = if promo_type == "combo" {
            if req.combo_items.is_empty() {
                return Err(AppError::BadRequest(
                    "Combo bắt buộc chọn ít nhất 1 món áp dụng.".to_string(),
                ));
            }
            for item in &req.combo_items {
                if item.product_id.trim().is_empty() || item.min_quantity <= 0 {
                    return Err(AppError::BadRequest(
                        "Món trong Combo không hợp lệ (cần product_id và số lượng >= 1).".to_string(),
                    ));
                }
            }
            self.validate_combo_product_ids(&req.combo_items).await?;
            req.combo_items
        } else {
            Vec::new()
        };

        let combo_json = serde_json::to_string(&combo_items)
            .map_err(|e| AppError::Internal(format!("Lỗi serialize combo_items: {}", e)))?;
        let id = Uuid::new_v4().to_string();
        let now = Utc::now();

        match self {
            Self::Sqlite(pool) => {
                let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
                if let Some(ref c) = code {
                    let dup: i64 = sqlx::query_scalar(
                        "SELECT CAST(COUNT(*) AS BIGINT) FROM promotions WHERE code = ?",
                    )
                    .bind(c)
                    .fetch_one(&mut *tx)
                    .await?;
                    if dup > 0 {
                        return Err(AppError::Conflict(format!(
                            "Mã voucher '{}' đã tồn tại.",
                            c
                        )));
                    }
                }
                sqlx::query(
                    "INSERT INTO promotions (
                        id, code, name, description, promo_type, discount_type, discount_value,
                        max_discount_amount, min_order_amount, happy_hour_start, happy_hour_end,
                        combo_items_json, start_at, end_at, usage_limit, usage_count,
                        is_active, created_at, updated_at
                    ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 0, ?, ?, ?)",
                )
                .bind(&id)
                .bind(&code)
                .bind(&name)
                .bind(req.description.trim())
                .bind(&promo_type)
                .bind(&discount_type)
                .bind(req.discount_value)
                .bind(req.max_discount_amount)
                .bind(req.min_order_amount)
                .bind(&hh_start)
                .bind(&hh_end)
                .bind(&combo_json)
                .bind(req.start_at)
                .bind(req.end_at)
                .bind(req.usage_limit)
                .bind(if req.is_active { 1 } else { 0 })
                .bind(now)
                .bind(now)
                .execute(&mut *tx)
                .await
                .map_err(map_unique_promo_err)?;
                tx.commit().await?;
            }
            Self::Postgres(pool) => {
                let mut tx = pool.begin().await?;
                sqlx::query("SELECT pg_advisory_xact_lock(71005)")
                    .execute(&mut *tx)
                    .await?;
                if let Some(ref c) = code {
                    let dup: i64 = sqlx::query_scalar(
                        "SELECT CAST(COUNT(*) AS BIGINT) FROM promotions WHERE code = $1",
                    )
                    .bind(c)
                    .fetch_one(&mut *tx)
                    .await?;
                    if dup > 0 {
                        return Err(AppError::Conflict(format!(
                            "Mã voucher '{}' đã tồn tại.",
                            c
                        )));
                    }
                }
                sqlx::query(
                    "INSERT INTO promotions (
                        id, code, name, description, promo_type, discount_type, discount_value,
                        max_discount_amount, min_order_amount, happy_hour_start, happy_hour_end,
                        combo_items_json, start_at, end_at, usage_limit, usage_count,
                        is_active, created_at, updated_at
                    ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, 0, $16, $17, $18)",
                )
                .bind(&id)
                .bind(&code)
                .bind(&name)
                .bind(req.description.trim())
                .bind(&promo_type)
                .bind(&discount_type)
                .bind(req.discount_value)
                .bind(req.max_discount_amount)
                .bind(req.min_order_amount)
                .bind(&hh_start)
                .bind(&hh_end)
                .bind(&combo_json)
                .bind(req.start_at)
                .bind(req.end_at)
                .bind(req.usage_limit)
                .bind(req.is_active)
                .bind(now)
                .bind(now)
                .execute(&mut *tx)
                .await
                .map_err(map_unique_promo_err)?;
                tx.commit().await?;
            }
        }

        self.get_promotion_by_id(&id).await
    }

    pub async fn update_promotion(
        &self,
        id: &str,
        req: UpdatePromotionRequest,
    ) -> AppResult<PromotionView> {
        let existing = self.get_promotion_by_id(id).await?.promotion;

        let promo_type = match req.promo_type {
            Some(ref pt) => validate_promo_type(pt)?,
            None => existing.promo_type.clone(),
        };
        let discount_type = match req.discount_type {
            Some(ref dt) => validate_promo_discount_type(dt)?,
            None => existing.discount_type.clone(),
        };
        let discount_value = req.discount_value.unwrap_or(existing.discount_value);
        let max_discount_amount = if req.clear_max_discount.unwrap_or(false) {
            None
        } else {
            req.max_discount_amount.or(existing.max_discount_amount)
        };
        let min_order_amount = req.min_order_amount.unwrap_or(existing.min_order_amount);
        validate_discount_fields(&discount_type, discount_value, max_discount_amount, min_order_amount)?;

        let name = match req.name {
            Some(ref n) => {
                let t = n.trim().to_string();
                if t.is_empty() {
                    return Err(AppError::BadRequest(
                        "Tên chương trình khuyến mãi không được để trống.".to_string(),
                    ));
                }
                t
            }
            None => existing.name.clone(),
        };
        let description = req
            .description
            .map(|d| d.trim().to_string())
            .unwrap_or(existing.description);

        let code = match promo_type.as_str() {
            "voucher" => {
                let candidate = req.code.or(existing.code.clone());
                let c = candidate
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(|s| s.to_uppercase().replace(' ', ""))
                    .ok_or_else(|| {
                        AppError::BadRequest("Voucher bắt buộc có mã khuyến mãi (code).".to_string())
                    })?;
                Some(c)
            }
            _ => None,
        };

        let (hh_start, hh_end) = if promo_type == "happy_hour" {
            let s_raw = req.happy_hour_start.or(existing.happy_hour_start);
            let e_raw = req.happy_hour_end.or(existing.happy_hour_end);
            let s = validate_hhmm(s_raw.as_deref().ok_or_else(|| {
                AppError::BadRequest("Happy Hour bắt buộc nhập giờ bắt đầu (HH:MM).".to_string())
            })?)?;
            let e = validate_hhmm(e_raw.as_deref().ok_or_else(|| {
                AppError::BadRequest("Happy Hour bắt buộc nhập giờ kết thúc (HH:MM).".to_string())
            })?)?;
            if s == e {
                return Err(AppError::BadRequest(
                    "Giờ bắt đầu và giờ kết thúc Happy Hour không được trùng nhau.".to_string(),
                ));
            }
            (Some(s), Some(e))
        } else {
            (None, None)
        };

        let combo_json = if promo_type == "combo" {
            let items = match req.combo_items {
                Some(list) => {
                    if list.is_empty() {
                        return Err(AppError::BadRequest(
                            "Combo bắt buộc chọn ít nhất 1 món áp dụng.".to_string(),
                        ));
                    }
                    for it in &list {
                        if it.product_id.trim().is_empty() || it.min_quantity <= 0 {
                            return Err(AppError::BadRequest(
                                "Món trong Combo không hợp lệ.".to_string(),
                            ));
                        }
                    }
                    self.validate_combo_product_ids(&list).await?;
                    list
                }
                None => parse_combo_items_json(&existing.combo_items_json),
            };
            if items.is_empty() {
                return Err(AppError::BadRequest(
                    "Combo bắt buộc chọn ít nhất 1 món áp dụng.".to_string(),
                ));
            }
            serde_json::to_string(&items)
                .map_err(|e| AppError::Internal(format!("Lỗi serialize combo_items: {}", e)))?
        } else {
            "[]".to_string()
        };

        let start_at = if req.clear_start_at.unwrap_or(false) {
            None
        } else {
            req.start_at.or(existing.start_at)
        };
        let end_at = if req.clear_end_at.unwrap_or(false) {
            None
        } else {
            req.end_at.or(existing.end_at)
        };
        if let (Some(s), Some(e)) = (start_at, end_at) {
            if e < s {
                return Err(AppError::BadRequest(
                    "Thời gian kết thúc khuyến mãi phải sau thời gian bắt đầu.".to_string(),
                ));
            }
        }
        let usage_limit = if req.clear_usage_limit.unwrap_or(false) {
            None
        } else {
            req.usage_limit.or(existing.usage_limit)
        };
        if let Some(lim) = usage_limit {
            if lim <= 0 {
                return Err(AppError::BadRequest(
                    "Giới hạn lượt dùng phải lớn hơn 0.".to_string(),
                ));
            }
        }
        let is_active = req.is_active.unwrap_or(existing.is_active);
        let now = Utc::now();

        match self {
            Self::Sqlite(pool) => {
                let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
                if let Some(ref c) = code {
                    let dup: i64 = sqlx::query_scalar(
                        "SELECT CAST(COUNT(*) AS BIGINT) FROM promotions WHERE code = ? AND id <> ?",
                    )
                    .bind(c)
                    .bind(id)
                    .fetch_one(&mut *tx)
                    .await?;
                    if dup > 0 {
                        return Err(AppError::Conflict(format!(
                            "Mã voucher '{}' đã tồn tại.",
                            c
                        )));
                    }
                }
                sqlx::query(
                    "UPDATE promotions
                     SET code = ?, name = ?, description = ?, promo_type = ?, discount_type = ?,
                         discount_value = ?, max_discount_amount = ?, min_order_amount = ?,
                         happy_hour_start = ?, happy_hour_end = ?, combo_items_json = ?,
                         start_at = ?, end_at = ?, usage_limit = ?, is_active = ?, updated_at = ?
                     WHERE id = ?",
                )
                .bind(&code)
                .bind(&name)
                .bind(&description)
                .bind(&promo_type)
                .bind(&discount_type)
                .bind(discount_value)
                .bind(max_discount_amount)
                .bind(min_order_amount)
                .bind(&hh_start)
                .bind(&hh_end)
                .bind(&combo_json)
                .bind(start_at)
                .bind(end_at)
                .bind(usage_limit)
                .bind(if is_active { 1 } else { 0 })
                .bind(now)
                .bind(id)
                .execute(&mut *tx)
                .await
                .map_err(map_unique_promo_err)?;
                tx.commit().await?;
            }
            Self::Postgres(pool) => {
                let mut tx = pool.begin().await?;
                sqlx::query("SELECT pg_advisory_xact_lock(71005)")
                    .execute(&mut *tx)
                    .await?;
                if let Some(ref c) = code {
                    let dup: i64 = sqlx::query_scalar(
                        "SELECT CAST(COUNT(*) AS BIGINT) FROM promotions WHERE code = $1 AND id <> $2",
                    )
                    .bind(c)
                    .bind(id)
                    .fetch_one(&mut *tx)
                    .await?;
                    if dup > 0 {
                        return Err(AppError::Conflict(format!(
                            "Mã voucher '{}' đã tồn tại.",
                            c
                        )));
                    }
                }
                sqlx::query(
                    "UPDATE promotions
                     SET code = $1, name = $2, description = $3, promo_type = $4, discount_type = $5,
                         discount_value = $6, max_discount_amount = $7, min_order_amount = $8,
                         happy_hour_start = $9, happy_hour_end = $10, combo_items_json = $11,
                         start_at = $12, end_at = $13, usage_limit = $14, is_active = $15, updated_at = $16
                     WHERE id = $17",
                )
                .bind(&code)
                .bind(&name)
                .bind(&description)
                .bind(&promo_type)
                .bind(&discount_type)
                .bind(discount_value)
                .bind(max_discount_amount)
                .bind(min_order_amount)
                .bind(&hh_start)
                .bind(&hh_end)
                .bind(&combo_json)
                .bind(start_at)
                .bind(end_at)
                .bind(usage_limit)
                .bind(is_active)
                .bind(now)
                .bind(id)
                .execute(&mut *tx)
                .await
                .map_err(map_unique_promo_err)?;
                tx.commit().await?;
            }
        }

        self.get_promotion_by_id(id).await
    }

    pub async fn delete_promotion(&self, id: &str) -> AppResult<DeletePromotionResponse> {
        let now = Utc::now();
        let deactivated = match self {
            Self::Sqlite(pool) => {
                let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
                let exists: i64 = sqlx::query_scalar(
                    "SELECT CAST(COUNT(*) AS BIGINT) FROM promotions WHERE id = ?",
                )
                .bind(id)
                .fetch_one(&mut *tx)
                .await?;
                if exists == 0 {
                    return Err(AppError::NotFound);
                }
                let ref_count: i64 = sqlx::query_scalar(
                    "SELECT CAST(COUNT(*) AS BIGINT) FROM orders WHERE promotion_id = ?",
                )
                .bind(id)
                .fetch_one(&mut *tx)
                .await?;
                if ref_count > 0 {
                    sqlx::query("UPDATE promotions SET is_active = 0, updated_at = ? WHERE id = ?")
                        .bind(now)
                        .bind(id)
                        .execute(&mut *tx)
                        .await?;
                    tx.commit().await?;
                    true
                } else {
                    sqlx::query("DELETE FROM promotions WHERE id = ?")
                        .bind(id)
                        .execute(&mut *tx)
                        .await?;
                    tx.commit().await?;
                    false
                }
            }
            Self::Postgres(pool) => {
                let mut tx = pool.begin().await?;
                sqlx::query("SELECT pg_advisory_xact_lock(71005)")
                    .execute(&mut *tx)
                    .await?;
                let exists: i64 = sqlx::query_scalar(
                    "SELECT CAST(COUNT(*) AS BIGINT) FROM promotions WHERE id = $1",
                )
                .bind(id)
                .fetch_one(&mut *tx)
                .await?;
                if exists == 0 {
                    return Err(AppError::NotFound);
                }
                let ref_count: i64 = sqlx::query_scalar(
                    "SELECT CAST(COUNT(*) AS BIGINT) FROM orders WHERE promotion_id = $1",
                )
                .bind(id)
                .fetch_one(&mut *tx)
                .await?;
                if ref_count > 0 {
                    sqlx::query("UPDATE promotions SET is_active = FALSE, updated_at = $1 WHERE id = $2")
                        .bind(now)
                        .bind(id)
                        .execute(&mut *tx)
                        .await?;
                    tx.commit().await?;
                    true
                } else {
                    sqlx::query("DELETE FROM promotions WHERE id = $1")
                        .bind(id)
                        .execute(&mut *tx)
                        .await?;
                    tx.commit().await?;
                    false
                }
            }
        };

        if deactivated {
            let promo = self.get_promotion_by_id(id).await?;
            Ok(DeletePromotionResponse {
                deleted: false,
                deactivated: true,
                promotion: Some(promo),
            })
        } else {
            Ok(DeletePromotionResponse {
                deleted: true,
                deactivated: false,
                promotion: None,
            })
        }
    }

    pub async fn evaluate_promotions(
        &self,
        req: EvaluatePromotionsRequest,
        default_timezone: &str,
    ) -> AppResult<EvaluatePromotionsResponse> {
        let settings = self.get_store_settings(default_timezone).await?;
        let now = Utc::now();
        let evaluated_hhmm = match req.now_hhmm.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(hhmm) => validate_hhmm(hhmm)?,
            None => time::local_hhmm_from_utc(now, &settings.timezone),
        };
        let requested_code = req
            .code
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.to_uppercase().replace(' ', ""));

        let mut item_qty: HashMap<String, i32> = HashMap::new();
        for it in &req.items {
            if it.quantity > 0 {
                *item_qty.entry(it.product_id.clone()).or_insert(0) += it.quantity;
            }
        }

        let active_promos = self
            .list_promotions(&ListPromotionsQuery {
                active_only: Some("true".to_string()),
                ..Default::default()
            })
            .await?;

        let mut eligible = Vec::new();
        let mut matched_code_promo = false;
        let mut code_error: Option<String> = None;

        for pv in active_promos {
            let p = &pv.promotion;
            let is_voucher_match = requested_code.as_deref().is_some()
                && p.promo_type == "voucher"
                && p.code.as_deref() == requested_code.as_deref();

            if is_voucher_match {
                matched_code_promo = true;
            }

            if p.promo_type == "voucher" && !is_voucher_match {
                continue;
            }

            match check_promo_eligibility(p, req.subtotal, &item_qty, now, &evaluated_hhmm) {
                Ok(discount_amount) => {
                    eligible.push(EvaluatedPromotion {
                        promotion: pv,
                        discount_amount,
                    });
                }
                Err(reason) => {
                    if is_voucher_match {
                        code_error = Some(reason);
                    }
                }
            }
        }

        if requested_code.is_some() && !matched_code_promo {
            // Check whether voucher exists but is inactive
            let inactive_exists = self.find_promotion_by_code(requested_code.as_deref().unwrap()).await?;
            code_error = Some(if inactive_exists.is_some() {
                "Mã voucher hiện đang tạm ngưng hoạt động.".to_string()
            } else {
                format!(
                    "Không tìm thấy mã voucher '{}'.",
                    requested_code.unwrap()
                )
            });
        }

        eligible.sort_by(|a, b| b.discount_amount.cmp(&a.discount_amount));

        Ok(EvaluatePromotionsResponse {
            evaluated_hhmm,
            eligible,
            code_error,
        })
    }

    pub async fn find_promotion_by_code(&self, upper_code: &str) -> AppResult<Option<PromotionRow>> {
        let row = match self {
            Self::Sqlite(pool) => {
                sqlx::query_as::<_, PromotionRow>(
                    "SELECT id, code, name, description, promo_type, discount_type, discount_value,
                            max_discount_amount, min_order_amount, happy_hour_start, happy_hour_end,
                            combo_items_json, start_at, end_at, usage_limit, usage_count,
                            is_active, created_at, updated_at
                     FROM promotions WHERE UPPER(code) = UPPER(?)",
                )
                .bind(upper_code)
                .fetch_optional(pool)
                .await?
            }
            Self::Postgres(pool) => {
                sqlx::query_as::<_, PromotionRow>(
                    "SELECT id, code, name, description, promo_type, discount_type, discount_value,
                            max_discount_amount, min_order_amount, happy_hour_start, happy_hour_end,
                            combo_items_json, start_at, end_at, usage_limit, usage_count,
                            is_active, created_at, updated_at
                     FROM promotions WHERE UPPER(code) = UPPER($1)",
                )
                .bind(upper_code)
                .fetch_optional(pool)
                .await?
            }
        };
        Ok(row)
    }

    pub(crate) async fn seed_demo_promotions_if_empty(&self) -> AppResult<bool> {
        let promo_count: i64 = match self {
            Self::Sqlite(pool) => {
                sqlx::query_scalar("SELECT CAST(COUNT(*) AS BIGINT) FROM promotions")
                    .fetch_one(pool)
                    .await?
            }
            Self::Postgres(pool) => {
                sqlx::query_scalar("SELECT CAST(COUNT(*) AS BIGINT) FROM promotions")
                    .fetch_one(pool)
                    .await?
            }
        };
        if promo_count > 0 {
            return Ok(false);
        }

        // 1. Voucher CHAOBAN15
        self.create_promotion(CreatePromotionRequest {
            code: Some("CHAOBAN15".to_string()),
            name: "Giảm 15% Chào Bạn Mới".to_string(),
            description: "Áp dụng cho hóa đơn từ 50.000₫, giảm tối đa 30.000₫.".to_string(),
            promo_type: "voucher".to_string(),
            discount_type: "percent".to_string(),
            discount_value: 15,
            max_discount_amount: Some(30_000),
            min_order_amount: 50_000,
            happy_hour_start: None,
            happy_hour_end: None,
            combo_items: Vec::new(),
            start_at: None,
            end_at: None,
            usage_limit: None,
            is_active: true,
        })
        .await?;

        // 2. Happy Hour 14:00 - 17:00
        self.create_promotion(CreatePromotionRequest {
            code: None,
            name: "Giờ Vàng Chiều 14h–17h".to_string(),
            description: "Tự động giảm 15% mọi đơn hàng trong khung giờ 14:00–17:00.".to_string(),
            promo_type: "happy_hour".to_string(),
            discount_type: "percent".to_string(),
            discount_value: 15,
            max_discount_amount: None,
            min_order_amount: 0,
            happy_hour_start: Some("14:00".to_string()),
            happy_hour_end: Some("17:00".to_string()),
            combo_items: Vec::new(),
            start_at: None,
            end_at: None,
            usage_limit: None,
            is_active: true,
        })
        .await?;

        // 3. Combo CF02 + BK01 (only if demo products exist)
        let cf02_id = self.find_product_id_by_sku("CF02").await?;
        let bk01_id = self.find_product_id_by_sku("BK01").await?;
        if let (Some(cf02), Some(bk01)) = (cf02_id, bk01_id) {
            self.create_promotion(CreatePromotionRequest {
                code: None,
                name: "Combo Sáng Cà Phê + Croissant".to_string(),
                description: "Mua Cà phê sữa đá + Bánh Croissant bơ giảm ngay 15.000₫.".to_string(),
                promo_type: "combo".to_string(),
                discount_type: "fixed".to_string(),
                discount_value: 15_000,
                max_discount_amount: None,
                min_order_amount: 0,
                happy_hour_start: None,
                happy_hour_end: None,
                combo_items: vec![
                    ComboItemRequirement {
                        product_id: cf02,
                        min_quantity: 1,
                    },
                    ComboItemRequirement {
                        product_id: bk01,
                        min_quantity: 1,
                    },
                ],
                start_at: None,
                end_at: None,
                usage_limit: None,
                is_active: true,
            })
            .await?;
        }

        tracing::info!("Đã khởi tạo dữ liệu mẫu 3 chương trình khuyến mãi (CHAOBAN15, Happy Hour, Combo)");
        Ok(true)
    }

    async fn find_product_id_by_sku(&self, sku: &str) -> AppResult<Option<String>> {
        let id = match self {
            Self::Sqlite(pool) => {
                sqlx::query_scalar("SELECT id FROM products WHERE sku = ?")
                    .bind(sku)
                    .fetch_optional(pool)
                    .await?
            }
            Self::Postgres(pool) => {
                sqlx::query_scalar("SELECT id FROM products WHERE sku = $1")
                    .bind(sku)
                    .fetch_optional(pool)
                    .await?
            }
        };
        Ok(id)
    }

    async fn validate_combo_product_ids(&self, items: &[ComboItemRequirement]) -> AppResult<()> {
        for item in items {
            let exists: i64 = match self {
                Self::Sqlite(pool) => {
                    sqlx::query_scalar(
                        "SELECT CAST(COUNT(*) AS BIGINT) FROM products WHERE id = ?",
                    )
                    .bind(&item.product_id)
                    .fetch_one(pool)
                    .await?
                }
                Self::Postgres(pool) => {
                    sqlx::query_scalar(
                        "SELECT CAST(COUNT(*) AS BIGINT) FROM products WHERE id = $1",
                    )
                    .bind(&item.product_id)
                    .fetch_one(pool)
                    .await?
                }
            };
            if exists == 0 {
                return Err(AppError::BadRequest(format!(
                    "Món '{}' trong Combo không tồn tại.",
                    item.product_id
                )));
            }
        }
        Ok(())
    }

    async fn enrich_promotion_views(&self, rows: Vec<PromotionRow>) -> AppResult<Vec<PromotionView>> {
        if rows.is_empty() {
            return Ok(Vec::new());
        }
        let mut prod_ids = Vec::new();
        for r in &rows {
            if r.promo_type == "combo" {
                for ci in parse_combo_items_json(&r.combo_items_json) {
                    if !prod_ids.contains(&ci.product_id) {
                        prod_ids.push(ci.product_id);
                    }
                }
            }
        }

        let mut prod_map: HashMap<String, (String, String)> = HashMap::new();
        if !prod_ids.is_empty() {
            match self {
                Self::Sqlite(pool) => {
                    let mut qb: QueryBuilder<Sqlite> =
                        QueryBuilder::new("SELECT id, sku, name FROM products WHERE id IN (");
                    let mut sep = qb.separated(", ");
                    for pid in &prod_ids {
                        sep.push_bind(pid);
                    }
                    sep.push_unseparated(")");
                    for (id, sku, name) in qb.build_query_as::<(String, String, String)>().fetch_all(pool).await? {
                        prod_map.insert(id, (sku, name));
                    }
                }
                Self::Postgres(pool) => {
                    let mut qb: QueryBuilder<Postgres> =
                        QueryBuilder::new("SELECT id, sku, name FROM products WHERE id IN (");
                    let mut sep = qb.separated(", ");
                    for pid in &prod_ids {
                        sep.push_bind(pid);
                    }
                    sep.push_unseparated(")");
                    for (id, sku, name) in qb.build_query_as::<(String, String, String)>().fetch_all(pool).await? {
                        prod_map.insert(id, (sku, name));
                    }
                }
            }
        }

        Ok(rows
            .into_iter()
            .map(|r| {
                let combo_items = if r.promo_type == "combo" {
                    parse_combo_items_json(&r.combo_items_json)
                        .into_iter()
                        .map(|ci| {
                            let (sku, name) = match prod_map.get(&ci.product_id) {
                                Some((s, n)) => (Some(s.clone()), Some(n.clone())),
                                None => (None, None),
                            };
                            ComboItemView {
                                product_id: ci.product_id,
                                product_sku: sku,
                                product_name: name,
                                min_quantity: ci.min_quantity,
                            }
                        })
                        .collect()
                } else {
                    Vec::new()
                };
                PromotionView {
                    promotion: r,
                    combo_items,
                }
            })
            .collect())
    }
}

// ----------------------------------------------------------------------
// Transactional helpers called by orders.rs (under lock 71005 on PG)
// ----------------------------------------------------------------------
pub fn check_promo_eligibility(
    p: &PromotionRow,
    subtotal: i64,
    item_qty: &HashMap<String, i32>,
    now: DateTime<Utc>,
    cur_hhmm: &str,
) -> Result<i64, String> {
    if !p.is_active {
        return Err("Chương trình khuyến mãi hiện đang tạm ngưng.".to_string());
    }
    if let Some(start) = p.start_at {
        if now < start {
            return Err("Chương trình khuyến mãi chưa đến thời gian áp dụng.".to_string());
        }
    }
    if let Some(end) = p.end_at {
        if now > end {
            return Err("Chương trình khuyến mãi đã hết hạn.".to_string());
        }
    }
    if let Some(limit) = p.usage_limit {
        if p.usage_count >= limit {
            return Err("Chương trình khuyến mãi đã hết lượt sử dụng.".to_string());
        }
    }
    if subtotal < p.min_order_amount {
        return Err(format!(
            "Đơn hàng cần tối thiểu {}₫ để áp dụng '{}'.",
            p.min_order_amount, p.name
        ));
    }

    match p.promo_type.as_str() {
        "happy_hour" => {
            let (Some(start), Some(end)) = (p.happy_hour_start.as_deref(), p.happy_hour_end.as_deref()) else {
                return Err("Khuyến mãi Happy Hour chưa cấu hình khung giờ.".to_string());
            };
            if !is_within_happy_hour(cur_hhmm, start, end) {
                return Err(format!(
                    "Khuyến mãi '{}' chỉ áp dụng trong khung giờ {}–{} (hiện tại {}).",
                    p.name, start, end, cur_hhmm
                ));
            }
        }
        "combo" => {
            let reqs = parse_combo_items_json(&p.combo_items_json);
            if reqs.is_empty() {
                return Err("Combo chưa cấu hình danh sách món.".to_string());
            }
            for req in &reqs {
                let qty = item_qty.get(&req.product_id).copied().unwrap_or(0);
                if qty < req.min_quantity {
                    return Err(format!(
                        "Đơn hàng chưa đủ số lượng món yêu cầu cho '{}'.",
                        p.name
                    ));
                }
            }
        }
        _ => {}
    }

    Ok(compute_promotion_discount(
        subtotal,
        &p.discount_type,
        p.discount_value,
        p.max_discount_amount,
    ))
}

pub async fn resolve_and_validate_promo_sqlite(
    tx: &mut Transaction<'_, Sqlite>,
    promotion_id: Option<&str>,
    promotion_code: Option<&str>,
    item_qty: &HashMap<String, i32>,
    subtotal: i64,
    now: DateTime<Utc>,
    tz: &str,
) -> AppResult<Option<(PromotionRow, i64)>> {
    let pid = promotion_id.map(str::trim).filter(|s| !s.is_empty());
    let pcode = promotion_code
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_uppercase().replace(' ', ""));

    if pid.is_none() && pcode.is_none() {
        return Ok(None);
    }

    let promo: PromotionRow = if let Some(id) = pid {
        sqlx::query_as(
            "SELECT id, code, name, description, promo_type, discount_type, discount_value,
                    max_discount_amount, min_order_amount, happy_hour_start, happy_hour_end,
                    combo_items_json, start_at, end_at, usage_limit, usage_count,
                    is_active, created_at, updated_at
             FROM promotions WHERE id = ?",
        )
        .bind(id)
        .fetch_optional(&mut **tx)
        .await?
        .ok_or_else(|| AppError::BadRequest("Không tìm thấy chương trình khuyến mãi.".to_string()))?
    } else {
        let code = pcode.as_deref().unwrap();
        sqlx::query_as(
            "SELECT id, code, name, description, promo_type, discount_type, discount_value,
                    max_discount_amount, min_order_amount, happy_hour_start, happy_hour_end,
                    combo_items_json, start_at, end_at, usage_limit, usage_count,
                    is_active, created_at, updated_at
             FROM promotions WHERE UPPER(code) = UPPER(?)",
        )
        .bind(code)
        .fetch_optional(&mut **tx)
        .await?
        .ok_or_else(|| AppError::BadRequest(format!("Không tìm thấy mã khuyến mãi '{}'.", code)))?
    };

    if let (Some(_), Some(ref code)) = (pid, &pcode) {
        if promo.code.as_deref().map(str::to_uppercase).as_deref() != Some(code.as_str()) {
            return Err(AppError::BadRequest(
                "Mã voucher và ID khuyến mãi không khớp nhau.".to_string(),
            ));
        }
    }

    let hhmm = time::local_hhmm_from_utc(now, tz);
    let discount = check_promo_eligibility(&promo, subtotal, item_qty, now, &hhmm)
        .map_err(AppError::BadRequest)?;
    Ok(Some((promo, discount)))
}

pub async fn resolve_and_validate_promo_pg(
    tx: &mut Transaction<'_, Postgres>,
    promotion_id: Option<&str>,
    promotion_code: Option<&str>,
    item_qty: &HashMap<String, i32>,
    subtotal: i64,
    now: DateTime<Utc>,
    tz: &str,
) -> AppResult<Option<(PromotionRow, i64)>> {
    let pid = promotion_id.map(str::trim).filter(|s| !s.is_empty());
    let pcode = promotion_code
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_uppercase().replace(' ', ""));

    if pid.is_none() && pcode.is_none() {
        return Ok(None);
    }

    let promo: PromotionRow = if let Some(id) = pid {
        sqlx::query_as(
            "SELECT id, code, name, description, promo_type, discount_type, discount_value,
                    max_discount_amount, min_order_amount, happy_hour_start, happy_hour_end,
                    combo_items_json, start_at, end_at, usage_limit, usage_count,
                    is_active, created_at, updated_at
             FROM promotions WHERE id = $1 FOR UPDATE",
        )
        .bind(id)
        .fetch_optional(&mut **tx)
        .await?
        .ok_or_else(|| AppError::BadRequest("Không tìm thấy chương trình khuyến mãi.".to_string()))?
    } else {
        let code = pcode.as_deref().unwrap();
        sqlx::query_as(
            "SELECT id, code, name, description, promo_type, discount_type, discount_value,
                    max_discount_amount, min_order_amount, happy_hour_start, happy_hour_end,
                    combo_items_json, start_at, end_at, usage_limit, usage_count,
                    is_active, created_at, updated_at
             FROM promotions WHERE UPPER(code) = UPPER($1) FOR UPDATE",
        )
        .bind(code)
        .fetch_optional(&mut **tx)
        .await?
        .ok_or_else(|| AppError::BadRequest(format!("Không tìm thấy mã khuyến mãi '{}'.", code)))?
    };

    if let (Some(_), Some(ref code)) = (pid, &pcode) {
        if promo.code.as_deref().map(str::to_uppercase).as_deref() != Some(code.as_str()) {
            return Err(AppError::BadRequest(
                "Mã voucher và ID khuyến mãi không khớp nhau.".to_string(),
            ));
        }
    }

    let hhmm = time::local_hhmm_from_utc(now, tz);
    let discount = check_promo_eligibility(&promo, subtotal, item_qty, now, &hhmm)
        .map_err(AppError::BadRequest)?;
    Ok(Some((promo, discount)))
}

pub async fn increment_promo_usage_sqlite(
    tx: &mut Transaction<'_, Sqlite>,
    promo_id: &str,
    now: DateTime<Utc>,
) -> AppResult<()> {
    sqlx::query(
        "UPDATE promotions SET usage_count = usage_count + 1, updated_at = ? WHERE id = ?",
    )
    .bind(now)
    .bind(promo_id)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub async fn increment_promo_usage_pg(
    tx: &mut Transaction<'_, Postgres>,
    promo_id: &str,
    now: DateTime<Utc>,
) -> AppResult<()> {
    sqlx::query(
        "UPDATE promotions SET usage_count = usage_count + 1, updated_at = $1 WHERE id = $2",
    )
    .bind(now)
    .bind(promo_id)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

fn validate_discount_fields(
    discount_type: &str,
    discount_value: i64,
    max_discount_amount: Option<i64>,
    min_order_amount: i64,
) -> AppResult<()> {
    if discount_value <= 0 {
        return Err(AppError::BadRequest(
            "Giá trị giảm giá phải lớn hơn 0.".to_string(),
        ));
    }
    if discount_type == "percent" && discount_value > 100 {
        return Err(AppError::BadRequest(
            "Phần trăm giảm giá phải nằm trong khoảng 1%–100%.".to_string(),
        ));
    }
    if let Some(cap) = max_discount_amount {
        if cap < 0 {
            return Err(AppError::BadRequest(
                "Giảm tối đa không được âm.".to_string(),
            ));
        }
    }
    if min_order_amount < 0 {
        return Err(AppError::BadRequest(
            "Đơn tối thiểu không được âm.".to_string(),
        ));
    }
    Ok(())
}

fn map_unique_promo_err(err: sqlx::Error) -> AppError {
    if let sqlx::Error::Database(ref db_err) = err {
        let code = db_err.code().as_deref().unwrap_or("").to_string();
        let msg = db_err.message().to_lowercase();
        if code == "23505" || msg.contains("unique constraint") {
            return AppError::Conflict("Mã khuyến mãi (voucher) đã tồn tại.".to_string());
        }
    }
    AppError::Database(err)
}
