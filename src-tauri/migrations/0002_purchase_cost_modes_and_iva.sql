-- =====================================================================
-- Modos de carga de costo por línea (PACK / UNIT / SUBTOTAL),
-- descuento % opcional e IVA opcional por comprobante y por línea.
-- =====================================================================

ALTER TABLE draft_purchase
    ADD COLUMN default_iva_bps INTEGER NOT NULL DEFAULT 0 CHECK (default_iva_bps IN (0, 1050, 2100));

ALTER TABLE draft_purchase_item
    ADD COLUMN cost_input_mode TEXT NOT NULL DEFAULT 'PACK' CHECK (cost_input_mode IN ('PACK', 'UNIT', 'SUBTOTAL'));

ALTER TABLE draft_purchase_item
    ADD COLUMN cost_input_cents INTEGER CHECK (cost_input_cents IS NULL OR cost_input_cents >= 0);

ALTER TABLE draft_purchase_item
    ADD COLUMN discount_bps INTEGER NOT NULL DEFAULT 0 CHECK (discount_bps >= 0 AND discount_bps <= 10000);

ALTER TABLE draft_purchase_item
    ADD COLUMN iva_bps INTEGER NOT NULL DEFAULT 0 CHECK (iva_bps IN (0, 1050, 2100));

ALTER TABLE draft_purchase_item
    ADD COLUMN line_total_cents INTEGER CHECK (line_total_cents IS NULL OR line_total_cents >= 0);

ALTER TABLE purchase_item
    ADD COLUMN discount_bps INTEGER NOT NULL DEFAULT 0 CHECK (discount_bps >= 0 AND discount_bps <= 10000);

ALTER TABLE purchase_item
    ADD COLUMN iva_bps INTEGER NOT NULL DEFAULT 0 CHECK (iva_bps IN (0, 1050, 2100));
