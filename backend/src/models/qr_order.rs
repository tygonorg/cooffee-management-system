use chrono::{DateTime, Utc};
use rand::{RngCore, rngs::OsRng};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;

use crate::{
    error::{AppError, AppResult},
    models::{OrderDetail, OrderItemInput},
};

pub const VALID_QR_REQUEST_STATUSES: [&str; 3] = ["pending", "approved", "rejected"];

pub fn validate_qr_request_status(status: &str) -> AppResult<String> {
    let normalized = status.trim().to_lowercase();
    if VALID_QR_REQUEST_STATUSES.contains(&normalized.as_str()) {
        Ok(normalized)
    } else {
        Err(AppError::BadRequest(
            "Trạng thái yêu cầu QR không hợp lệ. Chỉ chấp nhận: pending, approved, rejected."
                .to_string(),
        ))
    }
}

/// Cryptographically random, URL-safe 32-char lowercase hex token (128 bits of entropy).
pub fn generate_qr_token() -> String {
    let mut bytes = [0u8; 16];
    OsRng.fill_bytes(&mut bytes);
    let mut out = String::with_capacity(32);
    for b in bytes {
        out.push_str(&format!("{:02x}", b));
    }
    out
}

#[derive(Debug, Clone, Serialize)]
pub struct PublicStoreInfo {
    pub store_name: String,
    pub address: String,
    pub phone: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct PublicTableInfo {
    pub id: String,
    pub name: String,
    pub zone_name: String,
    pub capacity: i32,
}

#[derive(Debug, Clone, Serialize)]
pub struct PublicCategoryInfo {
    pub id: String,
    pub name: String,
    pub description: String,
    pub sort_order: i32,
}

#[derive(Debug, Clone, Serialize)]
pub struct PublicVariantInfo {
    pub id: String,
    pub name: String,
    pub price_adjustment: i64,
    pub is_default: bool,
    pub sort_order: i32,
}

#[derive(Debug, Clone, Serialize)]
pub struct PublicModifierOptionInfo {
    pub id: String,
    pub name: String,
    pub price_adjustment: i64,
    pub sort_order: i32,
}

#[derive(Debug, Clone, Serialize)]
pub struct PublicModifierGroupInfo {
    pub id: String,
    pub name: String,
    pub selection_type: String,
    pub is_required: bool,
    pub sort_order: i32,
    pub options: Vec<PublicModifierOptionInfo>,
}

/// Strictly public menu item — never exposes internal cost, recipes, stock, or users.
#[derive(Debug, Clone, Serialize)]
pub struct PublicProductInfo {
    pub id: String,
    pub category_id: String,
    pub category_name: String,
    pub name: String,
    pub description: String,
    pub base_price: i64,
    pub image_url: String,
    pub sort_order: i32,
    pub variants: Vec<PublicVariantInfo>,
    pub modifier_group_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PublicQrMenuResponse {
    pub store: PublicStoreInfo,
    pub table: PublicTableInfo,
    pub categories: Vec<PublicCategoryInfo>,
    pub products: Vec<PublicProductInfo>,
    pub modifier_groups: Vec<PublicModifierGroupInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QrOrderModifierSnapshot {
    pub modifier_option_id: String,
    pub group_name: String,
    pub option_name: String,
    pub price_adjustment: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QrOrderItemSnapshot {
    pub product_id: String,
    pub variant_id: Option<String>,
    pub product_name: String,
    pub variant_name: String,
    #[serde(default)]
    pub modifier_option_ids: Vec<String>,
    #[serde(default)]
    pub modifiers: Vec<QrOrderModifierSnapshot>,
    pub unit_price: i64,
    pub quantity: i32,
    pub line_total: i64,
    #[serde(default)]
    pub notes: String,
}

#[derive(Debug, Deserialize)]
pub struct SubmitPublicQrOrderRequest {
    #[serde(default)]
    pub customer_name: String,
    #[serde(default)]
    pub customer_phone: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub items: Vec<OrderItemInput>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PublicQrOrderStatusResponse {
    pub id: String,
    pub request_code: String,
    pub table_name: String,
    pub zone_name: String,
    pub status: String,
    pub customer_name: String,
    pub customer_phone: String,
    pub notes: String,
    pub items: Vec<QrOrderItemSnapshot>,
    pub estimated_total: i64,
    pub invoice_number: Option<String>,
    pub approved_order_status: Option<String>,
    pub reject_reason: String,
    pub reviewed_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, FromRow)]
pub struct QrOrderRequestRow {
    pub id: String,
    pub request_code: String,
    pub table_id: String,
    pub table_name: String,
    pub zone_name: String,
    pub customer_name: String,
    pub customer_phone: String,
    pub notes: String,
    pub status: String,
    pub items_json: String,
    pub estimated_total: i64,
    pub approved_order_id: Option<String>,
    pub approved_invoice_number: Option<String>,
    pub approved_order_status: Option<String>,
    pub reviewed_by: Option<String>,
    pub reviewed_by_name: Option<String>,
    pub reviewed_at: Option<DateTime<Utc>>,
    pub reject_reason: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct QrOrderRequestView {
    pub id: String,
    pub request_code: String,
    pub table_id: String,
    pub table_name: String,
    pub zone_name: String,
    pub customer_name: String,
    pub customer_phone: String,
    pub notes: String,
    pub status: String,
    pub items: Vec<QrOrderItemSnapshot>,
    pub estimated_total: i64,
    pub approved_order_id: Option<String>,
    pub approved_invoice_number: Option<String>,
    pub approved_order_status: Option<String>,
    pub reviewed_by: Option<String>,
    pub reviewed_by_name: Option<String>,
    pub reviewed_at: Option<DateTime<Utc>>,
    pub reject_reason: String,
    pub created_at: DateTime<Utc>,
}

impl From<QrOrderRequestRow> for QrOrderRequestView {
    fn from(r: QrOrderRequestRow) -> Self {
        let items: Vec<QrOrderItemSnapshot> =
            serde_json::from_str(&r.items_json).unwrap_or_default();
        Self {
            id: r.id,
            request_code: r.request_code,
            table_id: r.table_id,
            table_name: r.table_name,
            zone_name: r.zone_name,
            customer_name: r.customer_name,
            customer_phone: r.customer_phone,
            notes: r.notes,
            status: r.status,
            items,
            estimated_total: r.estimated_total,
            approved_order_id: r.approved_order_id,
            approved_invoice_number: r.approved_invoice_number,
            approved_order_status: r.approved_order_status,
            reviewed_by: r.reviewed_by,
            reviewed_by_name: r.reviewed_by_name,
            reviewed_at: r.reviewed_at,
            reject_reason: r.reject_reason,
            created_at: r.created_at,
        }
    }
}

#[derive(Debug, Deserialize, Default)]
pub struct ListQrOrdersQuery {
    pub status: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct RejectQrOrderRequest {
    pub reason: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ApproveQrOrderResponse {
    pub request: QrOrderRequestView,
    pub order: OrderDetail,
    pub created_new_order: bool,
}
