-- Phase 1: MVP Vận hành Quán (SQLite)
-- Thực đơn & Tùy chọn, Khu vực & Sơ đồ Bàn, Đơn hàng POS, Thanh toán & Sổ cái Tiền mặt theo Hóa đơn.
-- Lưu ý: Toàn bộ cột tiền tệ dùng INTEGER (đơn vị VNĐ).

CREATE TABLE IF NOT EXISTS categories (
    id TEXT PRIMARY KEY NOT NULL,
    name TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    sort_order INTEGER NOT NULL DEFAULT 0,
    is_active INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1)),
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_categories_sort_order ON categories (sort_order, name);
CREATE INDEX IF NOT EXISTS idx_categories_is_active ON categories (is_active);

CREATE TABLE IF NOT EXISTS products (
    id TEXT PRIMARY KEY NOT NULL,
    category_id TEXT NOT NULL REFERENCES categories (id) ON DELETE RESTRICT,
    sku TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    image_url TEXT NOT NULL DEFAULT '',
    base_price INTEGER NOT NULL CHECK (base_price >= 0),
    status TEXT NOT NULL DEFAULT 'available' CHECK (status IN ('available', 'out_of_stock', 'inactive')),
    sort_order INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_products_category_id ON products (category_id);
CREATE INDEX IF NOT EXISTS idx_products_status ON products (status);
CREATE INDEX IF NOT EXISTS idx_products_sort_order ON products (sort_order, name);

CREATE TABLE IF NOT EXISTS product_variants (
    id TEXT PRIMARY KEY NOT NULL,
    product_id TEXT NOT NULL REFERENCES products (id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    price_adjustment INTEGER NOT NULL DEFAULT 0,
    is_default INTEGER NOT NULL DEFAULT 0 CHECK (is_default IN (0, 1)),
    sort_order INTEGER NOT NULL DEFAULT 0
);

CREATE INDEX IF NOT EXISTS idx_product_variants_product_id ON product_variants (product_id);

CREATE TABLE IF NOT EXISTS modifier_groups (
    id TEXT PRIMARY KEY NOT NULL,
    name TEXT NOT NULL,
    selection_type TEXT NOT NULL DEFAULT 'single' CHECK (selection_type IN ('single', 'multiple')),
    is_required INTEGER NOT NULL DEFAULT 0 CHECK (is_required IN (0, 1)),
    sort_order INTEGER NOT NULL DEFAULT 0
);

CREATE INDEX IF NOT EXISTS idx_modifier_groups_sort_order ON modifier_groups (sort_order, name);

CREATE TABLE IF NOT EXISTS modifier_options (
    id TEXT PRIMARY KEY NOT NULL,
    group_id TEXT NOT NULL REFERENCES modifier_groups (id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    price_adjustment INTEGER NOT NULL DEFAULT 0,
    is_available INTEGER NOT NULL DEFAULT 1 CHECK (is_available IN (0, 1)),
    sort_order INTEGER NOT NULL DEFAULT 0
);

CREATE INDEX IF NOT EXISTS idx_modifier_options_group_id ON modifier_options (group_id);

CREATE TABLE IF NOT EXISTS product_modifier_groups (
    product_id TEXT NOT NULL REFERENCES products (id) ON DELETE CASCADE,
    group_id TEXT NOT NULL REFERENCES modifier_groups (id) ON DELETE CASCADE,
    sort_order INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (product_id, group_id)
);

CREATE INDEX IF NOT EXISTS idx_product_modifier_groups_group_id ON product_modifier_groups (group_id);

CREATE TABLE IF NOT EXISTS zones (
    id TEXT PRIMARY KEY NOT NULL,
    name TEXT NOT NULL,
    sort_order INTEGER NOT NULL DEFAULT 0,
    is_active INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1)),
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_zones_sort_order ON zones (sort_order, name);

CREATE TABLE IF NOT EXISTS cafe_tables (
    id TEXT PRIMARY KEY NOT NULL,
    zone_id TEXT NOT NULL REFERENCES zones (id) ON DELETE RESTRICT,
    name TEXT NOT NULL,
    capacity INTEGER NOT NULL DEFAULT 4 CHECK (capacity > 0),
    status TEXT NOT NULL DEFAULT 'available' CHECK (status IN ('available', 'occupied', 'reserved', 'waiting_payment')),
    sort_order INTEGER NOT NULL DEFAULT 0,
    is_active INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1)),
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_cafe_tables_zone_id ON cafe_tables (zone_id);
CREATE INDEX IF NOT EXISTS idx_cafe_tables_status ON cafe_tables (status);

CREATE TABLE IF NOT EXISTS orders (
    id TEXT PRIMARY KEY NOT NULL,
    invoice_number TEXT NOT NULL UNIQUE,
    channel TEXT NOT NULL CHECK (channel IN ('dine_in', 'take_away', 'delivery')),
    delivery_source TEXT,
    table_id TEXT REFERENCES cafe_tables (id) ON DELETE SET NULL,
    status TEXT NOT NULL DEFAULT 'open' CHECK (status IN ('open', 'paid', 'cancelled', 'refunded')),
    subtotal INTEGER NOT NULL DEFAULT 0 CHECK (subtotal >= 0),
    discount_type TEXT NOT NULL DEFAULT 'none' CHECK (discount_type IN ('none', 'percent', 'fixed')),
    discount_value INTEGER NOT NULL DEFAULT 0 CHECK (discount_value >= 0),
    discount_amount INTEGER NOT NULL DEFAULT 0 CHECK (discount_amount >= 0),
    vat_percent INTEGER NOT NULL DEFAULT 0 CHECK (vat_percent >= 0 AND vat_percent <= 100),
    vat_amount INTEGER NOT NULL DEFAULT 0 CHECK (vat_amount >= 0),
    total_amount INTEGER NOT NULL DEFAULT 0 CHECK (total_amount >= 0),
    notes TEXT NOT NULL DEFAULT '',
    created_by TEXT REFERENCES users (id) ON DELETE SET NULL,
    paid_at TEXT,
    cancelled_at TEXT,
    cancelled_by TEXT REFERENCES users (id) ON DELETE SET NULL,
    cancelled_reason TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_orders_status ON orders (status);
CREATE INDEX IF NOT EXISTS idx_orders_table_id ON orders (table_id);
CREATE INDEX IF NOT EXISTS idx_orders_channel ON orders (channel);
CREATE INDEX IF NOT EXISTS idx_orders_created_at ON orders (created_at DESC);
CREATE INDEX IF NOT EXISTS idx_orders_paid_at ON orders (paid_at DESC);

CREATE TABLE IF NOT EXISTS order_items (
    id TEXT PRIMARY KEY NOT NULL,
    order_id TEXT NOT NULL REFERENCES orders (id) ON DELETE CASCADE,
    product_id TEXT REFERENCES products (id) ON DELETE SET NULL,
    variant_id TEXT REFERENCES product_variants (id) ON DELETE SET NULL,
    product_name_snapshot TEXT NOT NULL,
    variant_name_snapshot TEXT NOT NULL DEFAULT '',
    unit_price INTEGER NOT NULL CHECK (unit_price >= 0),
    unit_cost_snapshot INTEGER NOT NULL DEFAULT 0 CHECK (unit_cost_snapshot >= 0),
    quantity INTEGER NOT NULL CHECK (quantity > 0),
    line_total INTEGER NOT NULL CHECK (line_total >= 0),
    notes TEXT NOT NULL DEFAULT '',
    kitchen_status TEXT NOT NULL DEFAULT 'pending' CHECK (kitchen_status IN ('pending', 'preparing', 'ready', 'served')),
    created_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_order_items_order_id ON order_items (order_id);
CREATE INDEX IF NOT EXISTS idx_order_items_product_id ON order_items (product_id);
CREATE INDEX IF NOT EXISTS idx_order_items_kitchen_status ON order_items (kitchen_status);

CREATE TABLE IF NOT EXISTS order_item_modifiers (
    id TEXT PRIMARY KEY NOT NULL,
    order_item_id TEXT NOT NULL REFERENCES order_items (id) ON DELETE CASCADE,
    modifier_option_id TEXT REFERENCES modifier_options (id) ON DELETE SET NULL,
    group_name_snapshot TEXT NOT NULL,
    option_name_snapshot TEXT NOT NULL,
    price_adjustment INTEGER NOT NULL DEFAULT 0
);

CREATE INDEX IF NOT EXISTS idx_order_item_modifiers_order_item_id ON order_item_modifiers (order_item_id);

CREATE TABLE IF NOT EXISTS payments (
    id TEXT PRIMARY KEY NOT NULL,
    order_id TEXT NOT NULL REFERENCES orders (id) ON DELETE RESTRICT,
    method TEXT NOT NULL CHECK (method IN ('cash', 'bank_transfer', 'card', 'ewallet')),
    amount INTEGER NOT NULL CHECK (amount > 0),
    cash_received INTEGER CHECK (cash_received IS NULL OR cash_received >= 0),
    change_given INTEGER CHECK (change_given IS NULL OR change_given >= 0),
    reference_code TEXT,
    shift_id TEXT,
    cashier_id TEXT REFERENCES users (id) ON DELETE SET NULL,
    paid_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_payments_order_id ON payments (order_id);
CREATE INDEX IF NOT EXISTS idx_payments_method ON payments (method);
CREATE INDEX IF NOT EXISTS idx_payments_paid_at ON payments (paid_at DESC);

CREATE TABLE IF NOT EXISTS cash_ledger (
    id TEXT PRIMARY KEY NOT NULL,
    order_id TEXT NOT NULL REFERENCES orders (id) ON DELETE RESTRICT,
    invoice_number TEXT NOT NULL,
    payment_id TEXT REFERENCES payments (id) ON DELETE SET NULL,
    shift_id TEXT,
    entry_type TEXT NOT NULL CHECK (entry_type IN ('sale_cash', 'refund_cash', 'adjustment')),
    cash_due INTEGER NOT NULL DEFAULT 0,
    cash_received INTEGER NOT NULL DEFAULT 0,
    change_given INTEGER NOT NULL DEFAULT 0,
    net_cash_delta INTEGER NOT NULL,
    running_balance INTEGER NOT NULL,
    cashier_id TEXT REFERENCES users (id) ON DELETE SET NULL,
    note TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_cash_ledger_created_at ON cash_ledger (created_at DESC);
CREATE INDEX IF NOT EXISTS idx_cash_ledger_order_id ON cash_ledger (order_id);
CREATE INDEX IF NOT EXISTS idx_cash_ledger_invoice_number ON cash_ledger (invoice_number);
CREATE INDEX IF NOT EXISTS idx_cash_ledger_entry_type ON cash_ledger (entry_type);
CREATE INDEX IF NOT EXISTS idx_cash_ledger_cashier_id ON cash_ledger (cashier_id);
