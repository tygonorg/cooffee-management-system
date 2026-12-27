use chrono::Utc;

use crate::{
    db::DbPool,
    error::{AppError, AppResult},
    models::{StoreSettings, UpdateStoreSettingsRequest, VALID_PAPER_WIDTHS},
};

impl DbPool {
    pub async fn seed_default_settings_if_empty(&self, default_timezone: &str) -> AppResult<bool> {
        let count: i64 = match self {
            Self::Sqlite(pool) => {
                sqlx::query_scalar("SELECT CAST(COUNT(*) AS BIGINT) FROM store_settings")
                    .fetch_one(pool)
                    .await?
            }
            Self::Postgres(pool) => {
                sqlx::query_scalar("SELECT CAST(COUNT(*) AS BIGINT) FROM store_settings")
                    .fetch_one(pool)
                    .await?
            }
        };

        if count > 0 {
            return Ok(false);
        }

        let now = Utc::now();
        let settings = StoreSettings {
            id: 1,
            store_name: "Cà Phê Mộc — Flagship".to_string(),
            address: "123 Nguyễn Huệ, Quận 1, TP. Hồ Chí Minh".to_string(),
            phone: "0901 234 567".to_string(),
            bank_bin: "970422".to_string(),
            bank_account_no: "0901234567".to_string(),
            bank_account_name: "NGUYEN MINH QUAN".to_string(),
            vat_percent: 0,
            receipt_paper_width: "80mm".to_string(),
            receipt_footer: "Cảm ơn quý khách đã ghé thăm! Hẹn gặp lại.".to_string(),
            timezone: default_timezone.to_string(),
            loyalty_earn_vnd_per_point: 10_000,
            loyalty_redeem_vnd_per_point: 1_000,
            loyalty_silver_threshold: 2_000_000,
            loyalty_gold_threshold: 5_000_000,
            updated_at: now,
        };

        self.save_store_settings(&settings).await?;
        tracing::info!("Đã khởi tạo cấu hình quán mặc định tiếng Việt");
        Ok(true)
    }

    pub async fn get_store_settings(&self, default_timezone: &str) -> AppResult<StoreSettings> {
        let row = match self {
            Self::Sqlite(pool) => {
                sqlx::query_as::<_, StoreSettings>(
                    "SELECT id, store_name, address, phone, bank_bin, bank_account_no, bank_account_name,
                            vat_percent, receipt_paper_width, receipt_footer, timezone,
                            loyalty_earn_vnd_per_point, loyalty_redeem_vnd_per_point,
                            loyalty_silver_threshold, loyalty_gold_threshold, updated_at
                     FROM store_settings WHERE id = 1",
                )
                .fetch_optional(pool)
                .await?
            }
            Self::Postgres(pool) => {
                sqlx::query_as::<_, StoreSettings>(
                    "SELECT id, store_name, address, phone, bank_bin, bank_account_no, bank_account_name,
                            vat_percent, receipt_paper_width, receipt_footer, timezone,
                            loyalty_earn_vnd_per_point, loyalty_redeem_vnd_per_point,
                            loyalty_silver_threshold, loyalty_gold_threshold, updated_at
                     FROM store_settings WHERE id = 1",
                )
                .fetch_optional(pool)
                .await?
            }
        };

        if let Some(settings) = row {
            return Ok(settings);
        }

        // Return a clean default object without silently mutating DB when SEED_DEMO_DATA=false
        Ok(StoreSettings {
            id: 1,
            store_name: "Quán Cà Phê".to_string(),
            address: String::new(),
            phone: String::new(),
            bank_bin: String::new(),
            bank_account_no: String::new(),
            bank_account_name: String::new(),
            vat_percent: 0,
            receipt_paper_width: "80mm".to_string(),
            receipt_footer: "Cảm ơn quý khách đã ghé thăm!".to_string(),
            timezone: default_timezone.to_string(),
            loyalty_earn_vnd_per_point: 10_000,
            loyalty_redeem_vnd_per_point: 1_000,
            loyalty_silver_threshold: 2_000_000,
            loyalty_gold_threshold: 5_000_000,
            updated_at: Utc::now(),
        })
    }

    pub async fn update_store_settings(
        &self,
        req: UpdateStoreSettingsRequest,
    ) -> AppResult<StoreSettings> {
        let existing = self.get_store_settings(&req.timezone).await?;
        let store_name = req.store_name.trim().to_string();
        if store_name.is_empty() {
            return Err(AppError::BadRequest(
                "Tên quán không được để trống.".to_string(),
            ));
        }
        if !(0..=100).contains(&req.vat_percent) {
            return Err(AppError::BadRequest(
                "Thuế VAT phải nằm trong khoảng 0% đến 100%.".to_string(),
            ));
        }
        let paper_width = req.receipt_paper_width.trim().to_string();
        if !VALID_PAPER_WIDTHS.contains(&paper_width.as_str()) {
            return Err(AppError::BadRequest(
                "Khổ giấy in bill chỉ hỗ trợ '80mm' hoặc '58mm'.".to_string(),
            ));
        }
        let timezone = req.timezone.trim().to_string();
        if timezone.is_empty() {
            return Err(AppError::BadRequest(
                "Múi giờ không được để trống.".to_string(),
            ));
        }
        let bank_bin = req.bank_bin.trim().to_string();
        if !bank_bin.is_empty() && !bank_bin.chars().all(|c| c.is_ascii_digit()) {
            return Err(AppError::BadRequest(
                "Mã BIN ngân hàng VietQR chỉ gồm chữ số (VD: 970422).".to_string(),
            ));
        }

        let loyalty_earn = req
            .loyalty_earn_vnd_per_point
            .unwrap_or(existing.loyalty_earn_vnd_per_point);
        if loyalty_earn < 0 {
            return Err(AppError::BadRequest(
                "Mức chi tiêu để tích 1 điểm không được âm.".to_string(),
            ));
        }
        let loyalty_redeem = req
            .loyalty_redeem_vnd_per_point
            .unwrap_or(existing.loyalty_redeem_vnd_per_point);
        if loyalty_redeem < 0 {
            return Err(AppError::BadRequest(
                "Giá trị quy đổi 1 điểm sang VNĐ không được âm.".to_string(),
            ));
        }
        let silver_threshold = req
            .loyalty_silver_threshold
            .unwrap_or(existing.loyalty_silver_threshold);
        let gold_threshold = req
            .loyalty_gold_threshold
            .unwrap_or(existing.loyalty_gold_threshold);
        if silver_threshold < 0 || gold_threshold < 0 {
            return Err(AppError::BadRequest(
                "Ngưỡng chi tiêu lên hạng Bạc / Vàng không được âm.".to_string(),
            ));
        }
        if gold_threshold < silver_threshold {
            return Err(AppError::BadRequest(
                "Ngưỡng hạng Vàng phải lớn hơn hoặc bằng ngưỡng hạng Bạc.".to_string(),
            ));
        }

        let settings = StoreSettings {
            id: 1,
            store_name,
            address: req.address.trim().to_string(),
            phone: req.phone.trim().to_string(),
            bank_bin,
            bank_account_no: req.bank_account_no.trim().replace(' ', ""),
            bank_account_name: req.bank_account_name.trim().to_uppercase(),
            vat_percent: req.vat_percent,
            receipt_paper_width: paper_width,
            receipt_footer: req.receipt_footer.trim().to_string(),
            timezone,
            loyalty_earn_vnd_per_point: loyalty_earn,
            loyalty_redeem_vnd_per_point: loyalty_redeem,
            loyalty_silver_threshold: silver_threshold,
            loyalty_gold_threshold: gold_threshold,
            updated_at: Utc::now(),
        };

        self.save_store_settings(&settings).await?;
        Ok(settings)
    }

    async fn save_store_settings(&self, s: &StoreSettings) -> AppResult<()> {
        match self {
            Self::Sqlite(pool) => {
                sqlx::query(
                    "INSERT INTO store_settings (
                        id, store_name, address, phone, bank_bin, bank_account_no, bank_account_name,
                        vat_percent, receipt_paper_width, receipt_footer, timezone,
                        loyalty_earn_vnd_per_point, loyalty_redeem_vnd_per_point,
                        loyalty_silver_threshold, loyalty_gold_threshold, updated_at
                    ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
                    ON CONFLICT(id) DO UPDATE SET
                        store_name = excluded.store_name,
                        address = excluded.address,
                        phone = excluded.phone,
                        bank_bin = excluded.bank_bin,
                        bank_account_no = excluded.bank_account_no,
                        bank_account_name = excluded.bank_account_name,
                        vat_percent = excluded.vat_percent,
                        receipt_paper_width = excluded.receipt_paper_width,
                        receipt_footer = excluded.receipt_footer,
                        timezone = excluded.timezone,
                        loyalty_earn_vnd_per_point = excluded.loyalty_earn_vnd_per_point,
                        loyalty_redeem_vnd_per_point = excluded.loyalty_redeem_vnd_per_point,
                        loyalty_silver_threshold = excluded.loyalty_silver_threshold,
                        loyalty_gold_threshold = excluded.loyalty_gold_threshold,
                        updated_at = excluded.updated_at",
                )
                .bind(s.id)
                .bind(&s.store_name)
                .bind(&s.address)
                .bind(&s.phone)
                .bind(&s.bank_bin)
                .bind(&s.bank_account_no)
                .bind(&s.bank_account_name)
                .bind(s.vat_percent)
                .bind(&s.receipt_paper_width)
                .bind(&s.receipt_footer)
                .bind(&s.timezone)
                .bind(s.loyalty_earn_vnd_per_point)
                .bind(s.loyalty_redeem_vnd_per_point)
                .bind(s.loyalty_silver_threshold)
                .bind(s.loyalty_gold_threshold)
                .bind(s.updated_at)
                .execute(pool)
                .await?;
            }
            Self::Postgres(pool) => {
                sqlx::query(
                    "INSERT INTO store_settings (
                        id, store_name, address, phone, bank_bin, bank_account_no, bank_account_name,
                        vat_percent, receipt_paper_width, receipt_footer, timezone,
                        loyalty_earn_vnd_per_point, loyalty_redeem_vnd_per_point,
                        loyalty_silver_threshold, loyalty_gold_threshold, updated_at
                    ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16)
                    ON CONFLICT(id) DO UPDATE SET
                        store_name = EXCLUDED.store_name,
                        address = EXCLUDED.address,
                        phone = EXCLUDED.phone,
                        bank_bin = EXCLUDED.bank_bin,
                        bank_account_no = EXCLUDED.bank_account_no,
                        bank_account_name = EXCLUDED.bank_account_name,
                        vat_percent = EXCLUDED.vat_percent,
                        receipt_paper_width = EXCLUDED.receipt_paper_width,
                        receipt_footer = EXCLUDED.receipt_footer,
                        timezone = EXCLUDED.timezone,
                        loyalty_earn_vnd_per_point = EXCLUDED.loyalty_earn_vnd_per_point,
                        loyalty_redeem_vnd_per_point = EXCLUDED.loyalty_redeem_vnd_per_point,
                        loyalty_silver_threshold = EXCLUDED.loyalty_silver_threshold,
                        loyalty_gold_threshold = EXCLUDED.loyalty_gold_threshold,
                        updated_at = EXCLUDED.updated_at",
                )
                .bind(s.id)
                .bind(&s.store_name)
                .bind(&s.address)
                .bind(&s.phone)
                .bind(&s.bank_bin)
                .bind(&s.bank_account_no)
                .bind(&s.bank_account_name)
                .bind(s.vat_percent)
                .bind(&s.receipt_paper_width)
                .bind(&s.receipt_footer)
                .bind(&s.timezone)
                .bind(s.loyalty_earn_vnd_per_point)
                .bind(s.loyalty_redeem_vnd_per_point)
                .bind(s.loyalty_silver_threshold)
                .bind(s.loyalty_gold_threshold)
                .bind(s.updated_at)
                .execute(pool)
                .await?;
            }
        }
        Ok(())
    }
}
