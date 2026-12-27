-- Phase 6: QR Order tự gọi món tại bàn, Sao lưu DB & Production Hardening (PostgreSQL)
-- Lưu ý:
--   - Toàn bộ tiền tệ dùng số nguyên BIGINT (VNĐ).
--   - Tuyệt đối không sửa 7 file migration cũ.

ALTER TABLE cafe_tables ADD COLUMN IF NOT EXISTS qr_token TEXT;
CREATE UNIQUE INDEX IF NOT EXISTS idx_cafe_tables_qr_token ON cafe_tables (qr_token);

CREATE TABLE IF NOT EXISTS qr_order_requests (
    id TEXT PRIMARY KEY NOT NULL,
    request_code TEXT NOT NULL UNIQUE,
    table_id TEXT NOT NULL REFERENCES cafe_tables (id) ON DELETE CASCADE,
    customer_name TEXT NOT NULL DEFAULT '',
    customer_phone TEXT NOT NULL DEFAULT '',
    notes TEXT NOT NULL DEFAULT '',
    status TEXT NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'approved', 'rejected')),
    items_json TEXT NOT NULL,
    estimated_total BIGINT NOT NULL DEFAULT 0 CHECK (estimated_total >= 0),
    approved_order_id TEXT REFERENCES orders (id) ON DELETE SET NULL,
    reviewed_by TEXT REFERENCES users (id) ON DELETE SET NULL,
    reviewed_at TIMESTAMPTZ,
    reject_reason TEXT NOT NULL DEFAULT '',
    created_at TIMESTAMPTZ NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_qr_order_requests_table_id ON qr_order_requests (table_id);
CREATE INDEX IF NOT EXISTS idx_qr_order_requests_status ON qr_order_requests (status);
CREATE INDEX IF NOT EXISTS idx_qr_order_requests_created_at ON qr_order_requests (created_at DESC);

CREATE TABLE IF NOT EXISTS backup_records (
    id TEXT PRIMARY KEY NOT NULL,
    filename TEXT NOT NULL UNIQUE,
    driver TEXT NOT NULL CHECK (driver IN ('sqlite', 'postgres')),
    size_bytes BIGINT NOT NULL DEFAULT 0 CHECK (size_bytes >= 0),
    created_by TEXT REFERENCES users (id) ON DELETE SET NULL,
    note TEXT NOT NULL DEFAULT '',
    created_at TIMESTAMPTZ NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_backup_records_created_at ON backup_records (created_at DESC);
