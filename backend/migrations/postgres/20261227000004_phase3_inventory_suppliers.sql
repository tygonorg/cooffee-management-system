-- Phase 3: Kho Nguyên liệu, Động cơ Giá vốn (WAC + BOM Snapshot), Nhà cung cấp & Công nợ (PostgreSQL)
-- Lưu ý:
--   - Toàn bộ cột tiền tệ tổng (subtotal, total_amount, paid_amount, unit_price, line_total,
--     total_cost, variance_value, last_purchase_price, last_unit_price) dùng BIGINT (VNĐ).
--   - Định lượng vật lý (conversion_factor, current_stock, min_stock, quantity_required, ...)
--     và đơn giá vốn trên 1 đơn vị cơ sở (weighted_avg_cost, unit_cost_at_tx, unit_cost_snapshot)
--     dùng DOUBLE PRECISION để giữ độ chính xác cho nguyên liệu rẻ (đá, đường, nước, sữa).
--   - Tuyệt đối không sửa các file migration cũ.

CREATE TABLE IF NOT EXISTS suppliers (
    id TEXT PRIMARY KEY NOT NULL,
    code TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    contact_name TEXT NOT NULL DEFAULT '',
    phone TEXT NOT NULL DEFAULT '',
    email TEXT NOT NULL DEFAULT '',
    address TEXT NOT NULL DEFAULT '',
    bank_bin TEXT NOT NULL DEFAULT '',
    bank_account_no TEXT NOT NULL DEFAULT '',
    bank_account_name TEXT NOT NULL DEFAULT '',
    payment_term_days INTEGER NOT NULL DEFAULT 0 CHECK (payment_term_days >= 0),
    notes TEXT NOT NULL DEFAULT '',
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    created_at TIMESTAMPTZ NOT NULL,
    updated_at TIMESTAMPTZ NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_suppliers_is_active ON suppliers (is_active);
CREATE INDEX IF NOT EXISTS idx_suppliers_name ON suppliers (name);

CREATE TABLE IF NOT EXISTS ingredients (
    id TEXT PRIMARY KEY NOT NULL,
    sku TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    category TEXT NOT NULL DEFAULT '',
    base_unit TEXT NOT NULL,
    purchase_unit TEXT NOT NULL,
    conversion_factor DOUBLE PRECISION NOT NULL CHECK (conversion_factor > 0),
    current_stock DOUBLE PRECISION NOT NULL DEFAULT 0,
    min_stock DOUBLE PRECISION NOT NULL DEFAULT 0 CHECK (min_stock >= 0),
    weighted_avg_cost DOUBLE PRECISION NOT NULL DEFAULT 0 CHECK (weighted_avg_cost >= 0),
    last_purchase_price BIGINT NOT NULL DEFAULT 0 CHECK (last_purchase_price >= 0),
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    created_at TIMESTAMPTZ NOT NULL,
    updated_at TIMESTAMPTZ NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_ingredients_category ON ingredients (category);
CREATE INDEX IF NOT EXISTS idx_ingredients_is_active ON ingredients (is_active);
CREATE INDEX IF NOT EXISTS idx_ingredients_name ON ingredients (name);

CREATE TABLE IF NOT EXISTS supplier_ingredients (
    supplier_id TEXT NOT NULL REFERENCES suppliers (id) ON DELETE CASCADE,
    ingredient_id TEXT NOT NULL REFERENCES ingredients (id) ON DELETE CASCADE,
    last_unit_price BIGINT NOT NULL DEFAULT 0 CHECK (last_unit_price >= 0),
    lead_time_days INTEGER NOT NULL DEFAULT 1 CHECK (lead_time_days >= 0),
    notes TEXT NOT NULL DEFAULT '',
    updated_at TIMESTAMPTZ NOT NULL,
    PRIMARY KEY (supplier_id, ingredient_id)
);

CREATE INDEX IF NOT EXISTS idx_supplier_ingredients_ingredient_id ON supplier_ingredients (ingredient_id);

CREATE TABLE IF NOT EXISTS recipes (
    id TEXT PRIMARY KEY NOT NULL,
    product_id TEXT NOT NULL REFERENCES products (id) ON DELETE CASCADE,
    variant_id TEXT REFERENCES product_variants (id) ON DELETE CASCADE,
    ingredient_id TEXT NOT NULL REFERENCES ingredients (id) ON DELETE RESTRICT,
    quantity_required DOUBLE PRECISION NOT NULL CHECK (quantity_required > 0),
    notes TEXT NOT NULL DEFAULT '',
    created_at TIMESTAMPTZ NOT NULL,
    updated_at TIMESTAMPTZ NOT NULL
);

CREATE UNIQUE INDEX IF NOT EXISTS idx_recipes_prod_var_ing
    ON recipes (product_id, variant_id, ingredient_id) WHERE variant_id IS NOT NULL;
CREATE UNIQUE INDEX IF NOT EXISTS idx_recipes_prod_default_ing
    ON recipes (product_id, ingredient_id) WHERE variant_id IS NULL;
CREATE INDEX IF NOT EXISTS idx_recipes_product_id ON recipes (product_id);
CREATE INDEX IF NOT EXISTS idx_recipes_ingredient_id ON recipes (ingredient_id);

CREATE TABLE IF NOT EXISTS purchase_orders (
    id TEXT PRIMARY KEY NOT NULL,
    po_number TEXT NOT NULL UNIQUE,
    supplier_id TEXT NOT NULL REFERENCES suppliers (id) ON DELETE RESTRICT,
    status TEXT NOT NULL DEFAULT 'draft' CHECK (status IN ('draft', 'received', 'cancelled')),
    payment_status TEXT NOT NULL DEFAULT 'unpaid' CHECK (payment_status IN ('unpaid', 'partial', 'paid')),
    subtotal BIGINT NOT NULL DEFAULT 0 CHECK (subtotal >= 0),
    discount_amount BIGINT NOT NULL DEFAULT 0 CHECK (discount_amount >= 0),
    vat_amount BIGINT NOT NULL DEFAULT 0 CHECK (vat_amount >= 0),
    total_amount BIGINT NOT NULL DEFAULT 0 CHECK (total_amount >= 0),
    paid_amount BIGINT NOT NULL DEFAULT 0 CHECK (paid_amount >= 0),
    due_date TEXT,
    received_at TIMESTAMPTZ,
    notes TEXT NOT NULL DEFAULT '',
    created_by TEXT REFERENCES users (id) ON DELETE SET NULL,
    received_by TEXT REFERENCES users (id) ON DELETE SET NULL,
    created_at TIMESTAMPTZ NOT NULL,
    updated_at TIMESTAMPTZ NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_purchase_orders_supplier_id ON purchase_orders (supplier_id);
CREATE INDEX IF NOT EXISTS idx_purchase_orders_status ON purchase_orders (status);
CREATE INDEX IF NOT EXISTS idx_purchase_orders_payment_status ON purchase_orders (payment_status);
CREATE INDEX IF NOT EXISTS idx_purchase_orders_due_date ON purchase_orders (due_date);
CREATE INDEX IF NOT EXISTS idx_purchase_orders_created_at ON purchase_orders (created_at DESC);

CREATE TABLE IF NOT EXISTS purchase_order_items (
    id TEXT PRIMARY KEY NOT NULL,
    purchase_order_id TEXT NOT NULL REFERENCES purchase_orders (id) ON DELETE CASCADE,
    ingredient_id TEXT NOT NULL REFERENCES ingredients (id) ON DELETE RESTRICT,
    quantity_in_purchase_unit DOUBLE PRECISION NOT NULL CHECK (quantity_in_purchase_unit > 0),
    conversion_factor_snapshot DOUBLE PRECISION NOT NULL CHECK (conversion_factor_snapshot > 0),
    base_quantity DOUBLE PRECISION NOT NULL CHECK (base_quantity > 0),
    unit_price BIGINT NOT NULL DEFAULT 0 CHECK (unit_price >= 0),
    line_total BIGINT NOT NULL DEFAULT 0 CHECK (line_total >= 0),
    batch_number TEXT NOT NULL DEFAULT '',
    expiry_date TEXT
);

CREATE INDEX IF NOT EXISTS idx_po_items_po_id ON purchase_order_items (purchase_order_id);
CREATE INDEX IF NOT EXISTS idx_po_items_ingredient_id ON purchase_order_items (ingredient_id);
CREATE INDEX IF NOT EXISTS idx_po_items_expiry_date ON purchase_order_items (expiry_date);

CREATE TABLE IF NOT EXISTS supplier_payments (
    id TEXT PRIMARY KEY NOT NULL,
    purchase_order_id TEXT NOT NULL REFERENCES purchase_orders (id) ON DELETE RESTRICT,
    supplier_id TEXT NOT NULL REFERENCES suppliers (id) ON DELETE RESTRICT,
    amount BIGINT NOT NULL CHECK (amount > 0),
    payment_method TEXT NOT NULL CHECK (payment_method IN ('cash', 'bank_transfer', 'card', 'ewallet')),
    fund_source TEXT NOT NULL CHECK (fund_source IN ('cash_drawer', 'main_cash', 'bank_account')),
    reference_code TEXT NOT NULL DEFAULT '',
    note TEXT NOT NULL DEFAULT '',
    paid_by TEXT REFERENCES users (id) ON DELETE SET NULL,
    paid_at TIMESTAMPTZ NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_supplier_payments_po_id ON supplier_payments (purchase_order_id);
CREATE INDEX IF NOT EXISTS idx_supplier_payments_supplier_id ON supplier_payments (supplier_id);
CREATE INDEX IF NOT EXISTS idx_supplier_payments_paid_at ON supplier_payments (paid_at DESC);

CREATE TABLE IF NOT EXISTS inventory_transactions (
    id TEXT PRIMARY KEY NOT NULL,
    ingredient_id TEXT NOT NULL REFERENCES ingredients (id) ON DELETE RESTRICT,
    tx_type TEXT NOT NULL CHECK (tx_type IN (
        'purchase_in', 'sale_deduct', 'refund_restore', 'waste_out', 'stocktake_adjust', 'manual_adjust'
    )),
    quantity_delta DOUBLE PRECISION NOT NULL,
    stock_after DOUBLE PRECISION NOT NULL,
    unit_cost_at_tx DOUBLE PRECISION NOT NULL DEFAULT 0,
    total_cost BIGINT NOT NULL DEFAULT 0,
    reference_type TEXT NOT NULL CHECK (reference_type IN (
        'purchase_order', 'order', 'stocktake', 'waste', 'manual'
    )),
    reference_id TEXT,
    note TEXT NOT NULL DEFAULT '',
    created_by TEXT REFERENCES users (id) ON DELETE SET NULL,
    created_at TIMESTAMPTZ NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_inv_tx_ingredient_id ON inventory_transactions (ingredient_id);
CREATE INDEX IF NOT EXISTS idx_inv_tx_tx_type ON inventory_transactions (tx_type);
CREATE INDEX IF NOT EXISTS idx_inv_tx_reference ON inventory_transactions (reference_type, reference_id);
CREATE INDEX IF NOT EXISTS idx_inv_tx_created_at ON inventory_transactions (created_at DESC);

CREATE TABLE IF NOT EXISTS stocktakes (
    id TEXT PRIMARY KEY NOT NULL,
    stocktake_code TEXT NOT NULL UNIQUE,
    status TEXT NOT NULL DEFAULT 'completed' CHECK (status IN ('completed')),
    note TEXT NOT NULL DEFAULT '',
    total_variance_value BIGINT NOT NULL DEFAULT 0,
    created_by TEXT REFERENCES users (id) ON DELETE SET NULL,
    created_at TIMESTAMPTZ NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_stocktakes_created_at ON stocktakes (created_at DESC);

CREATE TABLE IF NOT EXISTS stocktake_items (
    id TEXT PRIMARY KEY NOT NULL,
    stocktake_id TEXT NOT NULL REFERENCES stocktakes (id) ON DELETE CASCADE,
    ingredient_id TEXT NOT NULL REFERENCES ingredients (id) ON DELETE RESTRICT,
    theoretical_stock DOUBLE PRECISION NOT NULL,
    actual_stock DOUBLE PRECISION NOT NULL,
    variance_qty DOUBLE PRECISION NOT NULL,
    unit_cost_snapshot DOUBLE PRECISION NOT NULL DEFAULT 0,
    variance_value BIGINT NOT NULL DEFAULT 0,
    note TEXT NOT NULL DEFAULT ''
);

CREATE INDEX IF NOT EXISTS idx_stocktake_items_stocktake_id ON stocktake_items (stocktake_id);
CREATE INDEX IF NOT EXISTS idx_stocktake_items_ingredient_id ON stocktake_items (ingredient_id);
