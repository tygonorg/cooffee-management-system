-- Phase 5: Quản lý Tài chính (Sổ quỹ Đa tài khoản, Định phí/Biến phí, P&L & Điểm hòa vốn) & Nhân sự / Chấm công (PostgreSQL)
-- Lưu ý:
--   - Toàn bộ tiền tệ dùng số nguyên BIGINT (VNĐ).
--   - Tuyệt đối không sửa 6 file migration cũ.

CREATE TABLE IF NOT EXISTS fund_accounts (
    id TEXT PRIMARY KEY NOT NULL,
    code TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    account_type TEXT NOT NULL CHECK (account_type IN (
        'cash_drawer', 'main_cash', 'bank_account', 'ewallet'
    )),
    opening_balance BIGINT NOT NULL DEFAULT 0,
    current_balance BIGINT NOT NULL DEFAULT 0,
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    notes TEXT NOT NULL DEFAULT '',
    created_at TIMESTAMPTZ NOT NULL,
    updated_at TIMESTAMPTZ NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_fund_accounts_type ON fund_accounts (account_type);
CREATE INDEX IF NOT EXISTS idx_fund_accounts_is_active ON fund_accounts (is_active);

CREATE TABLE IF NOT EXISTS financial_transactions (
    id TEXT PRIMARY KEY NOT NULL,
    fund_account_id TEXT NOT NULL REFERENCES fund_accounts (id) ON DELETE RESTRICT,
    tx_type TEXT NOT NULL CHECK (tx_type IN (
        'inflow', 'outflow', 'transfer_in', 'transfer_out'
    )),
    category TEXT NOT NULL CHECK (category IN (
        'pos_bank_sale', 'pos_card_sale', 'pos_ewallet_sale', 'pos_refund',
        'shift_cash_drop', 'supplier_payment', 'operating_expense',
        'manual_in', 'manual_out', 'fund_transfer'
    )),
    amount BIGINT NOT NULL CHECK (amount > 0),
    balance_after BIGINT NOT NULL,
    reference_type TEXT,
    reference_id TEXT,
    note TEXT NOT NULL DEFAULT '',
    tx_date TEXT NOT NULL,
    created_by TEXT REFERENCES users (id) ON DELETE SET NULL,
    created_at TIMESTAMPTZ NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_fin_tx_fund_account_id ON financial_transactions (fund_account_id);
CREATE INDEX IF NOT EXISTS idx_fin_tx_tx_date ON financial_transactions (tx_date);
CREATE INDEX IF NOT EXISTS idx_fin_tx_category ON financial_transactions (category);
CREATE INDEX IF NOT EXISTS idx_fin_tx_tx_type ON financial_transactions (tx_type);
CREATE INDEX IF NOT EXISTS idx_fin_tx_created_at ON financial_transactions (created_at DESC);

CREATE TABLE IF NOT EXISTS expense_categories (
    id TEXT PRIMARY KEY NOT NULL,
    code TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    cost_type TEXT NOT NULL CHECK (cost_type IN ('fixed', 'variable')),
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    sort_order INTEGER NOT NULL DEFAULT 0,
    created_at TIMESTAMPTZ NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_expense_categories_cost_type ON expense_categories (cost_type);

CREATE TABLE IF NOT EXISTS expenses (
    id TEXT PRIMARY KEY NOT NULL,
    expense_code TEXT NOT NULL UNIQUE,
    category_id TEXT NOT NULL REFERENCES expense_categories (id) ON DELETE RESTRICT,
    fund_account_id TEXT REFERENCES fund_accounts (id) ON DELETE SET NULL,
    title TEXT NOT NULL,
    amount BIGINT NOT NULL CHECK (amount > 0),
    cost_type TEXT NOT NULL CHECK (cost_type IN ('fixed', 'variable')),
    expense_date TEXT NOT NULL,
    is_recurring BOOLEAN NOT NULL DEFAULT FALSE,
    recurrence_day INTEGER CHECK (recurrence_day IS NULL OR (recurrence_day >= 1 AND recurrence_day <= 28)),
    amortize_months INTEGER NOT NULL DEFAULT 1 CHECK (amortize_months >= 1),
    note TEXT NOT NULL DEFAULT '',
    created_by TEXT REFERENCES users (id) ON DELETE SET NULL,
    created_at TIMESTAMPTZ NOT NULL,
    updated_at TIMESTAMPTZ NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_expenses_category_id ON expenses (category_id);
CREATE INDEX IF NOT EXISTS idx_expenses_cost_type ON expenses (cost_type);
CREATE INDEX IF NOT EXISTS idx_expenses_expense_date ON expenses (expense_date);
CREATE INDEX IF NOT EXISTS idx_expenses_fund_account_id ON expenses (fund_account_id);

CREATE TABLE IF NOT EXISTS staff_profiles (
    user_id TEXT PRIMARY KEY NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    employment_type TEXT NOT NULL DEFAULT 'full_time' CHECK (employment_type IN ('full_time', 'part_time')),
    hourly_rate BIGINT NOT NULL DEFAULT 0 CHECK (hourly_rate >= 0),
    monthly_salary BIGINT NOT NULL DEFAULT 0 CHECK (monthly_salary >= 0),
    monthly_allowance BIGINT NOT NULL DEFAULT 0 CHECK (monthly_allowance >= 0),
    standard_hours_per_month INTEGER NOT NULL DEFAULT 208 CHECK (standard_hours_per_month > 0),
    bank_info TEXT NOT NULL DEFAULT '',
    notes TEXT NOT NULL DEFAULT '',
    updated_at TIMESTAMPTZ NOT NULL
);

CREATE TABLE IF NOT EXISTS work_schedules (
    id TEXT PRIMARY KEY NOT NULL,
    user_id TEXT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    work_date TEXT NOT NULL,
    shift_name TEXT NOT NULL CHECK (shift_name IN ('morning', 'afternoon', 'evening', 'full')),
    start_time TEXT NOT NULL,
    end_time TEXT NOT NULL,
    note TEXT NOT NULL DEFAULT '',
    created_by TEXT REFERENCES users (id) ON DELETE SET NULL,
    created_at TIMESTAMPTZ NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_work_schedules_user_id ON work_schedules (user_id);
CREATE INDEX IF NOT EXISTS idx_work_schedules_work_date ON work_schedules (work_date);

CREATE TABLE IF NOT EXISTS attendances (
    id TEXT PRIMARY KEY NOT NULL,
    user_id TEXT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    work_date TEXT NOT NULL,
    clock_in_at TIMESTAMPTZ NOT NULL,
    clock_out_at TIMESTAMPTZ,
    worked_minutes INTEGER NOT NULL DEFAULT 0 CHECK (worked_minutes >= 0),
    clock_in_method TEXT NOT NULL DEFAULT 'web' CHECK (clock_in_method IN ('pin', 'web')),
    note TEXT NOT NULL DEFAULT '',
    created_at TIMESTAMPTZ NOT NULL,
    updated_at TIMESTAMPTZ NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_attendances_user_id ON attendances (user_id);
CREATE INDEX IF NOT EXISTS idx_attendances_work_date ON attendances (work_date);
CREATE INDEX IF NOT EXISTS idx_attendances_clock_out_at ON attendances (clock_out_at);
