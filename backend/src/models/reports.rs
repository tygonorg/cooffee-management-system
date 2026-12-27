use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Deserialize, Default)]
pub struct ReportRangeQuery {
    pub from: Option<String>,
    pub to: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ExportCsvQuery {
    pub report: String,
    pub from: Option<String>,
    pub to: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MenuEngineeringItem {
    pub product_id: Option<String>,
    pub product_name: String,
    pub category_name: String,
    pub quantity_sold: i64,
    pub revenue: i64,
    pub total_cogs: i64,
    pub gross_profit: i64,
    pub avg_unit_price: i64,
    pub avg_unit_cost: i64,
    pub unit_margin: i64,
    pub margin_percent: f64,
    /// One of: "star", "plowhorse", "puzzle", "dog"
    pub quadrant: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct MenuEngineeringResponse {
    pub from: String,
    pub to: String,
    pub total_quantity_sold: i64,
    pub total_revenue: i64,
    pub total_gross_profit: i64,
    pub avg_quantity_threshold: f64,
    pub avg_unit_margin_threshold: f64,
    pub stars_count: i64,
    pub plowhorses_count: i64,
    pub puzzles_count: i64,
    pub dogs_count: i64,
    pub items: Vec<MenuEngineeringItem>,
}

#[derive(Debug, Clone, Serialize)]
pub struct HourlySalesPoint {
    pub hour: i32,
    pub label: String,
    pub order_count: i64,
    pub revenue: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct HourlySalesResponse {
    pub from: String,
    pub to: String,
    pub total_orders: i64,
    pub total_revenue: i64,
    pub peak_hour: Option<i32>,
    pub hours: Vec<HourlySalesPoint>,
}

#[derive(Debug, Clone, Serialize)]
pub struct StaffPerformanceItem {
    pub user_id: Option<String>,
    pub full_name: String,
    pub role: String,
    pub paid_orders_count: i64,
    pub total_revenue: i64,
    pub avg_order_value: i64,
    pub cancelled_orders_count: i64,
    pub refunded_orders_count: i64,
    pub refunded_amount: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct StaffPerformanceResponse {
    pub from: String,
    pub to: String,
    pub items: Vec<StaffPerformanceItem>,
}

/// Escapes a CSV cell according to RFC 4180 and neutralizes spreadsheet formula injection.
pub fn csv_escape(raw: &str) -> String {
    let trimmed_start = raw.trim_start();
    let is_numeric = !trimmed_start.is_empty()
        && trimmed_start
            .parse::<f64>()
            .map(|n| n.is_finite())
            .unwrap_or(false);
    let safe = if !is_numeric
        && raw
            .chars()
            .next()
            .map(|c| matches!(c, '=' | '+' | '-' | '@' | '\t' | '\r'))
            .unwrap_or(false)
    {
        format!("'{}", raw)
    } else {
        raw.to_string()
    };

    if safe.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", safe.replace('"', "\"\""))
    } else {
        safe
    }
}

pub fn csv_row(fields: &[String]) -> String {
    let mut line = fields
        .iter()
        .map(|f| csv_escape(f))
        .collect::<Vec<_>>()
        .join(",");
    line.push('\n');
    line
}
