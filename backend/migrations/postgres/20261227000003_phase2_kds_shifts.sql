-- Phase 2: Quầy Pha chế Realtime (KDS) & Quản lý Ca / Kiểm đếm Mệnh giá VNĐ / Bàn giao Ca (PostgreSQL)
-- Lưu ý: Toàn bộ cột tiền tệ dùng BIGINT (đơn vị VNĐ). Tuyệt đối không sửa các file migration cũ.

CREATE TABLE IF NOT EXISTS shifts (
    id TEXT PRIMARY KEY NOT NULL,
    shift_code TEXT NOT NULL UNIQUE,
    status TEXT NOT NULL DEFAULT 'open' CHECK (status IN ('open', 'closed')),
    opened_by TEXT NOT NULL REFERENCES users (id) ON DELETE RESTRICT,
    opened_at TIMESTAMPTZ NOT NULL,
    opening_float BIGINT NOT NULL DEFAULT 0 CHECK (opening_float >= 0),
    previous_shift_id TEXT REFERENCES shifts (id) ON DELETE SET NULL,
    opening_note TEXT NOT NULL DEFAULT '',
    closed_by TEXT REFERENCES users (id) ON DELETE SET NULL,
    closed_at TIMESTAMPTZ,
    expected_cash BIGINT NOT NULL DEFAULT 0,
    actual_cash BIGINT,
    cash_variance BIGINT,
    variance_reason TEXT NOT NULL DEFAULT '',
    cash_denominations_json TEXT NOT NULL DEFAULT '{}',
    cash_dropped_to_safe BIGINT NOT NULL DEFAULT 0 CHECK (cash_dropped_to_safe >= 0),
    next_shift_float BIGINT NOT NULL DEFAULT 0 CHECK (next_shift_float >= 0),
    handover_to_user_id TEXT REFERENCES users (id) ON DELETE SET NULL,
    handover_verified_at TIMESTAMPTZ,
    total_orders_count INTEGER NOT NULL DEFAULT 0,
    total_cash_sales BIGINT NOT NULL DEFAULT 0,
    total_cash_refunds BIGINT NOT NULL DEFAULT 0,
    total_bank_transfer BIGINT NOT NULL DEFAULT 0,
    total_card_sales BIGINT NOT NULL DEFAULT 0,
    total_ewallet_sales BIGINT NOT NULL DEFAULT 0,
    total_cash_in BIGINT NOT NULL DEFAULT 0,
    total_cash_out BIGINT NOT NULL DEFAULT 0,
    total_cash_drop BIGINT NOT NULL DEFAULT 0,
    closing_note TEXT NOT NULL DEFAULT ''
);

CREATE INDEX IF NOT EXISTS idx_shifts_status ON shifts (status);
CREATE INDEX IF NOT EXISTS idx_shifts_opened_at ON shifts (opened_at DESC);
CREATE INDEX IF NOT EXISTS idx_shifts_opened_by ON shifts (opened_by);
CREATE UNIQUE INDEX IF NOT EXISTS idx_shifts_single_open ON shifts (status) WHERE status = 'open';

CREATE TABLE IF NOT EXISTS cash_movements (
    id TEXT PRIMARY KEY NOT NULL,
    shift_id TEXT NOT NULL REFERENCES shifts (id) ON DELETE RESTRICT,
    movement_type TEXT NOT NULL CHECK (movement_type IN ('cash_in', 'cash_out', 'cash_drop')),
    amount BIGINT NOT NULL CHECK (amount > 0),
    reason TEXT NOT NULL,
    created_by TEXT NOT NULL REFERENCES users (id) ON DELETE RESTRICT,
    approved_by TEXT REFERENCES users (id) ON DELETE SET NULL,
    created_at TIMESTAMPTZ NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_cash_movements_shift_id ON cash_movements (shift_id);
CREATE INDEX IF NOT EXISTS idx_cash_movements_type ON cash_movements (movement_type);
CREATE INDEX IF NOT EXISTS idx_cash_movements_created_at ON cash_movements (created_at DESC);

ALTER TABLE order_items ADD COLUMN IF NOT EXISTS kitchen_updated_at TIMESTAMPTZ;

CREATE INDEX IF NOT EXISTS idx_order_items_kitchen_status ON order_items (kitchen_status);
CREATE INDEX IF NOT EXISTS idx_order_items_kitchen_updated_at ON order_items (kitchen_updated_at DESC);
CREATE INDEX IF NOT EXISTS idx_payments_shift_id ON payments (shift_id);
CREATE INDEX IF NOT EXISTS idx_cash_ledger_shift_id ON cash_ledger (shift_id);
