use std::collections::HashMap;

use chrono::Utc;
use sqlx::{Postgres, QueryBuilder, Sqlite};
use uuid::Uuid;

use crate::{
    db::DbPool,
    error::{AppError, AppResult},
    models::{
        Category, CreateCategoryRequest, CreateModifierGroupRequest, CreateProductRequest,
        ListProductsQuery, ModifierGroupDetail, ModifierGroupRow, ModifierOption,
        ModifierOptionInput, PosMenuResponse, ProductDetail, ProductModifierGroupLink, ProductRow,
        ProductVariant, ProductVariantInput, UpdateCategoryRequest, UpdateModifierGroupRequest,
        UpdateProductRequest, validate_product_status, validate_selection_type,
    },
};

impl DbPool {
    // ------------------------------------------------------------------
    // Demo Seed (idempotent)
    // ------------------------------------------------------------------
    pub async fn seed_demo_menu_if_empty(&self) -> AppResult<bool> {
        let count: i64 = match self {
            Self::Sqlite(pool) => {
                sqlx::query_scalar("SELECT CAST(COUNT(*) AS BIGINT) FROM categories")
                    .fetch_one(pool)
                    .await?
            }
            Self::Postgres(pool) => {
                sqlx::query_scalar("SELECT CAST(COUNT(*) AS BIGINT) FROM categories")
                    .fetch_one(pool)
                    .await?
            }
        };
        if count > 0 {
            return Ok(false);
        }

        // 1. Modifier groups
        let sugar_group = self
            .create_modifier_group(CreateModifierGroupRequest {
                name: "Mức đường".to_string(),
                selection_type: "single".to_string(),
                is_required: false,
                sort_order: 1,
                options: vec![
                    mod_opt("100% đường", 0, 1),
                    mod_opt("70% đường", 0, 2),
                    mod_opt("50% đường", 0, 3),
                    mod_opt("30% đường", 0, 4),
                    mod_opt("Không đường", 0, 5),
                ],
            })
            .await?;

        let ice_group = self
            .create_modifier_group(CreateModifierGroupRequest {
                name: "Mức đá".to_string(),
                selection_type: "single".to_string(),
                is_required: false,
                sort_order: 2,
                options: vec![
                    mod_opt("Đá bình thường", 0, 1),
                    mod_opt("Ít đá", 0, 2),
                    mod_opt("Đá riêng", 0, 3),
                    mod_opt("Nóng / Không đá", 0, 4),
                ],
            })
            .await?;

        let topping_group = self
            .create_modifier_group(CreateModifierGroupRequest {
                name: "Topping".to_string(),
                selection_type: "multiple".to_string(),
                is_required: false,
                sort_order: 3,
                options: vec![
                    mod_opt("Trân châu trắng", 8_000, 1),
                    mod_opt("Kem cheese", 12_000, 2),
                    mod_opt("Thạch cà phê", 8_000, 3),
                    mod_opt("Shot Espresso thêm", 10_000, 4),
                    mod_opt("Đào miếng", 10_000, 5),
                ],
            })
            .await?;

        let drink_mods = vec![
            sugar_group.id.clone(),
            ice_group.id.clone(),
            topping_group.id.clone(),
        ];
        let coffee_no_sugar_mods = vec![
            sugar_group.id.clone(),
            ice_group.id.clone(),
            topping_group.id.clone(),
        ];

        // 2. Categories (5)
        let cat_vn = self
            .create_category(CreateCategoryRequest {
                name: "Cà phê truyền thống".to_string(),
                description: "Phin Việt Nam đậm đà, rang mộc nguyên chất".to_string(),
                sort_order: 1,
                is_active: true,
            })
            .await?;
        let cat_esp = self
            .create_category(CreateCategoryRequest {
                name: "Cà phê máy".to_string(),
                description: "Espresso, Latte, Cappuccino & Cold Brew".to_string(),
                sort_order: 2,
                is_active: true,
            })
            .await?;
        let cat_tea = self
            .create_category(CreateCategoryRequest {
                name: "Trà & Trái cây".to_string(),
                description: "Trà ủ lạnh thanh mát kết hợp trái cây tươi".to_string(),
                sort_order: 3,
                is_active: true,
            })
            .await?;
        let cat_ice = self
            .create_category(CreateCategoryRequest {
                name: "Đá xay & Matcha".to_string(),
                description: "Thức uống mát lạnh, kem béo mịn".to_string(),
                sort_order: 4,
                is_active: true,
            })
            .await?;
        let cat_bakery = self
            .create_category(CreateCategoryRequest {
                name: "Bánh ngọt".to_string(),
                description: "Bánh nướng thủ công dùng kèm cà phê".to_string(),
                sort_order: 5,
                is_active: true,
            })
            .await?;

        // 3. Products (14+)
        let size_sml = || {
            vec![
                variant("Size S", 0, true, 1),
                variant("Size M", 6_000, false, 2),
                variant("Size L", 12_000, false, 3),
            ]
        };
        let size_ml = || {
            vec![
                variant("Size M", 0, true, 1),
                variant("Size L", 10_000, false, 2),
            ]
        };

        let demo_products: Vec<CreateProductRequest> = vec![
            prod(&cat_vn.id, "CF01", "Cà phê đen đá", "Cà phê phin rang đậm nguyên chất", 29_000, 1, size_sml(), drink_mods.clone()),
            prod(&cat_vn.id, "CF02", "Cà phê sữa đá", "Phin Robusta kết hợp sữa đặc thơm béo", 35_000, 2, size_sml(), drink_mods.clone()),
            prod(&cat_vn.id, "CF03", "Bạc xỉu", "Ngọt dịu béo ngậy sữa tươi và sữa đặc", 39_000, 3, size_sml(), drink_mods.clone()),
            prod(&cat_vn.id, "CF04", "Cà phê muối", "Lớp kem muối béo mặn hòa quyện cà phê phin", 42_000, 4, size_ml(), drink_mods.clone()),
            prod(&cat_esp.id, "ES01", "Espresso", "Cà phê máy chiết xuất nguyên bản", 35_000, 1, vec![variant("Single", 0, true, 1), variant("Double", 12_000, false, 2)], vec![sugar_group.id.clone()]),
            prod(&cat_esp.id, "ES02", "Americano", "Espresso pha loãng thanh nhẹ, dễ uống", 39_000, 2, size_sml(), coffee_no_sugar_mods.clone()),
            prod(&cat_esp.id, "ES03", "Cappuccino", "Bọt sữa mịn dày kiểu Ý", 49_000, 3, size_ml(), vec![sugar_group.id.clone(), ice_group.id.clone()]),
            prod(&cat_esp.id, "ES04", "Latte", "Espresso đậm dịu hòa sữa tươi đánh nóng/đá", 52_000, 4, size_ml(), drink_mods.clone()),
            prod(&cat_esp.id, "CB01", "Cold Brew cam vàng", "Cà phê ủ lạnh 18 giờ với cam vàng tươi", 55_000, 5, size_ml(), vec![sugar_group.id.clone(), ice_group.id.clone()]),
            prod(&cat_tea.id, "TR01", "Trà đào cam sả", "Trà ô long thanh mát, đào giòn và hương sả", 45_000, 1, size_sml(), drink_mods.clone()),
            prod(&cat_tea.id, "TR02", "Trà vải hoa hồng", "Trà nhài ủ lạnh cùng vải thiều và syrup hoa hồng", 45_000, 2, size_sml(), drink_mods.clone()),
            prod(&cat_ice.id, "MC01", "Matcha Latte", "Bột trà xanh Uji cao cấp cùng sữa tươi", 55_000, 1, size_sml(), drink_mods.clone()),
            prod(&cat_ice.id, "DX01", "Đá xay Cookie Cream", "Bánh Oreo xay mịn cùng lớp kem tươi béo", 59_000, 2, size_ml(), vec![sugar_group.id.clone(), topping_group.id.clone()]),
            prod(&cat_bakery.id, "BK01", "Bánh Croissant bơ", "Bánh sừng bò nghìn lớp nướng giòn mỗi sáng", 35_000, 1, vec![], vec![]),
            prod(&cat_bakery.id, "BK02", "Bánh Tiramisu", "Bánh mềm mịn vị mascarpone và cacao", 49_000, 2, vec![], vec![]),
        ];

        for item in demo_products {
            self.create_product(item).await?;
        }

        tracing::info!("Đã khởi tạo dữ liệu mẫu thực đơn tiếng Việt (5 danh mục, 15 món, 3 nhóm tùy chọn)");
        Ok(true)
    }

    // ------------------------------------------------------------------
    // Categories
    // ------------------------------------------------------------------
    pub async fn list_categories(&self, include_inactive: bool) -> AppResult<Vec<Category>> {
        let rows = match self {
            Self::Sqlite(pool) => {
                if include_inactive {
                    sqlx::query_as::<_, Category>(
                        "SELECT id, name, description, sort_order, is_active, created_at, updated_at
                         FROM categories ORDER BY sort_order ASC, name ASC",
                    )
                    .fetch_all(pool)
                    .await?
                } else {
                    sqlx::query_as::<_, Category>(
                        "SELECT id, name, description, sort_order, is_active, created_at, updated_at
                         FROM categories WHERE is_active = 1 ORDER BY sort_order ASC, name ASC",
                    )
                    .fetch_all(pool)
                    .await?
                }
            }
            Self::Postgres(pool) => {
                if include_inactive {
                    sqlx::query_as::<_, Category>(
                        "SELECT id, name, description, sort_order, is_active, created_at, updated_at
                         FROM categories ORDER BY sort_order ASC, name ASC",
                    )
                    .fetch_all(pool)
                    .await?
                } else {
                    sqlx::query_as::<_, Category>(
                        "SELECT id, name, description, sort_order, is_active, created_at, updated_at
                         FROM categories WHERE is_active = TRUE ORDER BY sort_order ASC, name ASC",
                    )
                    .fetch_all(pool)
                    .await?
                }
            }
        };
        Ok(rows)
    }

    pub async fn get_category_by_id(&self, id: &str) -> AppResult<Category> {
        let row = match self {
            Self::Sqlite(pool) => {
                sqlx::query_as::<_, Category>(
                    "SELECT id, name, description, sort_order, is_active, created_at, updated_at
                     FROM categories WHERE id = ?",
                )
                .bind(id)
                .fetch_optional(pool)
                .await?
            }
            Self::Postgres(pool) => {
                sqlx::query_as::<_, Category>(
                    "SELECT id, name, description, sort_order, is_active, created_at, updated_at
                     FROM categories WHERE id = $1",
                )
                .bind(id)
                .fetch_optional(pool)
                .await?
            }
        };
        row.ok_or(AppError::NotFound)
    }

    pub async fn create_category(&self, req: CreateCategoryRequest) -> AppResult<Category> {
        let name = req.name.trim().to_string();
        if name.is_empty() {
            return Err(AppError::BadRequest(
                "Tên danh mục không được để trống.".to_string(),
            ));
        }
        let now = Utc::now();
        let cat = Category {
            id: Uuid::new_v4().to_string(),
            name,
            description: req.description.trim().to_string(),
            sort_order: req.sort_order,
            is_active: req.is_active,
            created_at: now,
            updated_at: now,
        };
        match self {
            Self::Sqlite(pool) => {
                sqlx::query(
                    "INSERT INTO categories (id, name, description, sort_order, is_active, created_at, updated_at)
                     VALUES (?, ?, ?, ?, ?, ?, ?)",
                )
                .bind(&cat.id)
                .bind(&cat.name)
                .bind(&cat.description)
                .bind(cat.sort_order)
                .bind(cat.is_active)
                .bind(cat.created_at)
                .bind(cat.updated_at)
                .execute(pool)
                .await?;
            }
            Self::Postgres(pool) => {
                sqlx::query(
                    "INSERT INTO categories (id, name, description, sort_order, is_active, created_at, updated_at)
                     VALUES ($1, $2, $3, $4, $5, $6, $7)",
                )
                .bind(&cat.id)
                .bind(&cat.name)
                .bind(&cat.description)
                .bind(cat.sort_order)
                .bind(cat.is_active)
                .bind(cat.created_at)
                .bind(cat.updated_at)
                .execute(pool)
                .await?;
            }
        }
        Ok(cat)
    }

    pub async fn update_category(
        &self,
        id: &str,
        req: UpdateCategoryRequest,
    ) -> AppResult<Category> {
        let mut cat = self.get_category_by_id(id).await?;
        if let Some(name) = req.name {
            let trimmed = name.trim().to_string();
            if trimmed.is_empty() {
                return Err(AppError::BadRequest(
                    "Tên danh mục không được để trống.".to_string(),
                ));
            }
            cat.name = trimmed;
        }
        if let Some(desc) = req.description {
            cat.description = desc.trim().to_string();
        }
        if let Some(sort_order) = req.sort_order {
            cat.sort_order = sort_order;
        }
        if let Some(is_active) = req.is_active {
            cat.is_active = is_active;
        }
        cat.updated_at = Utc::now();

        match self {
            Self::Sqlite(pool) => {
                sqlx::query(
                    "UPDATE categories SET name = ?, description = ?, sort_order = ?, is_active = ?, updated_at = ?
                     WHERE id = ?",
                )
                .bind(&cat.name)
                .bind(&cat.description)
                .bind(cat.sort_order)
                .bind(cat.is_active)
                .bind(cat.updated_at)
                .bind(&cat.id)
                .execute(pool)
                .await?;
            }
            Self::Postgres(pool) => {
                sqlx::query(
                    "UPDATE categories SET name = $1, description = $2, sort_order = $3, is_active = $4, updated_at = $5
                     WHERE id = $6",
                )
                .bind(&cat.name)
                .bind(&cat.description)
                .bind(cat.sort_order)
                .bind(cat.is_active)
                .bind(cat.updated_at)
                .bind(&cat.id)
                .execute(pool)
                .await?;
            }
        }
        Ok(cat)
    }

    pub async fn delete_category(&self, id: &str) -> AppResult<()> {
        let _ = self.get_category_by_id(id).await?;
        let used: i64 = match self {
            Self::Sqlite(pool) => {
                sqlx::query_scalar(
                    "SELECT CAST(COUNT(*) AS BIGINT) FROM products WHERE category_id = ?",
                )
                .bind(id)
                .fetch_one(pool)
                .await?
            }
            Self::Postgres(pool) => {
                sqlx::query_scalar(
                    "SELECT CAST(COUNT(*) AS BIGINT) FROM products WHERE category_id = $1",
                )
                .bind(id)
                .fetch_one(pool)
                .await?
            }
        };
        if used > 0 {
            return Err(AppError::Conflict(format!(
                "Không thể xóa danh mục vì vẫn còn {} món thuộc danh mục này.",
                used
            )));
        }
        match self {
            Self::Sqlite(pool) => {
                sqlx::query("DELETE FROM categories WHERE id = ?")
                    .bind(id)
                    .execute(pool)
                    .await?;
            }
            Self::Postgres(pool) => {
                sqlx::query("DELETE FROM categories WHERE id = $1")
                    .bind(id)
                    .execute(pool)
                    .await?;
            }
        }
        Ok(())
    }

    // ------------------------------------------------------------------
    // Modifier groups & options
    // ------------------------------------------------------------------
    pub async fn list_modifier_groups(&self) -> AppResult<Vec<ModifierGroupDetail>> {
        let (groups, options) = match self {
            Self::Sqlite(pool) => {
                let g = sqlx::query_as::<_, ModifierGroupRow>(
                    "SELECT id, name, selection_type, is_required, sort_order
                     FROM modifier_groups ORDER BY sort_order ASC, name ASC",
                )
                .fetch_all(pool)
                .await?;
                let o = sqlx::query_as::<_, ModifierOption>(
                    "SELECT id, group_id, name, price_adjustment, is_available, sort_order
                     FROM modifier_options ORDER BY sort_order ASC, name ASC",
                )
                .fetch_all(pool)
                .await?;
                (g, o)
            }
            Self::Postgres(pool) => {
                let g = sqlx::query_as::<_, ModifierGroupRow>(
                    "SELECT id, name, selection_type, is_required, sort_order
                     FROM modifier_groups ORDER BY sort_order ASC, name ASC",
                )
                .fetch_all(pool)
                .await?;
                let o = sqlx::query_as::<_, ModifierOption>(
                    "SELECT id, group_id, name, price_adjustment, is_available, sort_order
                     FROM modifier_options ORDER BY sort_order ASC, name ASC",
                )
                .fetch_all(pool)
                .await?;
                (g, o)
            }
        };

        let mut opt_map: HashMap<String, Vec<ModifierOption>> = HashMap::new();
        for opt in options {
            opt_map.entry(opt.group_id.clone()).or_default().push(opt);
        }

        Ok(groups
            .into_iter()
            .map(|g| ModifierGroupDetail {
                options: opt_map.remove(&g.id).unwrap_or_default(),
                id: g.id,
                name: g.name,
                selection_type: g.selection_type,
                is_required: g.is_required,
                sort_order: g.sort_order,
            })
            .collect())
    }

    pub async fn get_modifier_group_by_id(&self, id: &str) -> AppResult<ModifierGroupDetail> {
        let (group, options) = match self {
            Self::Sqlite(pool) => {
                let g = sqlx::query_as::<_, ModifierGroupRow>(
                    "SELECT id, name, selection_type, is_required, sort_order
                     FROM modifier_groups WHERE id = ?",
                )
                .bind(id)
                .fetch_optional(pool)
                .await?
                .ok_or(AppError::NotFound)?;
                let o = sqlx::query_as::<_, ModifierOption>(
                    "SELECT id, group_id, name, price_adjustment, is_available, sort_order
                     FROM modifier_options WHERE group_id = ? ORDER BY sort_order ASC, name ASC",
                )
                .bind(id)
                .fetch_all(pool)
                .await?;
                (g, o)
            }
            Self::Postgres(pool) => {
                let g = sqlx::query_as::<_, ModifierGroupRow>(
                    "SELECT id, name, selection_type, is_required, sort_order
                     FROM modifier_groups WHERE id = $1",
                )
                .bind(id)
                .fetch_optional(pool)
                .await?
                .ok_or(AppError::NotFound)?;
                let o = sqlx::query_as::<_, ModifierOption>(
                    "SELECT id, group_id, name, price_adjustment, is_available, sort_order
                     FROM modifier_options WHERE group_id = $1 ORDER BY sort_order ASC, name ASC",
                )
                .bind(id)
                .fetch_all(pool)
                .await?;
                (g, o)
            }
        };
        Ok(ModifierGroupDetail {
            id: group.id,
            name: group.name,
            selection_type: group.selection_type,
            is_required: group.is_required,
            sort_order: group.sort_order,
            options,
        })
    }

    pub async fn create_modifier_group(
        &self,
        req: CreateModifierGroupRequest,
    ) -> AppResult<ModifierGroupDetail> {
        let name = req.name.trim().to_string();
        if name.is_empty() {
            return Err(AppError::BadRequest(
                "Tên nhóm tùy chọn không được để trống.".to_string(),
            ));
        }
        let selection_type = validate_selection_type(&req.selection_type)?;
        let prepared_options = validate_modifier_options(&req.options)?;
        let group_id = Uuid::new_v4().to_string();

        match self {
            Self::Sqlite(pool) => {
                let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
                sqlx::query(
                    "INSERT INTO modifier_groups (id, name, selection_type, is_required, sort_order)
                     VALUES (?, ?, ?, ?, ?)",
                )
                .bind(&group_id)
                .bind(&name)
                .bind(&selection_type)
                .bind(req.is_required)
                .bind(req.sort_order)
                .execute(&mut *tx)
                .await?;

                for opt in &prepared_options {
                    sqlx::query(
                        "INSERT INTO modifier_options (id, group_id, name, price_adjustment, is_available, sort_order)
                         VALUES (?, ?, ?, ?, ?, ?)",
                    )
                    .bind(Uuid::new_v4().to_string())
                    .bind(&group_id)
                    .bind(&opt.name)
                    .bind(opt.price_adjustment)
                    .bind(opt.is_available)
                    .bind(opt.sort_order)
                    .execute(&mut *tx)
                    .await?;
                }
                tx.commit().await?;
            }
            Self::Postgres(pool) => {
                let mut tx = pool.begin().await?;
                sqlx::query(
                    "INSERT INTO modifier_groups (id, name, selection_type, is_required, sort_order)
                     VALUES ($1, $2, $3, $4, $5)",
                )
                .bind(&group_id)
                .bind(&name)
                .bind(&selection_type)
                .bind(req.is_required)
                .bind(req.sort_order)
                .execute(&mut *tx)
                .await?;

                for opt in &prepared_options {
                    sqlx::query(
                        "INSERT INTO modifier_options (id, group_id, name, price_adjustment, is_available, sort_order)
                         VALUES ($1, $2, $3, $4, $5, $6)",
                    )
                    .bind(Uuid::new_v4().to_string())
                    .bind(&group_id)
                    .bind(&opt.name)
                    .bind(opt.price_adjustment)
                    .bind(opt.is_available)
                    .bind(opt.sort_order)
                    .execute(&mut *tx)
                    .await?;
                }
                tx.commit().await?;
            }
        }

        self.get_modifier_group_by_id(&group_id).await
    }

    pub async fn update_modifier_group(
        &self,
        id: &str,
        req: UpdateModifierGroupRequest,
    ) -> AppResult<ModifierGroupDetail> {
        let existing = self.get_modifier_group_by_id(id).await?;
        let name = match req.name {
            Some(n) => {
                let trimmed = n.trim().to_string();
                if trimmed.is_empty() {
                    return Err(AppError::BadRequest(
                        "Tên nhóm tùy chọn không được để trống.".to_string(),
                    ));
                }
                trimmed
            }
            None => existing.name,
        };
        let selection_type = match req.selection_type {
            Some(st) => validate_selection_type(&st)?,
            None => existing.selection_type,
        };
        let is_required = req.is_required.unwrap_or(existing.is_required);
        let sort_order = req.sort_order.unwrap_or(existing.sort_order);
        let next_options = match req.options {
            Some(opts) => Some(validate_modifier_options(&opts)?),
            None => None,
        };

        match self {
            Self::Sqlite(pool) => {
                let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
                sqlx::query(
                    "UPDATE modifier_groups SET name = ?, selection_type = ?, is_required = ?, sort_order = ?
                     WHERE id = ?",
                )
                .bind(&name)
                .bind(&selection_type)
                .bind(is_required)
                .bind(sort_order)
                .bind(id)
                .execute(&mut *tx)
                .await?;

                if let Some(opts) = next_options {
                    let keep_ids: Vec<String> = opts
                        .iter()
                        .filter_map(|o| o.id.clone().filter(|s| !s.trim().is_empty()))
                        .collect();
                    let existing_ids: Vec<String> =
                        existing.options.iter().map(|o| o.id.clone()).collect();
                    for old_id in existing_ids {
                        if !keep_ids.contains(&old_id) {
                            sqlx::query("DELETE FROM modifier_options WHERE id = ? AND group_id = ?")
                                .bind(&old_id)
                                .bind(id)
                                .execute(&mut *tx)
                                .await?;
                        }
                    }
                    for opt in opts {
                        if let Some(opt_id) = opt.id.filter(|s| !s.trim().is_empty()) {
                            let res = sqlx::query(
                                "UPDATE modifier_options SET name = ?, price_adjustment = ?, is_available = ?, sort_order = ?
                                 WHERE id = ? AND group_id = ?",
                            )
                            .bind(&opt.name)
                            .bind(opt.price_adjustment)
                            .bind(opt.is_available)
                            .bind(opt.sort_order)
                            .bind(&opt_id)
                            .bind(id)
                            .execute(&mut *tx)
                            .await?;
                            if res.rows_affected() == 0 {
                                sqlx::query(
                                    "INSERT INTO modifier_options (id, group_id, name, price_adjustment, is_available, sort_order)
                                     VALUES (?, ?, ?, ?, ?, ?)",
                                )
                                .bind(Uuid::new_v4().to_string())
                                .bind(id)
                                .bind(&opt.name)
                                .bind(opt.price_adjustment)
                                .bind(opt.is_available)
                                .bind(opt.sort_order)
                                .execute(&mut *tx)
                                .await?;
                            }
                        } else {
                            sqlx::query(
                                "INSERT INTO modifier_options (id, group_id, name, price_adjustment, is_available, sort_order)
                                 VALUES (?, ?, ?, ?, ?, ?)",
                            )
                            .bind(Uuid::new_v4().to_string())
                            .bind(id)
                            .bind(&opt.name)
                            .bind(opt.price_adjustment)
                            .bind(opt.is_available)
                            .bind(opt.sort_order)
                            .execute(&mut *tx)
                            .await?;
                        }
                    }
                }
                tx.commit().await?;
            }
            Self::Postgres(pool) => {
                let mut tx = pool.begin().await?;
                sqlx::query(
                    "UPDATE modifier_groups SET name = $1, selection_type = $2, is_required = $3, sort_order = $4
                     WHERE id = $5",
                )
                .bind(&name)
                .bind(&selection_type)
                .bind(is_required)
                .bind(sort_order)
                .bind(id)
                .execute(&mut *tx)
                .await?;

                if let Some(opts) = next_options {
                    let keep_ids: Vec<String> = opts
                        .iter()
                        .filter_map(|o| o.id.clone().filter(|s| !s.trim().is_empty()))
                        .collect();
                    let existing_ids: Vec<String> =
                        existing.options.iter().map(|o| o.id.clone()).collect();
                    for old_id in existing_ids {
                        if !keep_ids.contains(&old_id) {
                            sqlx::query("DELETE FROM modifier_options WHERE id = $1 AND group_id = $2")
                                .bind(&old_id)
                                .bind(id)
                                .execute(&mut *tx)
                                .await?;
                        }
                    }
                    for opt in opts {
                        if let Some(opt_id) = opt.id.filter(|s| !s.trim().is_empty()) {
                            let res = sqlx::query(
                                "UPDATE modifier_options SET name = $1, price_adjustment = $2, is_available = $3, sort_order = $4
                                 WHERE id = $5 AND group_id = $6",
                            )
                            .bind(&opt.name)
                            .bind(opt.price_adjustment)
                            .bind(opt.is_available)
                            .bind(opt.sort_order)
                            .bind(&opt_id)
                            .bind(id)
                            .execute(&mut *tx)
                            .await?;
                            if res.rows_affected() == 0 {
                                sqlx::query(
                                    "INSERT INTO modifier_options (id, group_id, name, price_adjustment, is_available, sort_order)
                                     VALUES ($1, $2, $3, $4, $5, $6)",
                                )
                                .bind(Uuid::new_v4().to_string())
                                .bind(id)
                                .bind(&opt.name)
                                .bind(opt.price_adjustment)
                                .bind(opt.is_available)
                                .bind(opt.sort_order)
                                .execute(&mut *tx)
                                .await?;
                            }
                        } else {
                            sqlx::query(
                                "INSERT INTO modifier_options (id, group_id, name, price_adjustment, is_available, sort_order)
                                 VALUES ($1, $2, $3, $4, $5, $6)",
                            )
                            .bind(Uuid::new_v4().to_string())
                            .bind(id)
                            .bind(&opt.name)
                            .bind(opt.price_adjustment)
                            .bind(opt.is_available)
                            .bind(opt.sort_order)
                            .execute(&mut *tx)
                            .await?;
                        }
                    }
                }
                tx.commit().await?;
            }
        }

        self.get_modifier_group_by_id(id).await
    }

    pub async fn delete_modifier_group(&self, id: &str) -> AppResult<()> {
        let _ = self.get_modifier_group_by_id(id).await?;
        match self {
            Self::Sqlite(pool) => {
                sqlx::query("DELETE FROM modifier_groups WHERE id = ?")
                    .bind(id)
                    .execute(pool)
                    .await?;
            }
            Self::Postgres(pool) => {
                sqlx::query("DELETE FROM modifier_groups WHERE id = $1")
                    .bind(id)
                    .execute(pool)
                    .await?;
            }
        }
        Ok(())
    }

    // ------------------------------------------------------------------
    // Products
    // ------------------------------------------------------------------
    pub async fn list_products(&self, query: &ListProductsQuery) -> AppResult<Vec<ProductDetail>> {
        let categories = self.list_categories(true).await?;
        let cat_map: HashMap<String, String> =
            categories.into_iter().map(|c| (c.id, c.name)).collect();

        let status_filter = match query.status.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(s) => Some(validate_product_status(s)?),
            None => None,
        };

        let (rows, variants, links) = match self {
            Self::Sqlite(pool) => {
                let mut qb: QueryBuilder<Sqlite> = QueryBuilder::new(
                    "SELECT id, category_id, sku, name, description, image_url, base_price, status, sort_order, created_at, updated_at
                     FROM products WHERE 1=1",
                );
                if let Some(cat_id) = query.category_id.as_deref().filter(|s| !s.trim().is_empty()) {
                    qb.push(" AND category_id = ").push_bind(cat_id.trim());
                }
                if let Some(ref st) = status_filter {
                    qb.push(" AND status = ").push_bind(st.as_str());
                }
                qb.push(" ORDER BY sort_order ASC, name ASC");
                let mut products = qb.build_query_as::<ProductRow>().fetch_all(pool).await?;

                if let Some(needle) = query
                    .search
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_lowercase)
                {
                    // Unicode Vietnamese case-insensitive search in Rust for SQLite
                    products.retain(|p| {
                        p.name.to_lowercase().contains(&needle)
                            || p.sku.to_lowercase().contains(&needle)
                            || p.description.to_lowercase().contains(&needle)
                    });
                }

                let v = sqlx::query_as::<_, ProductVariant>(
                    "SELECT id, product_id, name, price_adjustment, is_default, sort_order
                     FROM product_variants ORDER BY sort_order ASC, name ASC",
                )
                .fetch_all(pool)
                .await?;
                let l = sqlx::query_as::<_, ProductModifierGroupLink>(
                    "SELECT product_id, group_id, sort_order
                     FROM product_modifier_groups ORDER BY sort_order ASC",
                )
                .fetch_all(pool)
                .await?;
                (products, v, l)
            }
            Self::Postgres(pool) => {
                let mut qb: QueryBuilder<Postgres> = QueryBuilder::new(
                    "SELECT id, category_id, sku, name, description, image_url, base_price, status, sort_order, created_at, updated_at
                     FROM products WHERE 1=1",
                );
                if let Some(cat_id) = query.category_id.as_deref().filter(|s| !s.trim().is_empty()) {
                    qb.push(" AND category_id = ").push_bind(cat_id.trim());
                }
                if let Some(ref st) = status_filter {
                    qb.push(" AND status = ").push_bind(st.as_str());
                }
                if let Some(search) = query.search.as_deref().filter(|s| !s.trim().is_empty()) {
                    let pattern = format!("%{}%", search.trim());
                    qb.push(" AND (name ILIKE ")
                        .push_bind(pattern.clone())
                        .push(" OR sku ILIKE ")
                        .push_bind(pattern.clone())
                        .push(" OR description ILIKE ")
                        .push_bind(pattern)
                        .push(")");
                }
                qb.push(" ORDER BY sort_order ASC, name ASC");
                let products = qb.build_query_as::<ProductRow>().fetch_all(pool).await?;

                let v = sqlx::query_as::<_, ProductVariant>(
                    "SELECT id, product_id, name, price_adjustment, is_default, sort_order
                     FROM product_variants ORDER BY sort_order ASC, name ASC",
                )
                .fetch_all(pool)
                .await?;
                let l = sqlx::query_as::<_, ProductModifierGroupLink>(
                    "SELECT product_id, group_id, sort_order
                     FROM product_modifier_groups ORDER BY sort_order ASC",
                )
                .fetch_all(pool)
                .await?;
                (products, v, l)
            }
        };

        let mut variant_map: HashMap<String, Vec<ProductVariant>> = HashMap::new();
        for var in variants {
            variant_map.entry(var.product_id.clone()).or_default().push(var);
        }
        let mut link_map: HashMap<String, Vec<String>> = HashMap::new();
        for link in links {
            link_map
                .entry(link.product_id)
                .or_default()
                .push(link.group_id);
        }

        Ok(rows
            .into_iter()
            .map(|p| {
                let category_name = cat_map.get(&p.category_id).cloned().unwrap_or_default();
                let variants = variant_map.remove(&p.id).unwrap_or_default();
                let modifier_group_ids = link_map.remove(&p.id).unwrap_or_default();
                ProductDetail {
                    id: p.id,
                    category_id: p.category_id,
                    category_name,
                    sku: p.sku,
                    name: p.name,
                    description: p.description,
                    image_url: p.image_url,
                    base_price: p.base_price,
                    status: p.status,
                    sort_order: p.sort_order,
                    variants,
                    modifier_group_ids,
                    created_at: p.created_at,
                    updated_at: p.updated_at,
                }
            })
            .collect())
    }

    pub async fn get_product_by_id(&self, id: &str) -> AppResult<ProductDetail> {
        let (p, variants, links) = match self {
            Self::Sqlite(pool) => {
                let p = sqlx::query_as::<_, ProductRow>(
                    "SELECT id, category_id, sku, name, description, image_url, base_price, status, sort_order, created_at, updated_at
                     FROM products WHERE id = ?",
                )
                .bind(id)
                .fetch_optional(pool)
                .await?
                .ok_or(AppError::NotFound)?;
                let v = sqlx::query_as::<_, ProductVariant>(
                    "SELECT id, product_id, name, price_adjustment, is_default, sort_order
                     FROM product_variants WHERE product_id = ? ORDER BY sort_order ASC, name ASC",
                )
                .bind(id)
                .fetch_all(pool)
                .await?;
                let l = sqlx::query_as::<_, ProductModifierGroupLink>(
                    "SELECT product_id, group_id, sort_order
                     FROM product_modifier_groups WHERE product_id = ? ORDER BY sort_order ASC",
                )
                .bind(id)
                .fetch_all(pool)
                .await?;
                (p, v, l)
            }
            Self::Postgres(pool) => {
                let p = sqlx::query_as::<_, ProductRow>(
                    "SELECT id, category_id, sku, name, description, image_url, base_price, status, sort_order, created_at, updated_at
                     FROM products WHERE id = $1",
                )
                .bind(id)
                .fetch_optional(pool)
                .await?
                .ok_or(AppError::NotFound)?;
                let v = sqlx::query_as::<_, ProductVariant>(
                    "SELECT id, product_id, name, price_adjustment, is_default, sort_order
                     FROM product_variants WHERE product_id = $1 ORDER BY sort_order ASC, name ASC",
                )
                .bind(id)
                .fetch_all(pool)
                .await?;
                let l = sqlx::query_as::<_, ProductModifierGroupLink>(
                    "SELECT product_id, group_id, sort_order
                     FROM product_modifier_groups WHERE product_id = $1 ORDER BY sort_order ASC",
                )
                .bind(id)
                .fetch_all(pool)
                .await?;
                (p, v, l)
            }
        };
        let category_name = self
            .get_category_by_id(&p.category_id)
            .await
            .map(|c| c.name)
            .unwrap_or_default();
        Ok(ProductDetail {
            id: p.id,
            category_id: p.category_id,
            category_name,
            sku: p.sku,
            name: p.name,
            description: p.description,
            image_url: p.image_url,
            base_price: p.base_price,
            status: p.status,
            sort_order: p.sort_order,
            variants,
            modifier_group_ids: links.into_iter().map(|l| l.group_id).collect(),
            created_at: p.created_at,
            updated_at: p.updated_at,
        })
    }

    pub async fn count_active_products(&self) -> AppResult<i64> {
        let count: i64 = match self {
            Self::Sqlite(pool) => sqlx::query_scalar(
                "SELECT CAST(COUNT(*) AS BIGINT) FROM products WHERE status = 'available'",
            )
            .fetch_one(pool)
            .await?,
            Self::Postgres(pool) => sqlx::query_scalar(
                "SELECT CAST(COUNT(*) AS BIGINT) FROM products WHERE status = 'available'",
            )
            .fetch_one(pool)
            .await?,
        };
        Ok(count)
    }

    async fn ensure_sku_unique(&self, sku: &str, exclude_id: Option<&str>) -> AppResult<()> {
        let normalized = sku.trim().to_uppercase();
        let existing: Option<String> = match self {
            Self::Sqlite(pool) => {
                sqlx::query_scalar("SELECT id FROM products WHERE UPPER(sku) = ?")
                    .bind(&normalized)
                    .fetch_optional(pool)
                    .await?
            }
            Self::Postgres(pool) => {
                sqlx::query_scalar("SELECT id FROM products WHERE UPPER(sku) = $1")
                    .bind(&normalized)
                    .fetch_optional(pool)
                    .await?
            }
        };
        if let Some(id) = existing {
            if exclude_id != Some(id.as_str()) {
                return Err(AppError::Conflict(format!(
                    "Mã SKU '{}' đã tồn tại trên hệ thống.",
                    normalized
                )));
            }
        }
        Ok(())
    }

    pub async fn create_product(&self, req: CreateProductRequest) -> AppResult<ProductDetail> {
        let name = req.name.trim().to_string();
        let sku = req.sku.trim().to_uppercase();
        if name.is_empty() {
            return Err(AppError::BadRequest(
                "Tên món không được để trống.".to_string(),
            ));
        }
        if sku.is_empty() {
            return Err(AppError::BadRequest(
                "Mã SKU không được để trống.".to_string(),
            ));
        }
        if req.base_price < 0 {
            return Err(AppError::BadRequest(
                "Giá cơ bản của món không được âm.".to_string(),
            ));
        }
        let status = validate_product_status(&req.status)?;
        let _ = self.get_category_by_id(&req.category_id).await.map_err(|_| {
            AppError::BadRequest("Danh mục sản phẩm không tồn tại.".to_string())
        })?;
        self.ensure_sku_unique(&sku, None).await?;
        let variants = validate_variants(&req.variants, req.base_price)?;
        let mod_group_ids = dedupe_ids(&req.modifier_group_ids);
        self.ensure_modifier_groups_exist(&mod_group_ids).await?;

        let now = Utc::now();
        let product_id = Uuid::new_v4().to_string();

        match self {
            Self::Sqlite(pool) => {
                let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
                sqlx::query(
                    "INSERT INTO products (id, category_id, sku, name, description, image_url, base_price, status, sort_order, created_at, updated_at)
                     VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                )
                .bind(&product_id)
                .bind(&req.category_id)
                .bind(&sku)
                .bind(&name)
                .bind(req.description.trim())
                .bind(req.image_url.trim())
                .bind(req.base_price)
                .bind(&status)
                .bind(req.sort_order)
                .bind(now)
                .bind(now)
                .execute(&mut *tx)
                .await?;

                for v in &variants {
                    sqlx::query(
                        "INSERT INTO product_variants (id, product_id, name, price_adjustment, is_default, sort_order)
                         VALUES (?, ?, ?, ?, ?, ?)",
                    )
                    .bind(Uuid::new_v4().to_string())
                    .bind(&product_id)
                    .bind(&v.name)
                    .bind(v.price_adjustment)
                    .bind(v.is_default)
                    .bind(v.sort_order)
                    .execute(&mut *tx)
                    .await?;
                }
                for (idx, gid) in mod_group_ids.iter().enumerate() {
                    sqlx::query(
                        "INSERT INTO product_modifier_groups (product_id, group_id, sort_order)
                         VALUES (?, ?, ?)",
                    )
                    .bind(&product_id)
                    .bind(gid)
                    .bind(idx as i32)
                    .execute(&mut *tx)
                    .await?;
                }
                tx.commit().await?;
            }
            Self::Postgres(pool) => {
                let mut tx = pool.begin().await?;
                sqlx::query(
                    "INSERT INTO products (id, category_id, sku, name, description, image_url, base_price, status, sort_order, created_at, updated_at)
                     VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
                )
                .bind(&product_id)
                .bind(&req.category_id)
                .bind(&sku)
                .bind(&name)
                .bind(req.description.trim())
                .bind(req.image_url.trim())
                .bind(req.base_price)
                .bind(&status)
                .bind(req.sort_order)
                .bind(now)
                .bind(now)
                .execute(&mut *tx)
                .await?;

                for v in &variants {
                    sqlx::query(
                        "INSERT INTO product_variants (id, product_id, name, price_adjustment, is_default, sort_order)
                         VALUES ($1, $2, $3, $4, $5, $6)",
                    )
                    .bind(Uuid::new_v4().to_string())
                    .bind(&product_id)
                    .bind(&v.name)
                    .bind(v.price_adjustment)
                    .bind(v.is_default)
                    .bind(v.sort_order)
                    .execute(&mut *tx)
                    .await?;
                }
                for (idx, gid) in mod_group_ids.iter().enumerate() {
                    sqlx::query(
                        "INSERT INTO product_modifier_groups (product_id, group_id, sort_order)
                         VALUES ($1, $2, $3)",
                    )
                    .bind(&product_id)
                    .bind(gid)
                    .bind(idx as i32)
                    .execute(&mut *tx)
                    .await?;
                }
                tx.commit().await?;
            }
        }

        self.get_product_by_id(&product_id).await
    }

    pub async fn update_product(
        &self,
        id: &str,
        req: UpdateProductRequest,
    ) -> AppResult<ProductDetail> {
        let existing = self.get_product_by_id(id).await?;
        let category_id = match req.category_id {
            Some(cid) => {
                let _ = self.get_category_by_id(&cid).await.map_err(|_| {
                    AppError::BadRequest("Danh mục sản phẩm không tồn tại.".to_string())
                })?;
                cid
            }
            None => existing.category_id,
        };
        let sku = match req.sku {
            Some(s) => {
                let upper = s.trim().to_uppercase();
                if upper.is_empty() {
                    return Err(AppError::BadRequest(
                        "Mã SKU không được để trống.".to_string(),
                    ));
                }
                self.ensure_sku_unique(&upper, Some(id)).await?;
                upper
            }
            None => existing.sku,
        };
        let name = match req.name {
            Some(n) => {
                let trimmed = n.trim().to_string();
                if trimmed.is_empty() {
                    return Err(AppError::BadRequest(
                        "Tên món không được để trống.".to_string(),
                    ));
                }
                trimmed
            }
            None => existing.name,
        };
        let description = req
            .description
            .map(|d| d.trim().to_string())
            .unwrap_or(existing.description);
        let image_url = req
            .image_url
            .map(|u| u.trim().to_string())
            .unwrap_or(existing.image_url);
        let base_price = req.base_price.unwrap_or(existing.base_price);
        if base_price < 0 {
            return Err(AppError::BadRequest(
                "Giá cơ bản của món không được âm.".to_string(),
            ));
        }
        let status = match req.status {
            Some(s) => validate_product_status(&s)?,
            None => existing.status,
        };
        let sort_order = req.sort_order.unwrap_or(existing.sort_order);

        let next_variants = match req.variants {
            Some(vs) => Some(validate_variants(&vs, base_price)?),
            None => None,
        };
        let next_mod_groups = match req.modifier_group_ids {
            Some(ids) => {
                let deduped = dedupe_ids(&ids);
                self.ensure_modifier_groups_exist(&deduped).await?;
                Some(deduped)
            }
            None => None,
        };

        let now = Utc::now();
        match self {
            Self::Sqlite(pool) => {
                let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
                sqlx::query(
                    "UPDATE products
                     SET category_id = ?, sku = ?, name = ?, description = ?, image_url = ?, base_price = ?, status = ?, sort_order = ?, updated_at = ?
                     WHERE id = ?",
                )
                .bind(&category_id)
                .bind(&sku)
                .bind(&name)
                .bind(&description)
                .bind(&image_url)
                .bind(base_price)
                .bind(&status)
                .bind(sort_order)
                .bind(now)
                .bind(id)
                .execute(&mut *tx)
                .await?;

                if let Some(vars) = next_variants {
                    let keep_ids: Vec<String> = vars
                        .iter()
                        .filter_map(|v| v.id.clone().filter(|s| !s.trim().is_empty()))
                        .collect();
                    for old in &existing.variants {
                        if !keep_ids.contains(&old.id) {
                            sqlx::query("DELETE FROM product_variants WHERE id = ? AND product_id = ?")
                                .bind(&old.id)
                                .bind(id)
                                .execute(&mut *tx)
                                .await?;
                        }
                    }
                    for v in vars {
                        if let Some(vid) = v.id.filter(|s| !s.trim().is_empty()) {
                            let res = sqlx::query(
                                "UPDATE product_variants SET name = ?, price_adjustment = ?, is_default = ?, sort_order = ?
                                 WHERE id = ? AND product_id = ?",
                            )
                            .bind(&v.name)
                            .bind(v.price_adjustment)
                            .bind(v.is_default)
                            .bind(v.sort_order)
                            .bind(&vid)
                            .bind(id)
                            .execute(&mut *tx)
                            .await?;
                            if res.rows_affected() == 0 {
                                sqlx::query(
                                    "INSERT INTO product_variants (id, product_id, name, price_adjustment, is_default, sort_order)
                                     VALUES (?, ?, ?, ?, ?, ?)",
                                )
                                .bind(Uuid::new_v4().to_string())
                                .bind(id)
                                .bind(&v.name)
                                .bind(v.price_adjustment)
                                .bind(v.is_default)
                                .bind(v.sort_order)
                                .execute(&mut *tx)
                                .await?;
                            }
                        } else {
                            sqlx::query(
                                "INSERT INTO product_variants (id, product_id, name, price_adjustment, is_default, sort_order)
                                 VALUES (?, ?, ?, ?, ?, ?)",
                            )
                            .bind(Uuid::new_v4().to_string())
                            .bind(id)
                            .bind(&v.name)
                            .bind(v.price_adjustment)
                            .bind(v.is_default)
                            .bind(v.sort_order)
                            .execute(&mut *tx)
                            .await?;
                        }
                    }
                }

                if let Some(gids) = next_mod_groups {
                    sqlx::query("DELETE FROM product_modifier_groups WHERE product_id = ?")
                        .bind(id)
                        .execute(&mut *tx)
                        .await?;
                    for (idx, gid) in gids.iter().enumerate() {
                        sqlx::query(
                            "INSERT INTO product_modifier_groups (product_id, group_id, sort_order)
                             VALUES (?, ?, ?)",
                        )
                        .bind(id)
                        .bind(gid)
                        .bind(idx as i32)
                        .execute(&mut *tx)
                        .await?;
                    }
                }
                tx.commit().await?;
            }
            Self::Postgres(pool) => {
                let mut tx = pool.begin().await?;
                sqlx::query(
                    "UPDATE products
                     SET category_id = $1, sku = $2, name = $3, description = $4, image_url = $5, base_price = $6, status = $7, sort_order = $8, updated_at = $9
                     WHERE id = $10",
                )
                .bind(&category_id)
                .bind(&sku)
                .bind(&name)
                .bind(&description)
                .bind(&image_url)
                .bind(base_price)
                .bind(&status)
                .bind(sort_order)
                .bind(now)
                .bind(id)
                .execute(&mut *tx)
                .await?;

                if let Some(vars) = next_variants {
                    let keep_ids: Vec<String> = vars
                        .iter()
                        .filter_map(|v| v.id.clone().filter(|s| !s.trim().is_empty()))
                        .collect();
                    for old in &existing.variants {
                        if !keep_ids.contains(&old.id) {
                            sqlx::query("DELETE FROM product_variants WHERE id = $1 AND product_id = $2")
                                .bind(&old.id)
                                .bind(id)
                                .execute(&mut *tx)
                                .await?;
                        }
                    }
                    for v in vars {
                        if let Some(vid) = v.id.filter(|s| !s.trim().is_empty()) {
                            let res = sqlx::query(
                                "UPDATE product_variants SET name = $1, price_adjustment = $2, is_default = $3, sort_order = $4
                                 WHERE id = $5 AND product_id = $6",
                            )
                            .bind(&v.name)
                            .bind(v.price_adjustment)
                            .bind(v.is_default)
                            .bind(v.sort_order)
                            .bind(&vid)
                            .bind(id)
                            .execute(&mut *tx)
                            .await?;
                            if res.rows_affected() == 0 {
                                sqlx::query(
                                    "INSERT INTO product_variants (id, product_id, name, price_adjustment, is_default, sort_order)
                                     VALUES ($1, $2, $3, $4, $5, $6)",
                                )
                                .bind(Uuid::new_v4().to_string())
                                .bind(id)
                                .bind(&v.name)
                                .bind(v.price_adjustment)
                                .bind(v.is_default)
                                .bind(v.sort_order)
                                .execute(&mut *tx)
                                .await?;
                            }
                        } else {
                            sqlx::query(
                                "INSERT INTO product_variants (id, product_id, name, price_adjustment, is_default, sort_order)
                                 VALUES ($1, $2, $3, $4, $5, $6)",
                            )
                            .bind(Uuid::new_v4().to_string())
                            .bind(id)
                            .bind(&v.name)
                            .bind(v.price_adjustment)
                            .bind(v.is_default)
                            .bind(v.sort_order)
                            .execute(&mut *tx)
                            .await?;
                        }
                    }
                }

                if let Some(gids) = next_mod_groups {
                    sqlx::query("DELETE FROM product_modifier_groups WHERE product_id = $1")
                        .bind(id)
                        .execute(&mut *tx)
                        .await?;
                    for (idx, gid) in gids.iter().enumerate() {
                        sqlx::query(
                            "INSERT INTO product_modifier_groups (product_id, group_id, sort_order)
                             VALUES ($1, $2, $3)",
                        )
                        .bind(id)
                        .bind(gid)
                        .bind(idx as i32)
                        .execute(&mut *tx)
                        .await?;
                    }
                }
                tx.commit().await?;
            }
        }

        self.get_product_by_id(id).await
    }

    pub async fn update_product_status(&self, id: &str, status: &str) -> AppResult<ProductDetail> {
        let valid_status = validate_product_status(status)?;
        let _ = self.get_product_by_id(id).await?;
        let now = Utc::now();
        match self {
            Self::Sqlite(pool) => {
                sqlx::query("UPDATE products SET status = ?, updated_at = ? WHERE id = ?")
                    .bind(&valid_status)
                    .bind(now)
                    .bind(id)
                    .execute(pool)
                    .await?;
            }
            Self::Postgres(pool) => {
                sqlx::query("UPDATE products SET status = $1, updated_at = $2 WHERE id = $3")
                    .bind(&valid_status)
                    .bind(now)
                    .bind(id)
                    .execute(pool)
                    .await?;
            }
        }
        self.get_product_by_id(id).await
    }

    pub async fn get_pos_menu(&self) -> AppResult<PosMenuResponse> {
        let categories = self.list_categories(false).await?;
        let active_cat_ids: std::collections::HashSet<&str> =
            categories.iter().map(|c| c.id.as_str()).collect();
        let all_products = self.list_products(&ListProductsQuery::default()).await?;
        let products = all_products
            .into_iter()
            .filter(|p| p.status != "inactive" && active_cat_ids.contains(p.category_id.as_str()))
            .collect();
        let modifier_groups = self.list_modifier_groups().await?;
        Ok(PosMenuResponse {
            categories,
            products,
            modifier_groups,
        })
    }

    async fn ensure_modifier_groups_exist(&self, ids: &[String]) -> AppResult<()> {
        if ids.is_empty() {
            return Ok(());
        }
        let existing = self.list_modifier_groups().await?;
        let valid_ids: std::collections::HashSet<String> =
            existing.into_iter().map(|g| g.id).collect();
        for id in ids {
            if !valid_ids.contains(id) {
                return Err(AppError::BadRequest(format!(
                    "Nhóm tùy chọn '{}' không tồn tại.",
                    id
                )));
            }
        }
        Ok(())
    }
}

fn validate_modifier_options(inputs: &[ModifierOptionInput]) -> AppResult<Vec<ModifierOptionInput>> {
    let mut out = Vec::with_capacity(inputs.len());
    for (idx, item) in inputs.iter().enumerate() {
        let name = item.name.trim().to_string();
        if name.is_empty() {
            return Err(AppError::BadRequest(
                "Tên lựa chọn trong nhóm tùy chọn không được để trống.".to_string(),
            ));
        }
        out.push(ModifierOptionInput {
            id: item.id.clone(),
            name,
            price_adjustment: item.price_adjustment,
            is_available: item.is_available,
            sort_order: if item.sort_order == 0 {
                idx as i32
            } else {
                item.sort_order
            },
        });
    }
    Ok(out)
}

fn validate_variants(
    inputs: &[ProductVariantInput],
    base_price: i64,
) -> AppResult<Vec<ProductVariantInput>> {
    let mut out = Vec::with_capacity(inputs.len());
    let mut has_default = false;
    for (idx, v) in inputs.iter().enumerate() {
        let name = v.name.trim().to_string();
        if name.is_empty() {
            return Err(AppError::BadRequest(
                "Tên biến thể / Size không được để trống.".to_string(),
            ));
        }
        if base_price + v.price_adjustment < 0 {
            return Err(AppError::BadRequest(format!(
                "Giá sau điều chỉnh của biến thể '{}' không được âm.",
                name
            )));
        }
        if v.is_default {
            has_default = true;
        }
        out.push(ProductVariantInput {
            id: v.id.clone(),
            name,
            price_adjustment: v.price_adjustment,
            is_default: v.is_default,
            sort_order: if v.sort_order == 0 {
                idx as i32
            } else {
                v.sort_order
            },
        });
    }
    if !out.is_empty() && !has_default {
        out[0].is_default = true;
    }
    Ok(out)
}

fn dedupe_ids(ids: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for id in ids {
        let trimmed = id.trim();
        if !trimmed.is_empty() && !out.iter().any(|x| x == trimmed) {
            out.push(trimmed.to_string());
        }
    }
    out
}

fn mod_opt(name: &str, price_adjustment: i64, sort_order: i32) -> ModifierOptionInput {
    ModifierOptionInput {
        id: None,
        name: name.to_string(),
        price_adjustment,
        is_available: true,
        sort_order,
    }
}

fn variant(name: &str, price_adjustment: i64, is_default: bool, sort_order: i32) -> ProductVariantInput {
    ProductVariantInput {
        id: None,
        name: name.to_string(),
        price_adjustment,
        is_default,
        sort_order,
    }
}

#[allow(clippy::too_many_arguments)]
fn prod(
    category_id: &str,
    sku: &str,
    name: &str,
    description: &str,
    base_price: i64,
    sort_order: i32,
    variants: Vec<ProductVariantInput>,
    modifier_group_ids: Vec<String>,
) -> CreateProductRequest {
    CreateProductRequest {
        category_id: category_id.to_string(),
        sku: sku.to_string(),
        name: name.to_string(),
        description: description.to_string(),
        image_url: String::new(),
        base_price,
        status: "available".to_string(),
        sort_order,
        variants,
        modifier_group_ids,
    }
}
