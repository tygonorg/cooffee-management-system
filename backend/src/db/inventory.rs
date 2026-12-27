use std::collections::HashMap;

use chrono::{Duration, Utc};
use sqlx::{Postgres, QueryBuilder, Sqlite, Transaction};
use uuid::Uuid;

use crate::{
    db::{DbPool, suppliers::parse_optional_bool, time},
    error::{AppError, AppResult},
    models::{
        CreateIngredientRequest, CreateStocktakeRequest, CreateSupplierRequest, CreateWasteRequest,
        CreateWasteResponse, ExpiringBatchItem, IngredientRow, IngredientView,
        InventoryAlertsResponse, InventoryTransactionListResponse, InventoryTransactionRow,
        ListIngredientsQuery, ListInventoryTransactionsQuery, RecipeLineInput, StocktakeDetail,
        StocktakeItemRow, StocktakeRow, SupplierIngredientInput, UpdateIngredientRequest,
        UpdateProductRecipesRequest, UpdateSupplierIngredientsRequest, round_qty_3dp,
        round_wac_4dp, validate_inv_tx_type,
    },
};

impl DbPool {
    // ------------------------------------------------------------------
    // Demo Seed for Phase 3 (idempotent per table)
    // ------------------------------------------------------------------
    pub async fn seed_demo_phase3_if_empty(&self, default_timezone: &str) -> AppResult<bool> {
        let mut seeded_any = false;

        // 1. Seed 3 suppliers
        let supplier_count: i64 = match self {
            Self::Sqlite(pool) => {
                sqlx::query_scalar("SELECT CAST(COUNT(*) AS BIGINT) FROM suppliers")
                    .fetch_one(pool)
                    .await?
            }
            Self::Postgres(pool) => {
                sqlx::query_scalar("SELECT CAST(COUNT(*) AS BIGINT) FROM suppliers")
                    .fetch_one(pool)
                    .await?
            }
        };

        let mut sup_ids: HashMap<String, String> = HashMap::new();
        if supplier_count == 0 {
            let demo_suppliers = vec![
                CreateSupplierRequest {
                    code: "NCC-001".to_string(),
                    name: "Cà Phê Rang Xay Tây Nguyên".to_string(),
                    contact_name: "Anh Minh Khoa".to_string(),
                    phone: "0901234501".to_string(),
                    email: "donhang@caphetaynguyen.vn".to_string(),
                    address: "125 Nguyễn Tất Thành, Buôn Ma Thuột, Đắk Lắk".to_string(),
                    bank_bin: "970422".to_string(),
                    bank_account_no: "0399887766".to_string(),
                    bank_account_name: "CONG TY CA PHE TAY NGUYEN".to_string(),
                    payment_term_days: 15,
                    notes: "Rang mộc theo tuần, giao hàng sáng thứ 2 & thứ 5.".to_string(),
                    is_active: true,
                },
                CreateSupplierRequest {
                    code: "NCC-002".to_string(),
                    name: "Sữa & Nguyên Liệu Pha Chế Sài Gòn".to_string(),
                    contact_name: "Chị Thanh Hà".to_string(),
                    phone: "0901234502".to_string(),
                    email: "sales@nguyenlieusaigon.vn".to_string(),
                    address: "48 Trần Hưng Đạo, Quận 5, TP.HCM".to_string(),
                    bank_bin: "970436".to_string(),
                    bank_account_no: "0071001234567".to_string(),
                    bank_account_name: "CONG TY NGUYEN LIEU SAI GON".to_string(),
                    payment_term_days: 7,
                    notes: "Chuyên sữa tươi thanh trùng, sữa đặc, syrup Torani & bột Matcha.".to_string(),
                    is_active: true,
                },
                CreateSupplierRequest {
                    code: "NCC-003".to_string(),
                    name: "Bao Bì Ly Nhựa Xanh".to_string(),
                    contact_name: "Anh Quốc Bảo".to_string(),
                    phone: "0901234503".to_string(),
                    email: "baobi@lynhuaxanh.vn".to_string(),
                    address: "212 Kinh Dương Vương, Bình Tân, TP.HCM".to_string(),
                    bank_bin: "970415".to_string(),
                    bank_account_no: "112002345678".to_string(),
                    bank_account_name: "CONG TY BAO BI XANH".to_string(),
                    payment_term_days: 30,
                    notes: "Ly nhựa PP, nắp cầu, ống hút giấy thân thiện môi trường.".to_string(),
                    is_active: true,
                },
            ];
            for req in demo_suppliers {
                let s = self.create_supplier(req).await?;
                sup_ids.insert(s.code, s.id);
            }
            seeded_any = true;
        }

        // 2. Seed 12 ingredients
        let ing_count: i64 = match self {
            Self::Sqlite(pool) => {
                sqlx::query_scalar("SELECT CAST(COUNT(*) AS BIGINT) FROM ingredients")
                    .fetch_one(pool)
                    .await?
            }
            Self::Postgres(pool) => {
                sqlx::query_scalar("SELECT CAST(COUNT(*) AS BIGINT) FROM ingredients")
                    .fetch_one(pool)
                    .await?
            }
        };

        let mut ing_ids: HashMap<String, String> = HashMap::new();
        if ing_count == 0 {
            let demo_ingredients = vec![
                ("NL-CAFE-ROBUSTA", "Hạt cà phê Robusta rang mộc", "Cà phê", "g", "kg", 1000.0, 5000.0, 1000.0, 195.0, 195_000, "NCC-001"),
                ("NL-CAFE-ARABICA", "Hạt cà phê Arabica Cầu Đất", "Cà phê", "g", "kg", 1000.0, 3000.0, 800.0, 320.0, 320_000, "NCC-001"),
                ("NL-SUA-DAC", "Sữa đặc có đường Ngôi Sao", "Sữa", "ml", "hộp", 380.0, 7600.0, 1520.0, 58.0, 22_000, "NCC-002"),
                ("NL-SUA-TUOI", "Sữa tươi thanh trùng không đường", "Sữa", "ml", "lít", 1000.0, 10000.0, 3000.0, 36.0, 36_000, "NCC-002"),
                ("NL-TRA-DAO", "Trà ô long hương đào", "Trà", "g", "gói", 500.0, 1500.0, 400.0, 240.0, 120_000, "NCC-002"),
                ("NL-SYRUP-DAO", "Syrup đào Torani", "Syrup", "ml", "chai", 750.0, 2250.0, 750.0, 220.0, 165_000, "NCC-002"),
                ("NL-MATCHA", "Bột Matcha Uji Nhật Bản", "Bột", "g", "gói", 100.0, 400.0, 150.0, 1400.0, 140_000, "NCC-002"),
                ("NL-CAM-SA", "Cam vàng & sả tươi sơ chế", "Trái cây", "g", "kg", 1000.0, 2000.0, 500.0, 55.0, 55_000, "NCC-002"),
                ("NL-DA-VIEN", "Đá viên tinh khiết", "Khác", "g", "bao", 5000.0, 25000.0, 5000.0, 3.0, 15_000, "NCC-002"),
                ("NL-LY-NHUA", "Ly nhựa PP 500ml", "Bao bì", "cái", "cây", 50.0, 400.0, 100.0, 850.0, 42_500, "NCC-003"),
                ("NL-NAP-CAU", "Nắp cầu phi 95", "Bao bì", "cái", "cây", 50.0, 400.0, 100.0, 350.0, 17_500, "NCC-003"),
                ("NL-ONG-HUT", "Ống hút giấy kraft", "Bao bì", "cái", "hộp", 100.0, 500.0, 100.0, 250.0, 25_000, "NCC-003"),
            ];

            let mut sup_links: HashMap<String, Vec<SupplierIngredientInput>> = HashMap::new();
            for (sku, name, cat, base_u, purch_u, factor, stock, min_s, wac, last_p, sup_code) in demo_ingredients {
                let created = self
                    .create_ingredient(CreateIngredientRequest {
                        sku: sku.to_string(),
                        name: name.to_string(),
                        category: cat.to_string(),
                        base_unit: base_u.to_string(),
                        purchase_unit: purch_u.to_string(),
                        conversion_factor: factor,
                        current_stock: stock,
                        min_stock: min_s,
                        weighted_avg_cost: wac,
                        last_purchase_price: last_p,
                        is_active: true,
                    })
                    .await?;
                ing_ids.insert(sku.to_string(), created.ingredient.id.clone());
                sup_links.entry(sup_code.to_string()).or_default().push(SupplierIngredientInput {
                    ingredient_id: created.ingredient.id,
                    last_unit_price: last_p,
                    lead_time_days: 1,
                    notes: String::new(),
                });
            }

            for (sup_code, items) in sup_links {
                if let Some(sid) = sup_ids.get(&sup_code) {
                    let _ = self
                        .update_supplier_ingredients(
                            sid,
                            UpdateSupplierIngredientsRequest { items },
                            default_timezone,
                        )
                        .await?;
                }
            }
            seeded_any = true;
        }

        // 3. Seed BOM recipes for 6 flagship products
        let recipe_count: i64 = match self {
            Self::Sqlite(pool) => {
                sqlx::query_scalar("SELECT CAST(COUNT(*) AS BIGINT) FROM recipes")
                    .fetch_one(pool)
                    .await?
            }
            Self::Postgres(pool) => {
                sqlx::query_scalar("SELECT CAST(COUNT(*) AS BIGINT) FROM recipes")
                    .fetch_one(pool)
                    .await?
            }
        };

        if recipe_count == 0 {
            if ing_ids.is_empty() {
                let all_ings: Vec<(String, String)> = match self {
                    Self::Sqlite(pool) => {
                        sqlx::query_as("SELECT sku, id FROM ingredients")
                            .fetch_all(pool)
                            .await?
                    }
                    Self::Postgres(pool) => {
                        sqlx::query_as("SELECT sku, id FROM ingredients")
                            .fetch_all(pool)
                            .await?
                    }
                };
                for (sku, id) in all_ings {
                    ing_ids.insert(sku, id);
                }
            }

            let all_products: Vec<(String, String)> = match self {
                Self::Sqlite(pool) => {
                    sqlx::query_as("SELECT sku, id FROM products")
                        .fetch_all(pool)
                        .await?
                }
                Self::Postgres(pool) => {
                    sqlx::query_as("SELECT sku, id FROM products")
                        .fetch_all(pool)
                        .await?
                    }
            };
            let prod_map: HashMap<String, String> = all_products.into_iter().collect();

            let bom_defs: Vec<(&str, Vec<(&str, f64)>)> = vec![
                // Cà phê sữa đá (CF02)
                ("CF02", vec![
                    ("NL-CAFE-ROBUSTA", 20.0),
                    ("NL-SUA-DAC", 40.0),
                    ("NL-DA-VIEN", 150.0),
                    ("NL-LY-NHUA", 1.0),
                    ("NL-NAP-CAU", 1.0),
                    ("NL-ONG-HUT", 1.0),
                ]),
                // Bạc xỉu (CF03)
                ("CF03", vec![
                    ("NL-CAFE-ROBUSTA", 15.0),
                    ("NL-SUA-DAC", 45.0),
                    ("NL-SUA-TUOI", 80.0),
                    ("NL-DA-VIEN", 150.0),
                    ("NL-LY-NHUA", 1.0),
                    ("NL-NAP-CAU", 1.0),
                    ("NL-ONG-HUT", 1.0),
                ]),
                // Espresso (ES01)
                ("ES01", vec![
                    ("NL-CAFE-ARABICA", 18.0),
                    ("NL-LY-NHUA", 1.0),
                    ("NL-NAP-CAU", 1.0),
                ]),
                // Latte (ES04)
                ("ES04", vec![
                    ("NL-CAFE-ARABICA", 18.0),
                    ("NL-SUA-TUOI", 180.0),
                    ("NL-DA-VIEN", 100.0),
                    ("NL-LY-NHUA", 1.0),
                    ("NL-NAP-CAU", 1.0),
                    ("NL-ONG-HUT", 1.0),
                ]),
                // Trà đào cam sả (TR01)
                ("TR01", vec![
                    ("NL-TRA-DAO", 10.0),
                    ("NL-SYRUP-DAO", 25.0),
                    ("NL-CAM-SA", 30.0),
                    ("NL-DA-VIEN", 150.0),
                    ("NL-LY-NHUA", 1.0),
                    ("NL-NAP-CAU", 1.0),
                    ("NL-ONG-HUT", 1.0),
                ]),
                // Matcha Latte (MC01)
                ("MC01", vec![
                    ("NL-MATCHA", 6.0),
                    ("NL-SUA-TUOI", 180.0),
                    ("NL-SUA-DAC", 20.0),
                    ("NL-DA-VIEN", 120.0),
                    ("NL-LY-NHUA", 1.0),
                    ("NL-NAP-CAU", 1.0),
                    ("NL-ONG-HUT", 1.0),
                ]),
            ];

            for (prod_sku, spec_lines) in bom_defs {
                if let Some(pid) = prod_map.get(prod_sku) {
                    let lines: Vec<RecipeLineInput> = spec_lines
                        .into_iter()
                        .filter_map(|(ing_sku, qty)| {
                            ing_ids.get(ing_sku).map(|iid| RecipeLineInput {
                                ingredient_id: iid.clone(),
                                quantity_required: qty,
                                notes: String::new(),
                            })
                        })
                        .collect();
                    if !lines.is_empty() {
                        let _ = self
                            .update_product_recipes(
                                pid,
                                UpdateProductRecipesRequest {
                                    variant_id: None,
                                    lines,
                                },
                            )
                            .await?;
                    }
                }
            }

            // Variant override example: Espresso Double uses 30g Arabica
            if let (Some(es_id), Some(arabica_id), Some(ly_id), Some(nap_id)) = (
                prod_map.get("ES01"),
                ing_ids.get("NL-CAFE-ARABICA"),
                ing_ids.get("NL-LY-NHUA"),
                ing_ids.get("NL-NAP-CAU"),
            ) {
                let double_vid: Option<String> = match self {
                    Self::Sqlite(pool) => {
                        sqlx::query_scalar(
                            "SELECT id FROM product_variants WHERE product_id = ? AND name = 'Double' LIMIT 1",
                        )
                        .bind(es_id)
                        .fetch_optional(pool)
                        .await?
                    }
                    Self::Postgres(pool) => {
                        sqlx::query_scalar(
                            "SELECT id FROM product_variants WHERE product_id = $1 AND name = 'Double' LIMIT 1",
                        )
                        .bind(es_id)
                        .fetch_optional(pool)
                        .await?
                    }
                };
                if let Some(vid) = double_vid {
                    let _ = self
                        .update_product_recipes(
                            es_id,
                            UpdateProductRecipesRequest {
                                variant_id: Some(vid),
                                lines: vec![
                                    RecipeLineInput {
                                        ingredient_id: arabica_id.clone(),
                                        quantity_required: 30.0,
                                        notes: "Double shot".to_string(),
                                    },
                                    RecipeLineInput {
                                        ingredient_id: ly_id.clone(),
                                        quantity_required: 1.0,
                                        notes: String::new(),
                                    },
                                    RecipeLineInput {
                                        ingredient_id: nap_id.clone(),
                                        quantity_required: 1.0,
                                        notes: String::new(),
                                    },
                                ],
                            },
                        )
                        .await?;
                }
            }
            seeded_any = true;
        }

        if seeded_any {
            tracing::info!("Đã khởi tạo dữ liệu mẫu Phase 3 (3 NCC, 12 nguyên liệu, BOM 6 món chủ lực)");
        }
        Ok(seeded_any)
    }

    // ------------------------------------------------------------------
    // Ingredients CRUD
    // ------------------------------------------------------------------
    pub async fn list_ingredients(
        &self,
        query: &ListIngredientsQuery,
    ) -> AppResult<Vec<IngredientView>> {
        let low_stock_only = parse_optional_bool(query.low_stock_only.as_deref())?.unwrap_or(false);
        let include_inactive = parse_optional_bool(query.include_inactive.as_deref())?.unwrap_or(true);
        let search_needle = query
            .search
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_lowercase);
        let cat_filter = query
            .category
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_lowercase);

        let rows = match self {
            Self::Sqlite(pool) => {
                let mut qb: QueryBuilder<Sqlite> = QueryBuilder::new(
                    "SELECT id, sku, name, category, base_unit, purchase_unit, conversion_factor,
                            current_stock, min_stock, weighted_avg_cost, last_purchase_price,
                            is_active, created_at, updated_at
                     FROM ingredients WHERE 1=1",
                );
                if !include_inactive {
                    qb.push(" AND is_active = 1");
                }
                qb.push(" ORDER BY category ASC, name ASC");
                qb.build_query_as::<IngredientRow>().fetch_all(pool).await?
            }
            Self::Postgres(pool) => {
                let mut qb: QueryBuilder<Postgres> = QueryBuilder::new(
                    "SELECT id, sku, name, category, base_unit, purchase_unit, conversion_factor,
                            current_stock, min_stock, weighted_avg_cost, last_purchase_price,
                            is_active, created_at, updated_at
                     FROM ingredients WHERE 1=1",
                );
                if !include_inactive {
                    qb.push(" AND is_active = TRUE");
                }
                qb.push(" ORDER BY category ASC, name ASC");
                qb.build_query_as::<IngredientRow>().fetch_all(pool).await?
            }
        };

        let out = rows
            .into_iter()
            .filter(|r| {
                if low_stock_only && r.current_stock > r.min_stock {
                    return false;
                }
                if let Some(ref cat) = cat_filter {
                    if r.category.to_lowercase() != *cat {
                        return false;
                    }
                }
                if let Some(ref needle) = search_needle {
                    return r.sku.to_lowercase().contains(needle)
                        || r.name.to_lowercase().contains(needle)
                        || r.category.to_lowercase().contains(needle);
                }
                true
            })
            .map(IngredientView::from_row)
            .collect();

        Ok(out)
    }

    pub async fn get_ingredient_row(&self, id: &str) -> AppResult<IngredientRow> {
        let row = match self {
            Self::Sqlite(pool) => {
                sqlx::query_as::<_, IngredientRow>(
                    "SELECT id, sku, name, category, base_unit, purchase_unit, conversion_factor,
                            current_stock, min_stock, weighted_avg_cost, last_purchase_price,
                            is_active, created_at, updated_at
                     FROM ingredients WHERE id = ?",
                )
                .bind(id)
                .fetch_optional(pool)
                .await?
            }
            Self::Postgres(pool) => {
                sqlx::query_as::<_, IngredientRow>(
                    "SELECT id, sku, name, category, base_unit, purchase_unit, conversion_factor,
                            current_stock, min_stock, weighted_avg_cost, last_purchase_price,
                            is_active, created_at, updated_at
                     FROM ingredients WHERE id = $1",
                )
                .bind(id)
                .fetch_optional(pool)
                .await?
            }
        };
        row.ok_or(AppError::NotFound)
    }

    pub async fn get_ingredient_view(&self, id: &str) -> AppResult<IngredientView> {
        Ok(IngredientView::from_row(self.get_ingredient_row(id).await?))
    }

    pub async fn create_ingredient(
        &self,
        req: CreateIngredientRequest,
    ) -> AppResult<IngredientView> {
        let sku = req.sku.trim().to_uppercase();
        let name = req.name.trim().to_string();
        let base_unit = req.base_unit.trim().to_string();
        let purchase_unit = req.purchase_unit.trim().to_string();
        if sku.is_empty() || name.is_empty() || base_unit.is_empty() || purchase_unit.is_empty() {
            return Err(AppError::BadRequest(
                "Mã SKU, tên nguyên liệu, đơn vị pha chế và đơn vị nhập không được để trống."
                    .to_string(),
            ));
        }
        if !req.conversion_factor.is_finite() || req.conversion_factor <= 0.0 {
            return Err(AppError::BadRequest(
                "Hệ số quy đổi phải lớn hơn 0.".to_string(),
            ));
        }
        if !req.min_stock.is_finite() || req.min_stock < 0.0 {
            return Err(AppError::BadRequest(
                "Định mức tồn tối thiểu không được âm.".to_string(),
            ));
        }
        if !req.weighted_avg_cost.is_finite() || req.weighted_avg_cost < 0.0 {
            return Err(AppError::BadRequest(
                "Giá vốn bình quân không được âm.".to_string(),
            ));
        }
        if req.last_purchase_price < 0 {
            return Err(AppError::BadRequest(
                "Giá nhập gần nhất không được âm.".to_string(),
            ));
        }

        let wac = if req.weighted_avg_cost > 0.0 {
            round_wac_4dp(req.weighted_avg_cost)
        } else if req.last_purchase_price > 0 {
            round_wac_4dp(req.last_purchase_price as f64 / req.conversion_factor)
        } else {
            0.0
        };

        let now = Utc::now();
        let row = IngredientRow {
            id: Uuid::new_v4().to_string(),
            sku,
            name,
            category: req.category.trim().to_string(),
            base_unit,
            purchase_unit,
            conversion_factor: req.conversion_factor,
            current_stock: round_qty_3dp(req.current_stock),
            min_stock: round_qty_3dp(req.min_stock),
            weighted_avg_cost: wac,
            last_purchase_price: req.last_purchase_price,
            is_active: req.is_active,
            created_at: now,
            updated_at: now,
        };

        let res = match self {
            Self::Sqlite(pool) => {
                sqlx::query(
                    "INSERT INTO ingredients (
                        id, sku, name, category, base_unit, purchase_unit, conversion_factor,
                        current_stock, min_stock, weighted_avg_cost, last_purchase_price,
                        is_active, created_at, updated_at
                    ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                )
                .bind(&row.id)
                .bind(&row.sku)
                .bind(&row.name)
                .bind(&row.category)
                .bind(&row.base_unit)
                .bind(&row.purchase_unit)
                .bind(row.conversion_factor)
                .bind(row.current_stock)
                .bind(row.min_stock)
                .bind(row.weighted_avg_cost)
                .bind(row.last_purchase_price)
                .bind(row.is_active)
                .bind(row.created_at)
                .bind(row.updated_at)
                .execute(pool)
                .await
                .map(|_| ())
            }
            Self::Postgres(pool) => {
                sqlx::query(
                    "INSERT INTO ingredients (
                        id, sku, name, category, base_unit, purchase_unit, conversion_factor,
                        current_stock, min_stock, weighted_avg_cost, last_purchase_price,
                        is_active, created_at, updated_at
                    ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14)",
                )
                .bind(&row.id)
                .bind(&row.sku)
                .bind(&row.name)
                .bind(&row.category)
                .bind(&row.base_unit)
                .bind(&row.purchase_unit)
                .bind(row.conversion_factor)
                .bind(row.current_stock)
                .bind(row.min_stock)
                .bind(row.weighted_avg_cost)
                .bind(row.last_purchase_price)
                .bind(row.is_active)
                .bind(row.created_at)
                .bind(row.updated_at)
                .execute(pool)
                .await
                .map(|_| ())
            }
        };

        if let Err(err) = res {
            if let sqlx::Error::Database(ref db_err) = err {
                let code = db_err.code().map(|c| c.to_string()).unwrap_or_default();
                if code == "23505"
                    || code == "2067"
                    || code == "1555"
                    || db_err.message().to_lowercase().contains("unique")
                {
                    return Err(AppError::Conflict(format!(
                        "Mã nguyên liệu SKU '{}' đã tồn tại.",
                        row.sku
                    )));
                }
            }
            return Err(err.into());
        }

        Ok(IngredientView::from_row(row))
    }

    pub async fn update_ingredient(
        &self,
        id: &str,
        req: UpdateIngredientRequest,
    ) -> AppResult<IngredientView> {
        let mut r = self.get_ingredient_row(id).await?;
        if let Some(sku) = req.sku {
            let trimmed = sku.trim().to_uppercase();
            if trimmed.is_empty() {
                return Err(AppError::BadRequest(
                    "Mã SKU nguyên liệu không được để trống.".to_string(),
                ));
            }
            r.sku = trimmed;
        }
        if let Some(name) = req.name {
            let trimmed = name.trim().to_string();
            if trimmed.is_empty() {
                return Err(AppError::BadRequest(
                    "Tên nguyên liệu không được để trống.".to_string(),
                ));
            }
            r.name = trimmed;
        }
        if let Some(v) = req.category {
            r.category = v.trim().to_string();
        }
        if let Some(v) = req.base_unit {
            let t = v.trim().to_string();
            if t.is_empty() {
                return Err(AppError::BadRequest(
                    "Đơn vị pha chế không được để trống.".to_string(),
                ));
            }
            r.base_unit = t;
        }
        if let Some(v) = req.purchase_unit {
            let t = v.trim().to_string();
            if t.is_empty() {
                return Err(AppError::BadRequest(
                    "Đơn vị nhập không được để trống.".to_string(),
                ));
            }
            r.purchase_unit = t;
        }
        if let Some(f) = req.conversion_factor {
            if !f.is_finite() || f <= 0.0 {
                return Err(AppError::BadRequest(
                    "Hệ số quy đổi phải lớn hơn 0.".to_string(),
                ));
            }
            r.conversion_factor = f;
        }
        if let Some(m) = req.min_stock {
            if !m.is_finite() || m < 0.0 {
                return Err(AppError::BadRequest(
                    "Định mức tồn tối thiểu không được âm.".to_string(),
                ));
            }
            r.min_stock = round_qty_3dp(m);
        }
        if let Some(p) = req.last_purchase_price {
            if p < 0 {
                return Err(AppError::BadRequest(
                    "Giá nhập gần nhất không được âm.".to_string(),
                ));
            }
            r.last_purchase_price = p;
        }
        if let Some(active) = req.is_active {
            r.is_active = active;
        }
        r.updated_at = Utc::now();

        let res = match self {
            Self::Sqlite(pool) => {
                sqlx::query(
                    "UPDATE ingredients
                     SET sku = ?, name = ?, category = ?, base_unit = ?, purchase_unit = ?,
                         conversion_factor = ?, min_stock = ?, last_purchase_price = ?,
                         is_active = ?, updated_at = ?
                     WHERE id = ?",
                )
                .bind(&r.sku)
                .bind(&r.name)
                .bind(&r.category)
                .bind(&r.base_unit)
                .bind(&r.purchase_unit)
                .bind(r.conversion_factor)
                .bind(r.min_stock)
                .bind(r.last_purchase_price)
                .bind(r.is_active)
                .bind(r.updated_at)
                .bind(&r.id)
                .execute(pool)
                .await
                .map(|_| ())
            }
            Self::Postgres(pool) => {
                sqlx::query(
                    "UPDATE ingredients
                     SET sku = $1, name = $2, category = $3, base_unit = $4, purchase_unit = $5,
                         conversion_factor = $6, min_stock = $7, last_purchase_price = $8,
                         is_active = $9, updated_at = $10
                     WHERE id = $11",
                )
                .bind(&r.sku)
                .bind(&r.name)
                .bind(&r.category)
                .bind(&r.base_unit)
                .bind(&r.purchase_unit)
                .bind(r.conversion_factor)
                .bind(r.min_stock)
                .bind(r.last_purchase_price)
                .bind(r.is_active)
                .bind(r.updated_at)
                .bind(&r.id)
                .execute(pool)
                .await
                .map(|_| ())
            }
        };

        if let Err(err) = res {
            if let sqlx::Error::Database(ref db_err) = err {
                let code = db_err.code().map(|c| c.to_string()).unwrap_or_default();
                if code == "23505"
                    || code == "2067"
                    || code == "1555"
                    || db_err.message().to_lowercase().contains("unique")
                {
                    return Err(AppError::Conflict(format!(
                        "Mã nguyên liệu SKU '{}' đã tồn tại.",
                        r.sku
                    )));
                }
            }
            return Err(err.into());
        }

        Ok(IngredientView::from_row(r))
    }

    // ------------------------------------------------------------------
    // Waste / Write-off
    // ------------------------------------------------------------------
    pub async fn create_waste(
        &self,
        req: CreateWasteRequest,
        actor_id: &str,
    ) -> AppResult<CreateWasteResponse> {
        if !req.quantity.is_finite() || req.quantity <= 0.0 {
            return Err(AppError::BadRequest(
                "Số lượng xuất hủy phải lớn hơn 0.".to_string(),
            ));
        }
        let reason = req.reason.trim().to_string();
        if reason.is_empty() {
            return Err(AppError::BadRequest(
                "Bắt buộc nhập lý do xuất hủy / hao hụt.".to_string(),
            ));
        }
        let note = if req.waste_type.trim().is_empty() {
            format!("Xuất hủy: {}", reason)
        } else {
            format!("[{}] {}", req.waste_type.trim(), reason)
        };
        let tx_id = Uuid::new_v4().to_string();
        let now = Utc::now();

        match self {
            Self::Sqlite(pool) => {
                let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
                let (cur_stock, wac): (f64, f64) = sqlx::query_as(
                    "SELECT current_stock, weighted_avg_cost FROM ingredients WHERE id = ?",
                )
                .bind(&req.ingredient_id)
                .fetch_optional(&mut *tx)
                .await?
                .ok_or(AppError::NotFound)?;

                let new_stock = round_qty_3dp(cur_stock - req.quantity);
                let total_cost = (req.quantity * wac).round() as i64;

                sqlx::query(
                    "UPDATE ingredients SET current_stock = ?, updated_at = ? WHERE id = ?",
                )
                .bind(new_stock)
                .bind(now)
                .bind(&req.ingredient_id)
                .execute(&mut *tx)
                .await?;

                sqlx::query(
                    "INSERT INTO inventory_transactions (
                        id, ingredient_id, tx_type, quantity_delta, stock_after,
                        unit_cost_at_tx, total_cost, reference_type, reference_id,
                        note, created_by, created_at
                    ) VALUES (?, ?, 'waste_out', ?, ?, ?, ?, 'waste', NULL, ?, ?, ?)",
                )
                .bind(&tx_id)
                .bind(&req.ingredient_id)
                .bind(-round_qty_3dp(req.quantity))
                .bind(new_stock)
                .bind(wac)
                .bind(total_cost)
                .bind(&note)
                .bind(actor_id)
                .bind(now)
                .execute(&mut *tx)
                .await?;

                tx.commit().await?;
            }
            Self::Postgres(pool) => {
                let mut tx = pool.begin().await?;
                sqlx::query("SELECT pg_advisory_xact_lock(71004)")
                    .execute(&mut *tx)
                    .await?;
                let (cur_stock, wac): (f64, f64) = sqlx::query_as(
                    "SELECT current_stock, weighted_avg_cost FROM ingredients WHERE id = $1 FOR UPDATE",
                )
                .bind(&req.ingredient_id)
                .fetch_optional(&mut *tx)
                .await?
                .ok_or(AppError::NotFound)?;

                let new_stock = round_qty_3dp(cur_stock - req.quantity);
                let total_cost = (req.quantity * wac).round() as i64;

                sqlx::query(
                    "UPDATE ingredients SET current_stock = $1, updated_at = $2 WHERE id = $3",
                )
                .bind(new_stock)
                .bind(now)
                .bind(&req.ingredient_id)
                .execute(&mut *tx)
                .await?;

                sqlx::query(
                    "INSERT INTO inventory_transactions (
                        id, ingredient_id, tx_type, quantity_delta, stock_after,
                        unit_cost_at_tx, total_cost, reference_type, reference_id,
                        note, created_by, created_at
                    ) VALUES ($1, $2, 'waste_out', $3, $4, $5, $6, 'waste', NULL, $7, $8, $9)",
                )
                .bind(&tx_id)
                .bind(&req.ingredient_id)
                .bind(-round_qty_3dp(req.quantity))
                .bind(new_stock)
                .bind(wac)
                .bind(total_cost)
                .bind(&note)
                .bind(actor_id)
                .bind(now)
                .execute(&mut *tx)
                .await?;

                tx.commit().await?;
            }
        }

        let transaction = self.get_inventory_transaction_by_id(&tx_id).await?;
        let ingredient = self.get_ingredient_view(&req.ingredient_id).await?;
        Ok(CreateWasteResponse {
            transaction,
            ingredient,
        })
    }

    async fn get_inventory_transaction_by_id(&self, id: &str) -> AppResult<InventoryTransactionRow> {
        let row = match self {
            Self::Sqlite(pool) => {
                sqlx::query_as::<_, InventoryTransactionRow>(
                    "SELECT t.id, t.ingredient_id, i.sku AS ingredient_sku, i.name AS ingredient_name,
                            i.base_unit, t.tx_type, t.quantity_delta, t.stock_after,
                            t.unit_cost_at_tx, t.total_cost, t.reference_type, t.reference_id,
                            t.note, t.created_by, u.full_name AS created_by_name, t.created_at
                     FROM inventory_transactions t
                     INNER JOIN ingredients i ON i.id = t.ingredient_id
                     LEFT JOIN users u ON u.id = t.created_by
                     WHERE t.id = ?",
                )
                .bind(id)
                .fetch_optional(pool)
                .await?
            }
            Self::Postgres(pool) => {
                sqlx::query_as::<_, InventoryTransactionRow>(
                    "SELECT t.id, t.ingredient_id, i.sku AS ingredient_sku, i.name AS ingredient_name,
                            i.base_unit, t.tx_type, t.quantity_delta, t.stock_after,
                            t.unit_cost_at_tx, t.total_cost, t.reference_type, t.reference_id,
                            t.note, t.created_by, u.full_name AS created_by_name, t.created_at
                     FROM inventory_transactions t
                     INNER JOIN ingredients i ON i.id = t.ingredient_id
                     LEFT JOIN users u ON u.id = t.created_by
                     WHERE t.id = $1",
                )
                .bind(id)
                .fetch_optional(pool)
                .await?
            }
        };
        row.ok_or(AppError::NotFound)
    }

    pub async fn list_inventory_transactions(
        &self,
        query: &ListInventoryTransactionsQuery,
        default_timezone: &str,
    ) -> AppResult<InventoryTransactionListResponse> {
        let page = query.page.unwrap_or(1).max(1);
        let page_size = query.page_size.unwrap_or(30).clamp(1, 200);
        let offset = (page - 1).saturating_mul(page_size);

        let tx_type_filter = match query.tx_type.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(t) => Some(validate_inv_tx_type(t)?),
            None => None,
        };
        let (start_utc, end_utc) = time::resolve_date_range_utc(
            None,
            query.from_date.as_deref(),
            query.to_date.as_deref(),
            default_timezone,
        )?;

        let (items, total) = match self {
            Self::Sqlite(pool) => {
                let mut cqb: QueryBuilder<Sqlite> =
                    QueryBuilder::new("SELECT CAST(COUNT(*) AS BIGINT) FROM inventory_transactions t WHERE 1=1");
                if let Some(ref iid) = query.ingredient_id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                    cqb.push(" AND t.ingredient_id = ").push_bind(*iid);
                }
                if let Some(ref tt) = tx_type_filter {
                    cqb.push(" AND t.tx_type = ").push_bind(tt);
                }
                if let Some(s) = start_utc {
                    cqb.push(" AND t.created_at >= ").push_bind(s);
                }
                if let Some(e) = end_utc {
                    cqb.push(" AND t.created_at < ").push_bind(e);
                }
                let total: i64 = cqb.build_query_scalar().fetch_one(pool).await?;

                let mut qb: QueryBuilder<Sqlite> = QueryBuilder::new(
                    "SELECT t.id, t.ingredient_id, i.sku AS ingredient_sku, i.name AS ingredient_name,
                            i.base_unit, t.tx_type, t.quantity_delta, t.stock_after,
                            t.unit_cost_at_tx, t.total_cost, t.reference_type, t.reference_id,
                            t.note, t.created_by, u.full_name AS created_by_name, t.created_at
                     FROM inventory_transactions t
                     INNER JOIN ingredients i ON i.id = t.ingredient_id
                     LEFT JOIN users u ON u.id = t.created_by
                     WHERE 1=1",
                );
                if let Some(ref iid) = query.ingredient_id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                    qb.push(" AND t.ingredient_id = ").push_bind(*iid);
                }
                if let Some(ref tt) = tx_type_filter {
                    qb.push(" AND t.tx_type = ").push_bind(tt);
                }
                if let Some(s) = start_utc {
                    qb.push(" AND t.created_at >= ").push_bind(s);
                }
                if let Some(e) = end_utc {
                    qb.push(" AND t.created_at < ").push_bind(e);
                }
                qb.push(" ORDER BY t.created_at DESC, t.id DESC LIMIT ")
                    .push_bind(page_size)
                    .push(" OFFSET ")
                    .push_bind(offset);
                let rows = qb.build_query_as::<InventoryTransactionRow>().fetch_all(pool).await?;
                (rows, total)
            }
            Self::Postgres(pool) => {
                let mut cqb: QueryBuilder<Postgres> =
                    QueryBuilder::new("SELECT CAST(COUNT(*) AS BIGINT) FROM inventory_transactions t WHERE 1=1");
                if let Some(ref iid) = query.ingredient_id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                    cqb.push(" AND t.ingredient_id = ").push_bind(*iid);
                }
                if let Some(ref tt) = tx_type_filter {
                    cqb.push(" AND t.tx_type = ").push_bind(tt);
                }
                if let Some(s) = start_utc {
                    cqb.push(" AND t.created_at >= ").push_bind(s);
                }
                if let Some(e) = end_utc {
                    cqb.push(" AND t.created_at < ").push_bind(e);
                }
                let total: i64 = cqb.build_query_scalar().fetch_one(pool).await?;

                let mut qb: QueryBuilder<Postgres> = QueryBuilder::new(
                    "SELECT t.id, t.ingredient_id, i.sku AS ingredient_sku, i.name AS ingredient_name,
                            i.base_unit, t.tx_type, t.quantity_delta, t.stock_after,
                            t.unit_cost_at_tx, t.total_cost, t.reference_type, t.reference_id,
                            t.note, t.created_by, u.full_name AS created_by_name, t.created_at
                     FROM inventory_transactions t
                     INNER JOIN ingredients i ON i.id = t.ingredient_id
                     LEFT JOIN users u ON u.id = t.created_by
                     WHERE 1=1",
                );
                if let Some(ref iid) = query.ingredient_id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                    qb.push(" AND t.ingredient_id = ").push_bind(*iid);
                }
                if let Some(ref tt) = tx_type_filter {
                    qb.push(" AND t.tx_type = ").push_bind(tt);
                }
                if let Some(s) = start_utc {
                    qb.push(" AND t.created_at >= ").push_bind(s);
                }
                if let Some(e) = end_utc {
                    qb.push(" AND t.created_at < ").push_bind(e);
                }
                qb.push(" ORDER BY t.created_at DESC, t.id DESC LIMIT ")
                    .push_bind(page_size)
                    .push(" OFFSET ")
                    .push_bind(offset);
                let rows = qb.build_query_as::<InventoryTransactionRow>().fetch_all(pool).await?;
                (rows, total)
            }
        };

        let total_pages = if total == 0 {
            1
        } else {
            (total + page_size - 1) / page_size
        };

        Ok(InventoryTransactionListResponse {
            items,
            total,
            page,
            page_size,
            total_pages,
        })
    }

    // ------------------------------------------------------------------
    // Alerts (low stock / negative stock + expiring within 14 days)
    // ------------------------------------------------------------------
    pub async fn get_inventory_alerts(
        &self,
        default_timezone: &str,
    ) -> AppResult<InventoryAlertsResponse> {
        let settings = self.get_store_settings(default_timezone).await?;
        let today = time::local_today(&settings.timezone);
        let horizon = today + Duration::days(14);
        let today_str = today.format("%Y-%m-%d").to_string();
        let horizon_str = horizon.format("%Y-%m-%d").to_string();

        let low_stock_items = self
            .list_ingredients(&ListIngredientsQuery {
                low_stock_only: Some("true".to_string()),
                include_inactive: Some("false".to_string()),
                ..Default::default()
            })
            .await?;

        let negative_stock_count = low_stock_items
            .iter()
            .filter(|i| i.is_negative_stock)
            .count() as i64;
        let low_stock_count = low_stock_items.len() as i64;

        let batch_rows: Vec<(String, String, String, String, String, String, String, String, f64, String)> =
            match self {
                Self::Sqlite(pool) => {
                    sqlx::query_as(
                        "SELECT poi.id, po.id, po.po_number, poi.ingredient_id,
                                i.sku, i.name, poi.batch_number, poi.expiry_date,
                                poi.base_quantity, i.base_unit
                         FROM purchase_order_items poi
                         INNER JOIN purchase_orders po ON po.id = poi.purchase_order_id
                         INNER JOIN ingredients i ON i.id = poi.ingredient_id
                         WHERE po.status = 'received'
                           AND poi.expiry_date IS NOT NULL
                           AND poi.expiry_date != ''
                           AND poi.expiry_date <= ?
                         ORDER BY poi.expiry_date ASC",
                    )
                    .bind(&horizon_str)
                    .fetch_all(pool)
                    .await?
                }
                Self::Postgres(pool) => {
                    sqlx::query_as(
                        "SELECT poi.id, po.id, po.po_number, poi.ingredient_id,
                                i.sku, i.name, poi.batch_number, poi.expiry_date,
                                poi.base_quantity, i.base_unit
                         FROM purchase_order_items poi
                         INNER JOIN purchase_orders po ON po.id = poi.purchase_order_id
                         INNER JOIN ingredients i ON i.id = poi.ingredient_id
                         WHERE po.status = 'received'
                           AND poi.expiry_date IS NOT NULL
                           AND poi.expiry_date != ''
                           AND poi.expiry_date <= $1
                         ORDER BY poi.expiry_date ASC",
                    )
                    .bind(&horizon_str)
                    .fetch_all(pool)
                    .await?
                }
            };

        let expiring_batches: Vec<ExpiringBatchItem> = batch_rows
            .into_iter()
            .map(
                |(
                    po_item_id,
                    purchase_order_id,
                    po_number,
                    ingredient_id,
                    ingredient_sku,
                    ingredient_name,
                    batch_number,
                    expiry_date,
                    base_quantity,
                    base_unit,
                )| {
                    let days_remaining = time::parse_date_param(&expiry_date)
                        .map(|d| (d - today).num_days())
                        .unwrap_or(0);
                    ExpiringBatchItem {
                        po_item_id,
                        purchase_order_id,
                        po_number,
                        ingredient_id,
                        ingredient_sku,
                        ingredient_name,
                        batch_number,
                        expiry_date,
                        base_quantity,
                        base_unit,
                        days_remaining,
                    }
                },
            )
            .collect();
        let expiring_count = expiring_batches.len() as i64;

        Ok(InventoryAlertsResponse {
            today: today_str,
            low_stock_count,
            negative_stock_count,
            expiring_count,
            low_stock_items,
            expiring_batches,
        })
    }

    // ------------------------------------------------------------------
    // Stocktakes (Kiểm kho định kỳ)
    // ------------------------------------------------------------------
    pub async fn list_stocktakes(&self) -> AppResult<Vec<StocktakeRow>> {
        let rows = match self {
            Self::Sqlite(pool) => {
                sqlx::query_as::<_, StocktakeRow>(
                    "SELECT st.id, st.stocktake_code, st.status, st.note,
                            st.total_variance_value, st.created_by,
                            u.full_name AS created_by_name, st.created_at
                     FROM stocktakes st
                     LEFT JOIN users u ON u.id = st.created_by
                     ORDER BY st.created_at DESC, st.stocktake_code DESC",
                )
                .fetch_all(pool)
                .await?
            }
            Self::Postgres(pool) => {
                sqlx::query_as::<_, StocktakeRow>(
                    "SELECT st.id, st.stocktake_code, st.status, st.note,
                            st.total_variance_value, st.created_by,
                            u.full_name AS created_by_name, st.created_at
                     FROM stocktakes st
                     LEFT JOIN users u ON u.id = st.created_by
                     ORDER BY st.created_at DESC, st.stocktake_code DESC",
                )
                .fetch_all(pool)
                .await?
            }
        };
        Ok(rows)
    }

    pub async fn get_stocktake_detail(&self, id: &str) -> AppResult<StocktakeDetail> {
        let (stocktake, items) = match self {
            Self::Sqlite(pool) => {
                let st = sqlx::query_as::<_, StocktakeRow>(
                    "SELECT st.id, st.stocktake_code, st.status, st.note,
                            st.total_variance_value, st.created_by,
                            u.full_name AS created_by_name, st.created_at
                     FROM stocktakes st
                     LEFT JOIN users u ON u.id = st.created_by
                     WHERE st.id = ?",
                )
                .bind(id)
                .fetch_optional(pool)
                .await?
                .ok_or(AppError::NotFound)?;

                let items = sqlx::query_as::<_, StocktakeItemRow>(
                    "SELECT si.id, si.stocktake_id, si.ingredient_id,
                            i.sku AS ingredient_sku, i.name AS ingredient_name, i.base_unit,
                            si.theoretical_stock, si.actual_stock, si.variance_qty,
                            si.unit_cost_snapshot, si.variance_value, si.note
                     FROM stocktake_items si
                     INNER JOIN ingredients i ON i.id = si.ingredient_id
                     WHERE si.stocktake_id = ?
                     ORDER BY i.name ASC",
                )
                .bind(id)
                .fetch_all(pool)
                .await?;
                (st, items)
            }
            Self::Postgres(pool) => {
                let st = sqlx::query_as::<_, StocktakeRow>(
                    "SELECT st.id, st.stocktake_code, st.status, st.note,
                            st.total_variance_value, st.created_by,
                            u.full_name AS created_by_name, st.created_at
                     FROM stocktakes st
                     LEFT JOIN users u ON u.id = st.created_by
                     WHERE st.id = $1",
                )
                .bind(id)
                .fetch_optional(pool)
                .await?
                .ok_or(AppError::NotFound)?;

                let items = sqlx::query_as::<_, StocktakeItemRow>(
                    "SELECT si.id, si.stocktake_id, si.ingredient_id,
                            i.sku AS ingredient_sku, i.name AS ingredient_name, i.base_unit,
                            si.theoretical_stock, si.actual_stock, si.variance_qty,
                            si.unit_cost_snapshot, si.variance_value, si.note
                     FROM stocktake_items si
                     INNER JOIN ingredients i ON i.id = si.ingredient_id
                     WHERE si.stocktake_id = $1
                     ORDER BY i.name ASC",
                )
                .bind(id)
                .fetch_all(pool)
                .await?;
                (st, items)
            }
        };
        Ok(StocktakeDetail { stocktake, items })
    }

    pub async fn create_stocktake(
        &self,
        req: CreateStocktakeRequest,
        actor_id: &str,
        default_timezone: &str,
    ) -> AppResult<StocktakeDetail> {
        if req.items.is_empty() {
            return Err(AppError::BadRequest(
                "Phiếu kiểm kho phải có ít nhất 1 nguyên liệu.".to_string(),
            ));
        }
        for item in &req.items {
            if !item.actual_stock.is_finite() || item.actual_stock < 0.0 {
                return Err(AppError::BadRequest(
                    "Số lượng tồn thực tế không được âm.".to_string(),
                ));
            }
        }

        let settings = self.get_store_settings(default_timezone).await?;
        let now = Utc::now();
        let prefix = time::format_stocktake_date_prefix(now, &settings.timezone);
        let st_id = Uuid::new_v4().to_string();

        match self {
            Self::Sqlite(pool) => {
                let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
                let code = next_stocktake_code_sqlite(&mut tx, &prefix).await?;
                let mut total_variance_value: i64 = 0;

                sqlx::query(
                    "INSERT INTO stocktakes (id, stocktake_code, status, note, total_variance_value, created_by, created_at)
                     VALUES (?, ?, 'completed', ?, 0, ?, ?)",
                )
                .bind(&st_id)
                .bind(&code)
                .bind(req.note.trim())
                .bind(actor_id)
                .bind(now)
                .execute(&mut *tx)
                .await?;

                for item in &req.items {
                    let (theo_stock, wac, ing_name): (f64, f64, String) = sqlx::query_as(
                        "SELECT current_stock, weighted_avg_cost, name FROM ingredients WHERE id = ?",
                    )
                    .bind(&item.ingredient_id)
                    .fetch_optional(&mut *tx)
                    .await?
                    .ok_or_else(|| {
                        AppError::BadRequest(format!(
                            "Không tìm thấy nguyên liệu '{}'.",
                            item.ingredient_id
                        ))
                    })?;

                    let actual = round_qty_3dp(item.actual_stock);
                    let variance_qty = round_qty_3dp(actual - theo_stock);
                    let variance_value = (variance_qty * wac).round() as i64;
                    total_variance_value = total_variance_value.saturating_add(variance_value);

                    sqlx::query(
                        "INSERT INTO stocktake_items (
                            id, stocktake_id, ingredient_id, theoretical_stock, actual_stock,
                            variance_qty, unit_cost_snapshot, variance_value, note
                        ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
                    )
                    .bind(Uuid::new_v4().to_string())
                    .bind(&st_id)
                    .bind(&item.ingredient_id)
                    .bind(theo_stock)
                    .bind(actual)
                    .bind(variance_qty)
                    .bind(wac)
                    .bind(variance_value)
                    .bind(item.note.trim())
                    .execute(&mut *tx)
                    .await?;

                    sqlx::query(
                        "UPDATE ingredients SET current_stock = ?, updated_at = ? WHERE id = ?",
                    )
                    .bind(actual)
                    .bind(now)
                    .bind(&item.ingredient_id)
                    .execute(&mut *tx)
                    .await?;

                    if variance_qty.abs() > 1e-9 {
                        sqlx::query(
                            "INSERT INTO inventory_transactions (
                                id, ingredient_id, tx_type, quantity_delta, stock_after,
                                unit_cost_at_tx, total_cost, reference_type, reference_id,
                                note, created_by, created_at
                            ) VALUES (?, ?, 'stocktake_adjust', ?, ?, ?, ?, 'stocktake', ?, ?, ?, ?)",
                        )
                        .bind(Uuid::new_v4().to_string())
                        .bind(&item.ingredient_id)
                        .bind(variance_qty)
                        .bind(actual)
                        .bind(wac)
                        .bind(variance_value)
                        .bind(&st_id)
                        .bind(format!("Kiểm kho {} — {}", code, ing_name))
                        .bind(actor_id)
                        .bind(now)
                        .execute(&mut *tx)
                        .await?;
                    }
                }

                sqlx::query("UPDATE stocktakes SET total_variance_value = ? WHERE id = ?")
                    .bind(total_variance_value)
                    .bind(&st_id)
                    .execute(&mut *tx)
                    .await?;

                tx.commit().await?;
            }
            Self::Postgres(pool) => {
                let mut tx = pool.begin().await?;
                sqlx::query("SELECT pg_advisory_xact_lock(71004)")
                    .execute(&mut *tx)
                    .await?;
                let code = next_stocktake_code_pg(&mut tx, &prefix).await?;
                let mut total_variance_value: i64 = 0;

                sqlx::query(
                    "INSERT INTO stocktakes (id, stocktake_code, status, note, total_variance_value, created_by, created_at)
                     VALUES ($1, $2, 'completed', $3, 0, $4, $5)",
                )
                .bind(&st_id)
                .bind(&code)
                .bind(req.note.trim())
                .bind(actor_id)
                .bind(now)
                .execute(&mut *tx)
                .await?;

                for item in &req.items {
                    let (theo_stock, wac, ing_name): (f64, f64, String) = sqlx::query_as(
                        "SELECT current_stock, weighted_avg_cost, name FROM ingredients WHERE id = $1 FOR UPDATE",
                    )
                    .bind(&item.ingredient_id)
                    .fetch_optional(&mut *tx)
                    .await?
                    .ok_or_else(|| {
                        AppError::BadRequest(format!(
                            "Không tìm thấy nguyên liệu '{}'.",
                            item.ingredient_id
                        ))
                    })?;

                    let actual = round_qty_3dp(item.actual_stock);
                    let variance_qty = round_qty_3dp(actual - theo_stock);
                    let variance_value = (variance_qty * wac).round() as i64;
                    total_variance_value = total_variance_value.saturating_add(variance_value);

                    sqlx::query(
                        "INSERT INTO stocktake_items (
                            id, stocktake_id, ingredient_id, theoretical_stock, actual_stock,
                            variance_qty, unit_cost_snapshot, variance_value, note
                        ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
                    )
                    .bind(Uuid::new_v4().to_string())
                    .bind(&st_id)
                    .bind(&item.ingredient_id)
                    .bind(theo_stock)
                    .bind(actual)
                    .bind(variance_qty)
                    .bind(wac)
                    .bind(variance_value)
                    .bind(item.note.trim())
                    .execute(&mut *tx)
                    .await?;

                    sqlx::query(
                        "UPDATE ingredients SET current_stock = $1, updated_at = $2 WHERE id = $3",
                    )
                    .bind(actual)
                    .bind(now)
                    .bind(&item.ingredient_id)
                    .execute(&mut *tx)
                    .await?;

                    if variance_qty.abs() > 1e-9 {
                        sqlx::query(
                            "INSERT INTO inventory_transactions (
                                id, ingredient_id, tx_type, quantity_delta, stock_after,
                                unit_cost_at_tx, total_cost, reference_type, reference_id,
                                note, created_by, created_at
                            ) VALUES ($1, $2, 'stocktake_adjust', $3, $4, $5, $6, 'stocktake', $7, $8, $9, $10)",
                        )
                        .bind(Uuid::new_v4().to_string())
                        .bind(&item.ingredient_id)
                        .bind(variance_qty)
                        .bind(actual)
                        .bind(wac)
                        .bind(variance_value)
                        .bind(&st_id)
                        .bind(format!("Kiểm kho {} — {}", code, ing_name))
                        .bind(actor_id)
                        .bind(now)
                        .execute(&mut *tx)
                        .await?;
                    }
                }

                sqlx::query("UPDATE stocktakes SET total_variance_value = $1 WHERE id = $2")
                    .bind(total_variance_value)
                    .bind(&st_id)
                    .execute(&mut *tx)
                    .await?;

                tx.commit().await?;
            }
        }

        self.get_stocktake_detail(&st_id).await
    }
}

async fn next_stocktake_code_sqlite(
    tx: &mut Transaction<'_, Sqlite>,
    prefix: &str,
) -> AppResult<String> {
    let pattern = format!("{}%", prefix);
    let last: Option<String> = sqlx::query_scalar(
        "SELECT stocktake_code FROM stocktakes WHERE stocktake_code LIKE ? ORDER BY stocktake_code DESC LIMIT 1",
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
    Ok(format!("{}{:02}", prefix, next_seq))
}

async fn next_stocktake_code_pg(
    tx: &mut Transaction<'_, Postgres>,
    prefix: &str,
) -> AppResult<String> {
    let pattern = format!("{}%", prefix);
    let last: Option<String> = sqlx::query_scalar(
        "SELECT stocktake_code FROM stocktakes WHERE stocktake_code LIKE $1 ORDER BY stocktake_code DESC LIMIT 1",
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
    Ok(format!("{}{:02}", prefix, next_seq))
}
