use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;

use crate::error::{AppError, AppResult};

pub const VALID_PRODUCT_STATUSES: [&str; 3] = ["available", "out_of_stock", "inactive"];
pub const VALID_SELECTION_TYPES: [&str; 2] = ["single", "multiple"];

pub fn validate_product_status(status: &str) -> AppResult<String> {
    let normalized = status.trim().to_lowercase();
    if VALID_PRODUCT_STATUSES.contains(&normalized.as_str()) {
        Ok(normalized)
    } else {
        Err(AppError::BadRequest(
            "Trạng thái món không hợp lệ. Chỉ chấp nhận: available, out_of_stock, inactive."
                .to_string(),
        ))
    }
}

pub fn validate_selection_type(selection_type: &str) -> AppResult<String> {
    let normalized = selection_type.trim().to_lowercase();
    if VALID_SELECTION_TYPES.contains(&normalized.as_str()) {
        Ok(normalized)
    } else {
        Err(AppError::BadRequest(
            "Kiểu chọn nhóm tùy chọn chỉ chấp nhận: single hoặc multiple.".to_string(),
        ))
    }
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct Category {
    pub id: String,
    pub name: String,
    pub description: String,
    pub sort_order: i32,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
pub struct CreateCategoryRequest {
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub sort_order: i32,
    #[serde(default = "default_true")]
    pub is_active: bool,
}

#[derive(Debug, Deserialize)]
pub struct UpdateCategoryRequest {
    pub name: Option<String>,
    pub description: Option<String>,
    pub sort_order: Option<i32>,
    pub is_active: Option<bool>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct ProductVariant {
    pub id: String,
    pub product_id: String,
    pub name: String,
    pub price_adjustment: i64,
    pub is_default: bool,
    pub sort_order: i32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ProductVariantInput {
    pub id: Option<String>,
    pub name: String,
    #[serde(default)]
    pub price_adjustment: i64,
    #[serde(default)]
    pub is_default: bool,
    #[serde(default)]
    pub sort_order: i32,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct ProductRow {
    pub id: String,
    pub category_id: String,
    pub sku: String,
    pub name: String,
    pub description: String,
    pub image_url: String,
    pub base_price: i64,
    pub status: String,
    pub sort_order: i32,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProductDetail {
    pub id: String,
    pub category_id: String,
    pub category_name: String,
    pub sku: String,
    pub name: String,
    pub description: String,
    pub image_url: String,
    pub base_price: i64,
    pub status: String,
    pub sort_order: i32,
    pub variants: Vec<ProductVariant>,
    pub modifier_group_ids: Vec<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, Default)]
pub struct ListProductsQuery {
    pub category_id: Option<String>,
    pub status: Option<String>,
    pub search: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct CreateProductRequest {
    pub category_id: String,
    pub sku: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub image_url: String,
    pub base_price: i64,
    #[serde(default = "default_available")]
    pub status: String,
    #[serde(default)]
    pub sort_order: i32,
    #[serde(default)]
    pub variants: Vec<ProductVariantInput>,
    #[serde(default)]
    pub modifier_group_ids: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateProductRequest {
    pub category_id: Option<String>,
    pub sku: Option<String>,
    pub name: Option<String>,
    pub description: Option<String>,
    pub image_url: Option<String>,
    pub base_price: Option<i64>,
    pub status: Option<String>,
    pub sort_order: Option<i32>,
    pub variants: Option<Vec<ProductVariantInput>>,
    pub modifier_group_ids: Option<Vec<String>>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateProductStatusRequest {
    pub status: String,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct ModifierOption {
    pub id: String,
    pub group_id: String,
    pub name: String,
    pub price_adjustment: i64,
    pub is_available: bool,
    pub sort_order: i32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ModifierOptionInput {
    pub id: Option<String>,
    pub name: String,
    #[serde(default)]
    pub price_adjustment: i64,
    #[serde(default = "default_true")]
    pub is_available: bool,
    #[serde(default)]
    pub sort_order: i32,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct ModifierGroupRow {
    pub id: String,
    pub name: String,
    pub selection_type: String,
    pub is_required: bool,
    pub sort_order: i32,
}

#[derive(Debug, Clone, Serialize)]
pub struct ModifierGroupDetail {
    pub id: String,
    pub name: String,
    pub selection_type: String,
    pub is_required: bool,
    pub sort_order: i32,
    pub options: Vec<ModifierOption>,
}

#[derive(Debug, Deserialize)]
pub struct CreateModifierGroupRequest {
    pub name: String,
    #[serde(default = "default_single")]
    pub selection_type: String,
    #[serde(default)]
    pub is_required: bool,
    #[serde(default)]
    pub sort_order: i32,
    #[serde(default)]
    pub options: Vec<ModifierOptionInput>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateModifierGroupRequest {
    pub name: Option<String>,
    pub selection_type: Option<String>,
    pub is_required: Option<bool>,
    pub sort_order: Option<i32>,
    pub options: Option<Vec<ModifierOptionInput>>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct ProductModifierGroupLink {
    pub product_id: String,
    pub group_id: String,
    pub sort_order: i32,
}

#[derive(Debug, Serialize)]
pub struct PosMenuResponse {
    pub categories: Vec<Category>,
    pub products: Vec<ProductDetail>,
    pub modifier_groups: Vec<ModifierGroupDetail>,
}

fn default_true() -> bool {
    true
}

fn default_available() -> String {
    "available".to_string()
}

fn default_single() -> String {
    "single".to_string()
}
