-- =====================================================================
-- Esquema SQLite - App de stock offline (un negocio, una PC)
-- =====================================================================
-- Convenciones:
--   * Todos los ids son UUID (TEXT). Se generan en Rust (crate `uuid`, v7).
--   * Dinero: INTEGER en centavos.
--   * Costos unitarios: INTEGER en milesimos de centavo por unidad base
--     (`unit_cost_mcents`).
--   * Fechas: TEXT ISO 8601 en UTC ('2026-12-05T14:30:00Z').
--     Fechas de vencimiento: 'YYYY-MM-DD'.
--   * Cantidades: INTEGER en la unidad base del producto
--     (ej: gramos para productos que se venden por kg). Ver tabla `unit`.
--   * Version del esquema: PRAGMA user_version (la maneja rusqlite_migration).
--   * Al abrir cada conexion:
--       PRAGMA journal_mode = WAL;
--       PRAGMA foreign_keys = ON;
-- =====================================================================

-- ---------------------------------------------------------------------
-- Configuracion (nombre del negocio, hash de la clave de administrador)
-- Claves esperadas: business_name, admin_password_hash (Argon2)
-- ---------------------------------------------------------------------
CREATE TABLE app_config (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
) STRICT;

INSERT INTO app_config (key, value) VALUES
    ('cost_alert_pct', '5'),
    ('admin_timeout_min', '10'),
    ('expiry_alert_days', '14'),
    ('low_margin_pct', '10');

-- ---------------------------------------------------------------------
-- Scanners: identifican "quien" hizo cada movimiento
-- ---------------------------------------------------------------------
CREATE TABLE scanner (
    id         TEXT PRIMARY KEY,
    name       TEXT NOT NULL,                 -- ej: "Scanner caja", "Juan"
    code       TEXT NOT NULL,                 -- identificador que informa el scanner
    is_deleted INTEGER NOT NULL DEFAULT 0 CHECK (is_deleted IN (0,1)),
    created_at TEXT NOT NULL
) STRICT;
CREATE UNIQUE INDEX ux_scanner_code ON scanner(code) WHERE is_deleted = 0;

-- ---------------------------------------------------------------------
-- Unidades de medida
-- scale = cuantas unidades base entran en la unidad de venta
--   un (unidad)  -> scale 1     (se guarda 1 = 1 unidad)
--   kg           -> scale 1000  (se guarda en gramos)
--   l            -> scale 1000  (se guarda en mililitros)
-- ---------------------------------------------------------------------
CREATE TABLE unit (
    id     TEXT PRIMARY KEY,
    code   TEXT NOT NULL UNIQUE,
    name   TEXT NOT NULL,
    symbol TEXT NOT NULL,
    scale  INTEGER NOT NULL DEFAULT 1 CHECK (scale >= 1)
) STRICT;

INSERT INTO unit (id, code, name, symbol, scale) VALUES
    ('0192f3a0-0000-7000-8000-000000000001', 'UNIT',  'Unidad',    'un', 1),
    ('0192f3a0-0000-7000-8000-000000000002', 'KG',    'Kilogramo', 'kg', 1000),
    ('0192f3a0-0000-7000-8000-000000000003', 'LITER', 'Litro',     'l',  1000);

-- ---------------------------------------------------------------------
-- Categorias y productos
-- ---------------------------------------------------------------------
CREATE TABLE category (
    id         TEXT PRIMARY KEY,
    name       TEXT NOT NULL,
    is_deleted INTEGER NOT NULL DEFAULT 0 CHECK (is_deleted IN (0,1))
) STRICT;
CREATE UNIQUE INDEX ux_category_name ON category(name) WHERE is_deleted = 0;

CREATE TABLE product (
    id            TEXT PRIMARY KEY,
    name          TEXT NOT NULL,
    brand         TEXT,
    description   TEXT,
    barcode       TEXT,
    sku           TEXT,
    unit_id       TEXT NOT NULL REFERENCES unit(id),
    is_perishable INTEGER NOT NULL DEFAULT 0 CHECK (is_perishable IN (0,1)),
    min_stock     INTEGER NOT NULL DEFAULT 0 CHECK (min_stock >= 0),
    image_path    TEXT,
    is_deleted    INTEGER NOT NULL DEFAULT 0 CHECK (is_deleted IN (0,1)),
    created_at    TEXT NOT NULL,
    updated_at    TEXT NOT NULL
) STRICT;
-- Unicos solo entre productos no borrados: un producto borrado libera su barcode/sku
CREATE UNIQUE INDEX ux_product_barcode ON product(barcode) WHERE is_deleted = 0 AND barcode IS NOT NULL;
CREATE UNIQUE INDEX ux_product_sku     ON product(sku)     WHERE is_deleted = 0 AND sku IS NOT NULL;
CREATE INDEX ix_product_name ON product(name);
CREATE INDEX ix_product_barcode_norm ON product(ltrim(barcode, '0'));

CREATE TABLE product_category (
    product_id  TEXT NOT NULL REFERENCES product(id),
    category_id TEXT NOT NULL REFERENCES category(id),
    PRIMARY KEY (product_id, category_id)
) STRICT;

-- ---------------------------------------------------------------------
-- Presentaciones de producto (Unidad, Caja x12, etc.)
-- El stock siempre vive en unidades base; la presentacion define el multiplo.
-- ---------------------------------------------------------------------
CREATE TABLE product_presentation (
    id             TEXT PRIMARY KEY,
    product_id     TEXT NOT NULL REFERENCES product(id),
    name           TEXT NOT NULL,                       -- 'Unidad', 'Caja x12', 'Kilo'
    units_per_pack INTEGER NOT NULL CHECK (units_per_pack >= 1),
    barcode        TEXT,                                -- codigo propio, solo para no base
    is_base        INTEGER NOT NULL DEFAULT 0 CHECK (is_base IN (0,1)),
    is_deleted     INTEGER NOT NULL DEFAULT 0 CHECK (is_deleted IN (0,1)),
    created_at     TEXT NOT NULL,
    CHECK (is_base = 0 OR (units_per_pack = 1 AND barcode IS NULL))
) STRICT;
CREATE UNIQUE INDEX ux_presentation_base ON product_presentation(product_id)
    WHERE is_base = 1 AND is_deleted = 0;
CREATE UNIQUE INDEX ux_presentation_barcode ON product_presentation(barcode)
    WHERE barcode IS NOT NULL AND is_deleted = 0;
CREATE INDEX ix_presentation_product ON product_presentation(product_id);
CREATE INDEX ix_presentation_barcode_norm ON product_presentation(ltrim(barcode, '0'))
    WHERE barcode IS NOT NULL AND is_deleted = 0;

-- ---------------------------------------------------------------------
-- Proveedores
-- ---------------------------------------------------------------------
CREATE TABLE supplier (
    id         TEXT PRIMARY KEY,
    name       TEXT NOT NULL,
    phone      TEXT,
    notes      TEXT,
    is_system  INTEGER NOT NULL DEFAULT 0 CHECK (is_system IN (0,1)),
    is_deleted INTEGER NOT NULL DEFAULT 0 CHECK (is_deleted IN (0,1)),
    created_at TEXT NOT NULL
) STRICT;
CREATE UNIQUE INDEX ux_supplier_name
    ON supplier(lower(trim(name))) WHERE is_deleted = 0;

INSERT INTO supplier (id, name, phone, notes, is_system, is_deleted, created_at) VALUES
    ('0192f3a0-0000-7000-8000-000000000101', 'Stock inicial', NULL, 'Carga inicial de inventario', 1, 0, '2026-01-01T00:00:00Z');

-- ---------------------------------------------------------------------
-- Compras (documentos fisicos cargados a mano)
-- ---------------------------------------------------------------------
CREATE TABLE purchase (
    id              TEXT PRIMARY KEY,
    supplier_id     TEXT NOT NULL REFERENCES supplier(id),
    scanner_id      TEXT REFERENCES scanner(id),
    document_number TEXT,                       -- Nro de comprobante opcional
    purchase_date   TEXT NOT NULL,              -- fecha real del documento
    total_cents     INTEGER NOT NULL CHECK (total_cents >= 0),
    status          TEXT NOT NULL DEFAULT 'COMPLETED'
                    CHECK (status IN ('COMPLETED','CANCELLED')),
    notes           TEXT,
    created_at      TEXT NOT NULL,
    cancelled_at    TEXT,
    cancel_reason   TEXT
) STRICT;
CREATE INDEX ix_purchase_date ON purchase(purchase_date);
CREATE INDEX ix_purchase_supplier ON purchase(supplier_id);
CREATE INDEX ix_purchase_supplier_doc
    ON purchase(supplier_id, document_number) WHERE document_number IS NOT NULL;

-- ---------------------------------------------------------------------
-- Ajustes masivos de precios y precios con historial.
-- end_date NULL = precio vigente.
-- Venta: por presentacion (purchase_id NULL para inicial/manual/masivo).
-- Compra: en milesimos de centavo por unidad base.
-- ---------------------------------------------------------------------
CREATE TABLE price_adjustment (
    id             TEXT PRIMARY KEY,
    created_at     TEXT NOT NULL,
    description    TEXT NOT NULL,
    percent        REAL NOT NULL,
    rounding       TEXT NOT NULL,
    scope_summary  TEXT,
    affected_count INTEGER NOT NULL CHECK (affected_count >= 0),
    undone_at      TEXT
) STRICT;

CREATE TABLE sale_price (
    id              TEXT PRIMARY KEY,
    presentation_id TEXT NOT NULL REFERENCES product_presentation(id),
    source          TEXT NOT NULL DEFAULT 'INITIAL' CHECK (source IN ('INITIAL','PURCHASE','MANUAL','BULK')),
    purchase_id     TEXT REFERENCES purchase(id),
    adjustment_id   TEXT REFERENCES price_adjustment(id),
    price_cents     INTEGER NOT NULL CHECK (price_cents >= 0),
    start_date      TEXT NOT NULL,
    end_date        TEXT
) STRICT;
CREATE UNIQUE INDEX ux_sale_price_current ON sale_price(presentation_id) WHERE end_date IS NULL;
CREATE INDEX ix_sale_price_presentation ON sale_price(presentation_id, start_date);
CREATE INDEX ix_sale_price_adjustment ON sale_price(adjustment_id) WHERE adjustment_id IS NOT NULL;

CREATE TABLE purchase_price (
    id               TEXT PRIMARY KEY,
    product_id       TEXT NOT NULL REFERENCES product(id),
    purchase_id      TEXT REFERENCES purchase(id),
    unit_cost_mcents INTEGER NOT NULL CHECK (unit_cost_mcents >= 0),
    start_date       TEXT NOT NULL,
    end_date         TEXT
) STRICT;
CREATE UNIQUE INDEX ux_purchase_price_current ON purchase_price(product_id) WHERE end_date IS NULL;
CREATE INDEX ix_purchase_price_product ON purchase_price(product_id, start_date);

CREATE TABLE purchase_item (
    id                    TEXT PRIMARY KEY,
    purchase_id           TEXT NOT NULL REFERENCES purchase(id),
    product_id            TEXT NOT NULL REFERENCES product(id),
    presentation_id       TEXT NOT NULL REFERENCES product_presentation(id),
    pack_count            INTEGER NOT NULL CHECK (pack_count >= 1),
    quantity              INTEGER NOT NULL CHECK (quantity > 0),
    line_total_cents      INTEGER NOT NULL CHECK (line_total_cents >= 0),
    prev_unit_cost_mcents INTEGER,
    expiry_date           TEXT,
    UNIQUE (purchase_id, product_id, presentation_id, expiry_date)
) STRICT;
CREATE INDEX ix_purchase_item_product ON purchase_item(product_id);
CREATE UNIQUE INDEX ux_purchase_item_no_expiry
    ON purchase_item(purchase_id, product_id, presentation_id)
    WHERE expiry_date IS NULL;

CREATE TABLE purchase_price_change (
    id               TEXT PRIMARY KEY,
    purchase_id      TEXT NOT NULL REFERENCES purchase(id),
    presentation_id  TEXT NOT NULL REFERENCES product_presentation(id),
    prev_price_cents INTEGER NOT NULL CHECK (prev_price_cents >= 0),
    new_price_cents  INTEGER NOT NULL CHECK (new_price_cents >= 0),
    UNIQUE (purchase_id, presentation_id)
) STRICT;
CREATE INDEX ix_purchase_price_change_purchase ON purchase_price_change(purchase_id);

-- ---------------------------------------------------------------------
-- Borrador de ingreso de mercaderia (un solo borrador OPEN a la vez)
-- ---------------------------------------------------------------------
CREATE TABLE draft_purchase (
    id              TEXT PRIMARY KEY,
    status          TEXT NOT NULL DEFAULT 'OPEN' CHECK (status IN ('OPEN','CONFIRMED','DISCARDED')),
    supplier_id     TEXT REFERENCES supplier(id),
    document_number TEXT,
    purchase_date   TEXT,
    notes           TEXT,
    created_at      TEXT NOT NULL,
    updated_at      TEXT NOT NULL
) STRICT;
CREATE UNIQUE INDEX ux_draft_purchase_open ON draft_purchase(status) WHERE status = 'OPEN';

CREATE TABLE draft_purchase_item (
    id                    TEXT PRIMARY KEY,
    draft_id              TEXT NOT NULL REFERENCES draft_purchase(id) ON DELETE CASCADE,
    barcode               TEXT NOT NULL,
    product_id            TEXT REFERENCES product(id),
    presentation_id       TEXT,
    new_product_json      TEXT,
    new_presentation_json TEXT,
    pack_count            INTEGER NOT NULL CHECK (pack_count >= 1),
    pack_cost_cents       INTEGER NOT NULL CHECK (pack_cost_cents >= 0),
    expiry_date           TEXT,
    created_at            TEXT NOT NULL,
    CHECK ((product_id IS NOT NULL) <> (new_product_json IS NOT NULL)),
    CHECK (NOT (presentation_id IS NOT NULL AND new_presentation_json IS NOT NULL))
) STRICT;
CREATE INDEX ix_draft_item_draft ON draft_purchase_item(draft_id);

CREATE TABLE draft_price_change (
    draft_id        TEXT NOT NULL REFERENCES draft_purchase(id) ON DELETE CASCADE,
    presentation_id TEXT NOT NULL REFERENCES product_presentation(id),
    new_price_cents INTEGER NOT NULL CHECK (new_price_cents >= 0),
    PRIMARY KEY (draft_id, presentation_id)
) STRICT;

-- ---------------------------------------------------------------------
-- Lotes: cada ingreso de mercaderia crea un lote con su vencimiento.
-- El stock REAL vive aca. Stock de un producto = SUM(batch.quantity).
-- Para productos no perecederos se crea un lote con expiry_date NULL.
-- ---------------------------------------------------------------------
CREATE TABLE batch (
    id               TEXT PRIMARY KEY,
    product_id       TEXT NOT NULL REFERENCES product(id),
    purchase_item_id TEXT REFERENCES purchase_item(id),     -- NULL si viene de un ajuste/conteo
    expiry_date      TEXT,
    quantity         INTEGER NOT NULL CHECK (quantity >= 0), -- sin stock negativo
    unit_cost_mcents INTEGER NOT NULL CHECK (unit_cost_mcents >= 0),
    received_at      TEXT NOT NULL
) STRICT;
-- Para vender primero lo que vence antes (FEFO)
CREATE INDEX ix_batch_fefo ON batch(product_id, expiry_date) WHERE quantity > 0;

-- ---------------------------------------------------------------------
-- Ventas
-- ---------------------------------------------------------------------
CREATE TABLE sale (
    id           TEXT PRIMARY KEY,
    scanner_id   TEXT NOT NULL REFERENCES scanner(id),
    total_cents  INTEGER NOT NULL CHECK (total_cents >= 0),
    status       TEXT NOT NULL DEFAULT 'COMPLETED'
                 CHECK (status IN ('COMPLETED','CANCELLED')),
    created_at   TEXT NOT NULL,
    cancelled_at TEXT
) STRICT;
CREATE INDEX ix_sale_created ON sale(created_at);
CREATE INDEX ix_sale_status ON sale(status, created_at);

CREATE TABLE sale_item (
    id                  TEXT PRIMARY KEY,
    sale_id             TEXT NOT NULL REFERENCES sale(id),
    product_id          TEXT NOT NULL REFERENCES product(id),
    presentation_id     TEXT NOT NULL REFERENCES product_presentation(id),
    pack_count          INTEGER NOT NULL CHECK (pack_count >= 1),
    quantity            INTEGER NOT NULL CHECK (quantity > 0),
    list_price_cents    INTEGER NOT NULL CHECK (list_price_cents >= 0),    -- precio de lista por presentacion
    charged_price_cents INTEGER NOT NULL CHECK (charged_price_cents >= 0)  -- precio cobrado por presentacion
) STRICT;
CREATE INDEX ix_sale_item_sale ON sale_item(sale_id);
CREATE INDEX ix_sale_item_product ON sale_item(product_id);

-- De que lote(s) salio cada item vendido (una venta puede tomar de 2 lotes).
-- Guarda el costo unitario del lote en milesimos de centavo.
CREATE TABLE sale_item_batch (
    sale_item_id     TEXT NOT NULL REFERENCES sale_item(id),
    batch_id         TEXT NOT NULL REFERENCES batch(id),
    quantity         INTEGER NOT NULL CHECK (quantity > 0),
    unit_cost_mcents INTEGER NOT NULL CHECK (unit_cost_mcents >= 0),
    PRIMARY KEY (sale_item_id, batch_id)
) STRICT;

-- ---------------------------------------------------------------------
-- Devoluciones y cambios (parciales o totales, por item)
-- ---------------------------------------------------------------------
CREATE TABLE sale_return (
    id                  TEXT PRIMARY KEY,
    sale_id             TEXT NOT NULL REFERENCES sale(id),
    replacement_sale_id TEXT REFERENCES sale(id),
    scanner_id          TEXT NOT NULL REFERENCES scanner(id),
    note                TEXT,
    created_at          TEXT NOT NULL
) STRICT;
CREATE INDEX ix_return_sale ON sale_return(sale_id);

CREATE TABLE sale_return_item (
    id            TEXT PRIMARY KEY,
    return_id     TEXT NOT NULL REFERENCES sale_return(id),
    sale_item_id  TEXT NOT NULL REFERENCES sale_item(id),
    batch_id      TEXT REFERENCES batch(id),
    quantity      INTEGER NOT NULL CHECK (quantity > 0),
    reason        TEXT NOT NULL CHECK (reason IN ('EXCHANGE','EXPIRED','DAMAGED','OTHER')),
    destination   TEXT NOT NULL CHECK (destination IN ('RESTOCK','DISCARD')),
    refund_cents  INTEGER NOT NULL DEFAULT 0 CHECK (refund_cents >= 0)
) STRICT;
CREATE INDEX ix_return_item_return ON sale_return_item(return_id);
CREATE INDEX ix_return_item_sale_item ON sale_return_item(sale_item_id);

-- ---------------------------------------------------------------------
-- Movimientos de stock (auditoria: nunca se borran ni se editan)
-- quantity_delta es con signo: + entra, - sale.
-- ---------------------------------------------------------------------
CREATE TABLE stock_movement (
    id             TEXT PRIMARY KEY,
    product_id     TEXT NOT NULL REFERENCES product(id),
    batch_id       TEXT NOT NULL REFERENCES batch(id),
    quantity_delta INTEGER NOT NULL CHECK (quantity_delta <> 0),
    reason         TEXT NOT NULL CHECK (reason IN (
                       'PURCHASE',
                       'SALE',
                       'SALE_CANCEL',
                       'PURCHASE_CANCEL',
                       'RETURN_RESTOCK',
                       'WASTE_EXPIRED',
                       'WASTE_DAMAGED',
                       'COUNT_ADJUSTMENT',
                       'MANUAL_ADJUSTMENT'
                   )),
    scanner_id     TEXT REFERENCES scanner(id),
    reference_type TEXT CHECK (reference_type IN ('PURCHASE','SALE','SALE_RETURN','STOCK_COUNT')),
    reference_id   TEXT,
    note           TEXT,
    created_at     TEXT NOT NULL
) STRICT;
CREATE INDEX ix_movement_product ON stock_movement(product_id, created_at);
CREATE INDEX ix_movement_batch ON stock_movement(batch_id);
CREATE INDEX ix_movement_reference ON stock_movement(reference_type, reference_id);
CREATE INDEX ix_movement_created ON stock_movement(created_at);

-- ---------------------------------------------------------------------
-- Conteo fisico de inventario
-- ---------------------------------------------------------------------
CREATE TABLE stock_count (
    id         TEXT PRIMARY KEY,
    scanner_id TEXT REFERENCES scanner(id),
    status     TEXT NOT NULL DEFAULT 'OPEN' CHECK (status IN ('OPEN','CLOSED','CANCELLED')),
    note       TEXT,
    started_at TEXT NOT NULL,
    closed_at  TEXT
) STRICT;

CREATE TABLE stock_count_item (
    id            TEXT PRIMARY KEY,
    count_id      TEXT NOT NULL REFERENCES stock_count(id),
    batch_id      TEXT NOT NULL REFERENCES batch(id),
    expected_qty  INTEGER NOT NULL CHECK (expected_qty >= 0),
    counted_qty   INTEGER NOT NULL CHECK (counted_qty >= 0),
    UNIQUE (count_id, batch_id)
) STRICT;

-- ---------------------------------------------------------------------
-- Vistas utiles
-- ---------------------------------------------------------------------
CREATE VIEW v_stock AS
SELECT p.id AS product_id,
       p.name,
       p.min_stock,
       COALESCE(SUM(b.quantity), 0) AS quantity
FROM product p
LEFT JOIN batch b ON b.product_id = p.id
WHERE p.is_deleted = 0
GROUP BY p.id;

CREATE VIEW v_low_stock AS
SELECT * FROM v_stock WHERE quantity <= min_stock;

-- Lotes con stock que ya vencieron o vencen en los proximos 7 dias
CREATE VIEW v_expiring_batches AS
SELECT b.id AS batch_id, b.product_id, p.name, b.expiry_date, b.quantity
FROM batch b
JOIN product p ON p.id = b.product_id
WHERE b.quantity > 0
  AND p.is_deleted = 0
  AND b.expiry_date IS NOT NULL
  AND b.expiry_date <= date('now', '+7 days');
