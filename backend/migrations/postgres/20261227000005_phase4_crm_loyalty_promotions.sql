-- Phase 4: Khách hàng (CRM), Tích điểm & Hạng thành viên (Loyalty) & Khuyến mãi (PostgreSQL)
-- Lưu ý:
--   - Toàn bộ tiền tệ & điểm tích lũy dùng số nguyên BIGINT (hoặc INTEGER cho tỷ lệ cấu hình).
--   - Tuyệt đối không sửa 5 file migration cũ.

CREATE TABLE IF NOT EXISTS customers (
    id TEXT PRIMARY KEY NOT NULL,
    phone TEXT NOT NULL UNIQUE,
    full_name TEXT NOT NULL,
    birthday TEXT,
    notes TEXT NOT NULL DEFAULT '',
    tier TEXT NOT NULL DEFAULT 'member' CHECK (tier IN ('member', 'silver', 'gold')),
    points_balance BIGINT NOT NULL DEFAULT 0 CHECK (points_balance >= 0),
    lifetime_points BIGINT NOT NULL DEFAULT 0 CHECK (lifetime_points >= 0),
    total_spent BIGINT NOT NULL DEFAULT 0 CHECK (total_spent >= 0),
    visit_count INTEGER NOT NULL DEFAULT 0 CHECK (visit_count >= 0),
    last_visit_at TIMESTAMPTZ,
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    created_at TIMESTAMPTZ NOT NULL,
    updated_at TIMESTAMPTZ NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_customers_tier ON customers (tier);
CREATE INDEX IF NOT EXISTS idx_customers_is_active ON customers (is_active);
CREATE INDEX IF NOT EXISTS idx_customers_full_name ON customers (full_name);

CREATE TABLE IF NOT EXISTS loyalty_transactions (
    id TEXT PRIMARY KEY NOT NULL,
    customer_id TEXT NOT NULL REFERENCES customers (id) ON DELETE RESTRICT,
    order_id TEXT REFERENCES orders (id) ON DELETE SET NULL,
    tx_type TEXT NOT NULL CHECK (tx_type IN (
        'earn', 'redeem', 'refund_clawback', 'refund_restore', 'manual_adjust'
    )),
    points_delta BIGINT NOT NULL,
    balance_after BIGINT NOT NULL CHECK (balance_after >= 0),
    note TEXT NOT NULL DEFAULT '',
    created_by TEXT REFERENCES users (id) ON DELETE SET NULL,
    created_at TIMESTAMPTZ NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_loyalty_tx_customer_id ON loyalty_transactions (customer_id);
CREATE INDEX IF NOT EXISTS idx_loyalty_tx_order_id ON loyalty_transactions (order_id);
CREATE INDEX IF NOT EXISTS idx_loyalty_tx_created_at ON loyalty_transactions (created_at DESC);

CREATE TABLE IF NOT EXISTS promotions (
    id TEXT PRIMARY KEY NOT NULL,
    code TEXT UNIQUE,
    name TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    promo_type TEXT NOT NULL CHECK (promo_type IN ('voucher', 'happy_hour', 'combo')),
    discount_type TEXT NOT NULL CHECK (discount_type IN ('percent', 'fixed')),
    discount_value BIGINT NOT NULL CHECK (discount_value > 0),
    max_discount_amount BIGINT CHECK (max_discount_amount IS NULL OR max_discount_amount >= 0),
    min_order_amount BIGINT NOT NULL DEFAULT 0 CHECK (min_order_amount >= 0),
    happy_hour_start TEXT,
    happy_hour_end TEXT,
    combo_items_json TEXT NOT NULL DEFAULT '[]',
    start_at TIMESTAMPTZ,
    end_at TIMESTAMPTZ,
    usage_limit INTEGER CHECK (usage_limit IS NULL OR usage_limit > 0),
    usage_count INTEGER NOT NULL DEFAULT 0 CHECK (usage_count >= 0),
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    created_at TIMESTAMPTZ NOT NULL,
    updated_at TIMESTAMPTZ NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_promotions_promo_type ON promotions (promo_type);
CREATE INDEX IF NOT EXISTS idx_promotions_is_active ON promotions (is_active);

-- Mở rộng bảng orders (backward-compatible defaults cho Phase 0–3)
ALTER TABLE orders ADD COLUMN IF NOT EXISTS customer_id TEXT REFERENCES customers (id) ON DELETE SET NULL;
ALTER TABLE orders ADD COLUMN IF NOT EXISTS promotion_id TEXT REFERENCES promotions (id) ON DELETE SET NULL;
ALTER TABLE orders ADD COLUMN IF NOT EXISTS promotion_code_snapshot TEXT;
ALTER TABLE orders ADD COLUMN IF NOT EXISTS promotion_discount_amount BIGINT NOT NULL DEFAULT 0;
ALTER TABLE orders ADD COLUMN IF NOT EXISTS points_redeemed BIGINT NOT NULL DEFAULT 0;
ALTER TABLE orders ADD COLUMN IF NOT EXISTS points_discount_amount BIGINT NOT NULL DEFAULT 0;
ALTER TABLE orders ADD COLUMN IF NOT EXISTS points_earned BIGINT NOT NULL DEFAULT 0;

CREATE INDEX IF NOT EXISTS idx_orders_customer_id ON orders (customer_id);
CREATE INDEX IF NOT EXISTS idx_orders_promotion_id ON orders (promotion_id);

-- Mở rộng bảng store_settings cho chính sách tích điểm & hạng thành viên
ALTER TABLE store_settings ADD COLUMN IF NOT EXISTS loyalty_earn_vnd_per_point INTEGER NOT NULL DEFAULT 10000;
ALTER TABLE store_settings ADD COLUMN IF NOT EXISTS loyalty_redeem_vnd_per_point INTEGER NOT NULL DEFAULT 1000;
ALTER TABLE store_settings ADD COLUMN IF NOT EXISTS loyalty_silver_threshold BIGINT NOT NULL DEFAULT 2000000;
ALTER TABLE store_settings ADD COLUMN IF NOT EXISTS loyalty_gold_threshold BIGINT NOT NULL DEFAULT 5000000;
