-- Phase 2: Quầy Pha chế Realtime (KDS) & Quản lý Ca / Kiểm đếm Mệnh giá VNĐ / Bàn giao Ca (SQLite)
-- Lưu ý: Toàn bộ cột tiền tệ dùng INTEGER (đơn vị VNĐ). Tuyệt đối không sửa các file migration cũ.

CREATE TABLE IF NOT EXISTS shifts (
    id TEXT PRIMARY KEY NOT NULL,
    shift_code TEXT NOT NULL UNIQUE,
    status TEXT NOT NULL DEFAULT 'open' CHECK (status IN ('open', 'closed')),
    opened_by TEXT NOT NULL REFERENCES users (id) ON DELETE RESTRICT,
    opened_at TEXT NOT NULL,
    opening_float INTEGER NOT NULL DEFAULT 0 CHECK (opening_float >= 0),
    previous_shift_id TEXT REFERENCES shifts (id) ON DELETE SET NULL,
    opening_note TEXT NOT NULL DEFAULT '',
    closed_by TEXT REFERENCES users (id) ON DELETE SET NULL,
    closed_at TEXT,
    expected_cash INTEGER NOT NULL DEFAULT 0,
    actual_cash INTEGER,
    cash_variance INTEGER,
    variance_reason TEXT NOT NULL DEFAULT '',
    cash_denominations_json TEXT NOT NULL DEFAULT '{}',
    cash_dropped_to_safe INTEGER NOT NULL DEFAULT 0 CHECK (cash_dropped_to_safe >= 0),
    next_shift_float INTEGER NOT NULL DEFAULT 0 CHECK (next_shift_float >= 0),
    handover_to_user_id TEXT REFERENCES users (id) ON DELETE SET NULL,
    handover_verified_at TEXT,
    total_orders_count INTEGER NOT NULL DEFAULT 0,
    total_cash_sales INTEGER NOT NULL DEFAULT 0,
    total_cash_refunds INTEGER NOT NULL DEFAULT 0,
    total_bank_transfer INTEGER NOT NULL DEFAULT 0,
    total_card_sales INTEGER NOT NULL DEFAULT 0,
    total_ewallet_sales INTEGER NOT NULL DEFAULT 0,
    total_cash_in INTEGER NOT NULL DEFAULT 0,
    total_cash_out INTEGER NOT NULL DEFAULT 0,
    total_cash_drop INTEGER NOT NULL DEFAULT 0,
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
    amount INTEGER NOT NULL CHECK (amount > 0),
    reason TEXT NOT NULL,
    created_by TEXT NOT NULL REFERENCES users (id) ON DELETE RESTRICT,
    approved_by TEXT REFERENCES users (id) ON DELETE SET NULL,
    created_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_cash_movements_shift_id ON cash_movements (shift_id);
CREATE INDEX IF NOT EXISTS idx_cash_movements_type ON cash_movements (movement_type);
CREATE INDEX IF NOT EXISTS idx_cash_movements_created_at ON cash_movements (created_at DESC);

ALTER TABLE order_items ADD COLUMN kitchen_updated_at TEXT;

CREATE INDEX IF NOT EXISTS idx_order_items_kitchen_status ON order_items (kitchen_status);
CREATE INDEX IF NOT EXISTS idx_order_items_kitchen_updated_at ON order_items (kitchen_updated_at DESC);
CREATE INDEX IF NOT EXISTS idx_payments_shift_id ON payments (shift_id);
CREATE INDEX IF NOT EXISTS idx_cash_ledger_shift_id ON cash_ledger (shift_id);
