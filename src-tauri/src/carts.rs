use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

use rusqlite::{Connection, OptionalExtension, Transaction};
use serde::{Deserialize, Serialize};

use crate::catalog::CatalogDb;
use crate::db::{self, AppPaths};
use crate::util;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SalePresentationDto {
    pub id: String,
    pub name: String,
    pub units_per_pack: i64,
    pub barcode: Option<String>,
    pub is_base: bool,
    pub sale_price_cents: Option<i64>,
}

/// Computes exact sale line total in cents.
/// For `unit_scale <= 1` (unit/box/pack), multiplies `pack_count * charged_price_cents`.
/// For `unit_scale > 1` (kg/liter), scales base quantity by `unit_scale`.
pub fn compute_sale_line_total_cents(
    pack_count: i64,
    quantity_base: i64,
    charged_price_cents: i64,
    unit_scale: i64,
) -> i64 {
    if unit_scale > 1 {
        db::compute_line_total_cents(quantity_base, charged_price_cents, unit_scale)
    } else {
        pack_count.saturating_mul(charged_price_cents)
    }
}

#[derive(Debug, Clone)]
pub struct CartItemState {
    pub product_id: String,
    pub presentation_id: String,
    /// If `unit_scale <= 1`: number of presentations (`pack_count`).
    /// If `unit_scale > 1`: base units in g/ml (`quantity`).
    pub count: i64,
    pub charged_price_cents: Option<i64>,
}

/// Active in-memory carts keyed by `scanner_id`.
/// Shared between UI actions and future physical scanner listeners.
#[derive(Default)]
pub struct CartStore(pub Mutex<HashMap<String, Vec<CartItemState>>>);

impl CartStore {
    pub fn active_items_count(&self) -> usize {
        self.0
            .lock()
            .map(|m| m.values().map(|v| v.len()).sum())
            .unwrap_or(0)
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CartItemDto {
    pub product_id: String,
    pub product_name: String,
    pub presentation_id: String,
    pub presentation_name: String,
    pub units_per_pack: i64,
    pub is_base_presentation: bool,
    pub pack_count: i64,
    pub barcode: Option<String>,
    pub sku: Option<String>,
    pub unit_code: String,
    pub unit_symbol: String,
    pub unit_scale: i64,
    pub quantity: i64,
    pub list_price_cents: i64,
    pub charged_price_cents: i64,
    pub subtotal_cents: i64,
    pub available_stock: i64,
    pub image_preview_path: Option<String>,
    pub available_presentations: Vec<SalePresentationDto>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ActiveCartDto {
    pub scanner_id: String,
    pub scanner_name: String,
    pub scanner_code: String,
    pub connected: bool,
    pub items: Vec<CartItemDto>,
    pub total_cents: i64,
    pub total_items: usize,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaleItemInput {
    pub product_id: String,
    #[serde(default)]
    pub presentation_id: Option<String>,
    #[serde(default)]
    pub pack_count: Option<i64>,
    pub quantity: i64,
    pub charged_price_cents: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckoutResultDto {
    pub sale_id: String,
    pub total_cents: i64,
    pub created_at: String,
}

struct PresentationSaleSnapshot {
    product_id: String,
    product_name: String,
    barcode: Option<String>,
    sku: Option<String>,
    unit_code: String,
    unit_symbol: String,
    unit_scale: i64,
    presentation_id: String,
    presentation_name: String,
    units_per_pack: i64,
    is_base: bool,
    list_price_cents: Option<i64>,
    available_stock: i64,
    image_path: Option<String>,
}

fn ensure_active_scanner(conn: &Connection, scanner_id: &str) -> Result<(), String> {
    let exists: Option<String> = conn
        .query_row(
            "SELECT id FROM scanner WHERE id = ?1 AND is_deleted = 0",
            [scanner_id],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| format!("Error al verificar scanner: {e}"))?;

    if exists.is_none() {
        return Err("El scanner indicado no existe o fue eliminado.".to_string());
    }
    Ok(())
}

pub fn list_sale_presentations(
    conn: &Connection,
    product_id: &str,
) -> Result<Vec<SalePresentationDto>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT pp.id, pp.name, pp.units_per_pack, pp.barcode, pp.is_base, sp.price_cents
             FROM product_presentation pp
             LEFT JOIN sale_price sp ON sp.presentation_id = pp.id AND sp.end_date IS NULL
             WHERE pp.product_id = ?1 AND pp.is_deleted = 0
             ORDER BY pp.is_base DESC, pp.units_per_pack ASC, pp.name ASC",
        )
        .map_err(|e| format!("Error al preparar consulta de presentaciones: {e}"))?;

    let rows = stmt
        .query_map([product_id], |r| {
            Ok(SalePresentationDto {
                id: r.get(0)?,
                name: r.get(1)?,
                units_per_pack: r.get(2)?,
                barcode: r.get(3)?,
                is_base: r.get::<_, i64>(4)? == 1,
                sale_price_cents: r.get(5)?,
            })
        })
        .map_err(|e| format!("Error al leer presentaciones: {e}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("Error al mapear presentaciones: {e}"))?;

    Ok(rows)
}

fn map_presentation_snapshot(r: &rusqlite::Row<'_>) -> rusqlite::Result<PresentationSaleSnapshot> {
    Ok(PresentationSaleSnapshot {
        product_id: r.get(0)?,
        product_name: r.get(1)?,
        barcode: r.get(2)?,
        sku: r.get(3)?,
        unit_code: r.get(4)?,
        unit_symbol: r.get(5)?,
        unit_scale: r.get(6)?,
        presentation_id: r.get(7)?,
        presentation_name: r.get(8)?,
        units_per_pack: r.get(9)?,
        is_base: r.get::<_, i64>(10)? == 1,
        list_price_cents: r.get(11)?,
        available_stock: r.get(12)?,
        image_path: r.get(13)?,
    })
}

fn fetch_presentation_snapshot_by_id(
    conn: &Connection,
    presentation_id: &str,
) -> Result<Option<PresentationSaleSnapshot>, String> {
    conn.query_row(
        "SELECT p.id,
                p.name,
                COALESCE(pp.barcode, p.barcode),
                p.sku,
                u.code,
                u.symbol,
                u.scale,
                pp.id,
                pp.name,
                pp.units_per_pack,
                pp.is_base,
                sp.price_cents,
                COALESCE((SELECT SUM(b.quantity) FROM batch b WHERE b.product_id = p.id), 0) AS stock,
                p.image_path
         FROM product_presentation pp
         JOIN product p ON p.id = pp.product_id
         JOIN unit u ON u.id = p.unit_id
         LEFT JOIN sale_price sp ON sp.presentation_id = pp.id AND sp.end_date IS NULL
         WHERE pp.id = ?1 AND pp.is_deleted = 0 AND p.is_deleted = 0",
        [presentation_id],
        map_presentation_snapshot,
    )
    .optional()
    .map_err(|e| format!("Error al consultar presentación: {e}"))
}

fn fetch_base_presentation_snapshot_by_product(
    conn: &Connection,
    product_id: &str,
) -> Result<Option<PresentationSaleSnapshot>, String> {
    conn.query_row(
        "SELECT p.id,
                p.name,
                p.barcode,
                p.sku,
                u.code,
                u.symbol,
                u.scale,
                pp.id,
                pp.name,
                pp.units_per_pack,
                pp.is_base,
                sp.price_cents,
                COALESCE((SELECT SUM(b.quantity) FROM batch b WHERE b.product_id = p.id), 0) AS stock,
                p.image_path
         FROM product p
         JOIN unit u ON u.id = p.unit_id
         JOIN product_presentation pp ON pp.product_id = p.id AND pp.is_base = 1 AND pp.is_deleted = 0
         LEFT JOIN sale_price sp ON sp.presentation_id = pp.id AND sp.end_date IS NULL
         WHERE p.id = ?1 AND p.is_deleted = 0",
        [product_id],
        map_presentation_snapshot,
    )
    .optional()
    .map_err(|e| format!("Error al consultar producto: {e}"))
}

fn fetch_presentation_snapshot_by_barcode(
    conn: &Connection,
    raw_barcode: &str,
) -> Result<Option<PresentationSaleSnapshot>, String> {
    let trimmed = raw_barcode.trim();
    let norm = util::normalize_barcode(trimmed);

    // Priority 1: explicit presentation barcode (boxes / packs)
    let matched_pres_id: Option<String> = conn
        .query_row(
            "SELECT pp.id
             FROM product_presentation pp
             JOIN product p ON p.id = pp.product_id
             WHERE pp.is_deleted = 0
               AND p.is_deleted = 0
               AND pp.barcode IS NOT NULL
               AND (pp.barcode = ?1 OR (?2 <> '' AND ltrim(pp.barcode, '0') = ?2))
             LIMIT 1",
            (trimmed, &norm),
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| format!("Error al buscar código en presentaciones: {e}"))?;

    if let Some(pres_id) = matched_pres_id {
        return fetch_presentation_snapshot_by_id(conn, &pres_id);
    }

    // Priority 2: product barcode (with leading-zero normalization) or SKU -> base presentation
    let matched_product_id: Option<String> = conn
        .query_row(
            "SELECT p.id
             FROM product p
             WHERE p.is_deleted = 0
               AND (
                   p.barcode = ?1
                   OR p.sku = ?1
                   OR (?2 <> '' AND p.barcode IS NOT NULL AND ltrim(p.barcode, '0') = ?2)
               )
             LIMIT 1",
            (trimmed, &norm),
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| format!("Error al buscar producto por código: {e}"))?;

    match matched_product_id {
        Some(pid) => fetch_base_presentation_snapshot_by_product(conn, &pid),
        None => Ok(None),
    }
}

fn base_units_for_count(count: i64, units_per_pack: i64, unit_scale: i64) -> Result<i64, String> {
    if unit_scale > 1 {
        Ok(count)
    } else {
        count
            .checked_mul(units_per_pack.max(1))
            .ok_or_else(|| "Cantidad fuera de rango.".to_string())
    }
}

fn reserved_base_units_for_product(
    conn: &Connection,
    items: &[CartItemState],
    product_id: &str,
    exclude_presentation_id: Option<&str>,
) -> Result<i64, String> {
    let mut total = 0i64;
    for item in items {
        if item.product_id != product_id {
            continue;
        }
        if exclude_presentation_id == Some(item.presentation_id.as_str()) {
            continue;
        }
        let info: Option<(i64, i64)> = conn
            .query_row(
                "SELECT pp.units_per_pack, u.scale
                 FROM product_presentation pp
                 JOIN product p ON p.id = pp.product_id
                 JOIN unit u ON u.id = p.unit_id
                 WHERE pp.id = ?1",
                [&item.presentation_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(|e| format!("Error al consultar presentación en carrito: {e}"))?;
        if let Some((upp, scale)) = info {
            let base = base_units_for_count(item.count, upp, scale)?;
            total = total
                .checked_add(base)
                .ok_or_else(|| "Cantidad fuera de rango.".to_string())?;
        }
    }
    Ok(total)
}

fn add_snapshot_to_cart(
    conn: &Connection,
    store: &CartStore,
    scanner_id: &str,
    snap: PresentationSaleSnapshot,
    count_opt: Option<i64>,
) -> Result<(), String> {
    if snap.list_price_cents.is_none() {
        let label = if snap.is_base {
            snap.product_name.clone()
        } else {
            format!("{} ({})", snap.product_name, snap.presentation_name)
        };
        return Err(format!("'{label}' no tiene precio de venta vigente."));
    }

    let delta_count = count_opt.unwrap_or_else(|| {
        if snap.unit_scale > 1 {
            snap.unit_scale
        } else {
            1
        }
    });
    if delta_count <= 0 {
        return Err("La cantidad a agregar debe ser mayor a cero.".to_string());
    }

    let mut map = store
        .0
        .lock()
        .map_err(|_| "Error interno al acceder a los carritos.".to_string())?;
    let items = map.entry(scanner_id.to_string()).or_default();

    let current_count = items
        .iter()
        .find(|i| i.presentation_id == snap.presentation_id)
        .map(|i| i.count)
        .unwrap_or(0);
    let next_count = current_count
        .checked_add(delta_count)
        .ok_or_else(|| "Cantidad fuera de rango.".to_string())?;

    let next_base_qty = base_units_for_count(next_count, snap.units_per_pack, snap.unit_scale)?;
    let other_reserved = reserved_base_units_for_product(
        conn,
        items,
        &snap.product_id,
        Some(&snap.presentation_id),
    )?;
    let total_needed = other_reserved
        .checked_add(next_base_qty)
        .ok_or_else(|| "Cantidad fuera de rango.".to_string())?;

    if total_needed > snap.available_stock {
        return Err(format!(
            "Stock insuficiente para '{}'. Disponible: {} ({} base).",
            snap.product_name,
            format_qty(snap.available_stock, snap.unit_scale, &snap.unit_symbol),
            snap.available_stock
        ));
    }

    if let Some(existing) = items
        .iter_mut()
        .find(|i| i.presentation_id == snap.presentation_id)
    {
        existing.count = next_count;
    } else {
        items.push(CartItemState {
            product_id: snap.product_id,
            presentation_id: snap.presentation_id,
            count: next_count,
            charged_price_cents: None,
        });
    }

    Ok(())
}

pub fn format_qty(qty: i64, scale: i64, symbol: &str) -> String {
    if scale <= 1 {
        format!("{qty} {symbol}")
    } else {
        let whole = qty / scale;
        let rem = (qty % scale).abs();
        let frac = format!("{rem:03}").trim_end_matches('0').to_string();
        if frac.is_empty() {
            format!("{whole} {symbol}")
        } else {
            format!("{whole}.{frac} {symbol}")
        }
    }
}

pub fn resolve_sale_product_image(
    app_paths: Option<&AppPaths>,
    catalog: Option<&CatalogDb>,
    rel_image_path: Option<&str>,
    barcode: Option<&str>,
) -> Option<String> {
    app_paths
        .and_then(|p| p.resolve_product_image(rel_image_path))
        .or_else(|| {
            let cat = catalog?;
            let bc = barcode?;
            cat.find_image_for_barcode(bc, &util::normalize_barcode(bc))
        })
}

pub fn list_active_carts(
    conn: &Connection,
    store: &CartStore,
    connected_codes: &HashSet<String>,
    app_paths: Option<&AppPaths>,
    catalog: Option<&CatalogDb>,
) -> Result<Vec<ActiveCartDto>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT id, name, code
             FROM scanner
             WHERE is_deleted = 0
             ORDER BY created_at ASC, name ASC",
        )
        .map_err(|e| format!("Error al listar scanners: {e}"))?;

    let scanners: Vec<(String, String, String)> = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .map_err(|e| format!("Error al leer scanners: {e}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("Error al mapear scanners: {e}"))?;

    let raw_carts = store
        .0
        .lock()
        .map_err(|_| "Error interno al leer los carritos.".to_string())?
        .clone();

    let mut result = Vec::with_capacity(scanners.len());

    for (scanner_id, scanner_name, scanner_code) in scanners {
        let state_items = raw_carts.get(&scanner_id).cloned().unwrap_or_default();
        let mut hydrated_items = Vec::with_capacity(state_items.len());
        let mut total_cents = 0i64;

        for item in state_items {
            if let Some(snap) = fetch_presentation_snapshot_by_id(conn, &item.presentation_id)? {
                let list_price = snap.list_price_cents.unwrap_or(0);
                let charged_price = item.charged_price_cents.unwrap_or(list_price);
                let pack_count = if snap.unit_scale > 1 {
                    (item.count / snap.unit_scale).max(1)
                } else {
                    item.count
                };
                let quantity_base =
                    base_units_for_count(item.count, snap.units_per_pack, snap.unit_scale)?;
                let subtotal = compute_sale_line_total_cents(
                    pack_count,
                    quantity_base,
                    charged_price,
                    snap.unit_scale,
                );
                total_cents += subtotal;

                let available_presentations = list_sale_presentations(conn, &snap.product_id)?;
                let image_preview_path = resolve_sale_product_image(
                    app_paths,
                    catalog,
                    snap.image_path.as_deref(),
                    snap.barcode.as_deref(),
                );

                hydrated_items.push(CartItemDto {
                    product_id: snap.product_id,
                    product_name: snap.product_name,
                    presentation_id: snap.presentation_id,
                    presentation_name: snap.presentation_name,
                    units_per_pack: snap.units_per_pack,
                    is_base_presentation: snap.is_base,
                    pack_count,
                    barcode: snap.barcode,
                    sku: snap.sku,
                    unit_code: snap.unit_code,
                    unit_symbol: snap.unit_symbol,
                    unit_scale: snap.unit_scale,
                    quantity: quantity_base,
                    list_price_cents: list_price,
                    charged_price_cents: charged_price,
                    subtotal_cents: subtotal,
                    available_stock: snap.available_stock,
                    image_preview_path,
                    available_presentations,
                });
            }
        }

        let total_items = hydrated_items.len();
        let connected = connected_codes.contains(&scanner_code);
        result.push(ActiveCartDto {
            scanner_id,
            scanner_name,
            scanner_code,
            connected,
            items: hydrated_items,
            total_cents,
            total_items,
        });
    }

    result.sort_by(|a, b| b.connected.cmp(&a.connected));
    Ok(result)
}

pub fn add_product_to_cart(
    conn: &Connection,
    store: &CartStore,
    scanner_id: &str,
    product_id: &str,
    presentation_id_opt: Option<&str>,
    count_opt: Option<i64>,
) -> Result<(), String> {
    ensure_active_scanner(conn, scanner_id)?;
    let snap = match presentation_id_opt.map(str::trim).filter(|s| !s.is_empty()) {
        Some(pres_id) => {
            let s = fetch_presentation_snapshot_by_id(conn, pres_id)?
                .ok_or_else(|| "Presentación no encontrada o archivada.".to_string())?;
            if s.product_id != product_id {
                return Err("La presentación indicada no pertenece al producto.".to_string());
            }
            s
        }
        None => fetch_base_presentation_snapshot_by_product(conn, product_id)?
            .ok_or_else(|| "Producto no encontrado o eliminado.".to_string())?,
    };
    add_snapshot_to_cart(conn, store, scanner_id, snap, count_opt)
}

pub fn add_barcode_to_cart(
    conn: &Connection,
    store: &CartStore,
    scanner_id: &str,
    barcode: &str,
    count_opt: Option<i64>,
) -> Result<(), String> {
    let trimmed = barcode.trim();
    if trimmed.is_empty() {
        return Err("Ingresá o escaneá un código de barras o SKU.".to_string());
    }

    ensure_active_scanner(conn, scanner_id)?;
    let snap = fetch_presentation_snapshot_by_barcode(conn, trimmed)?
        .ok_or_else(|| format!("No se encontró ningún producto activo con código '{trimmed}'."))?;
    add_snapshot_to_cart(conn, store, scanner_id, snap, count_opt)
}

pub fn update_cart_item(
    conn: &Connection,
    store: &CartStore,
    scanner_id: &str,
    product_id: &str,
    presentation_id_opt: Option<&str>,
    count: i64,
    charged_price_cents_opt: Option<i64>,
) -> Result<(), String> {
    if count <= 0 {
        return Err("La cantidad debe ser mayor a cero.".to_string());
    }
    if let Some(price) = charged_price_cents_opt {
        if price < 0 {
            return Err("El precio cobrado no puede ser negativo.".to_string());
        }
    }

    let mut map = store
        .0
        .lock()
        .map_err(|_| "Error interno al acceder a los carritos.".to_string())?;
    let items = map
        .get_mut(scanner_id)
        .ok_or_else(|| "El carrito no tiene ítems.".to_string())?;

    let target_idx = match presentation_id_opt.map(str::trim).filter(|s| !s.is_empty()) {
        Some(pres_id) => items.iter().position(|i| i.presentation_id == pres_id),
        None => items.iter().position(|i| i.product_id == product_id),
    }
    .ok_or_else(|| "El producto no está en el carrito.".to_string())?;

    let target_pres_id = items[target_idx].presentation_id.clone();
    let snap = fetch_presentation_snapshot_by_id(conn, &target_pres_id)?
        .ok_or_else(|| "Producto no encontrado o eliminado.".to_string())?;

    let next_base_qty = base_units_for_count(count, snap.units_per_pack, snap.unit_scale)?;
    let other_reserved =
        reserved_base_units_for_product(conn, items, &snap.product_id, Some(&target_pres_id))?;
    let total_needed = other_reserved
        .checked_add(next_base_qty)
        .ok_or_else(|| "Cantidad fuera de rango.".to_string())?;

    if total_needed > snap.available_stock {
        return Err(format!(
            "Stock insuficiente para '{}'. Disponible: {}.",
            snap.product_name,
            format_qty(snap.available_stock, snap.unit_scale, &snap.unit_symbol)
        ));
    }

    let item = &mut items[target_idx];
    item.count = count;
    if let Some(price) = charged_price_cents_opt {
        item.charged_price_cents = Some(price);
    }

    Ok(())
}

pub fn change_cart_item_presentation(
    conn: &Connection,
    store: &CartStore,
    scanner_id: &str,
    from_presentation_id: &str,
    to_presentation_id: &str,
) -> Result<(), String> {
    ensure_active_scanner(conn, scanner_id)?;
    let from_id = from_presentation_id.trim();
    let to_id = to_presentation_id.trim();
    if from_id.is_empty() || to_id.is_empty() {
        return Err("Indicá las presentaciones de origen y destino.".to_string());
    }
    if from_id == to_id {
        return Ok(());
    }

    let from_snap = fetch_presentation_snapshot_by_id(conn, from_id)?
        .ok_or_else(|| "La presentación actual no existe o fue archivada.".to_string())?;
    let to_snap = fetch_presentation_snapshot_by_id(conn, to_id)?
        .ok_or_else(|| "La presentación elegida no existe o fue archivada.".to_string())?;

    if from_snap.product_id != to_snap.product_id {
        return Err("Las presentaciones deben pertenecer al mismo producto.".to_string());
    }
    if to_snap.list_price_cents.is_none() {
        return Err(format!(
            "'{} ({})' no tiene precio de venta vigente.",
            to_snap.product_name, to_snap.presentation_name
        ));
    }

    let mut map = store
        .0
        .lock()
        .map_err(|_| "Error interno al acceder a los carritos.".to_string())?;
    let items = map
        .get_mut(scanner_id)
        .ok_or_else(|| "El carrito no tiene ítems.".to_string())?;

    let from_idx = items
        .iter()
        .position(|i| i.presentation_id == from_id)
        .ok_or_else(|| "La línea no está en el carrito.".to_string())?;
    let from_count = items[from_idx].count;

    if let Some(to_idx) = items.iter().position(|i| i.presentation_id == to_id) {
        let merged_count = items[to_idx]
            .count
            .checked_add(from_count)
            .ok_or_else(|| "Cantidad fuera de rango.".to_string())?;
        let next_base_qty =
            base_units_for_count(merged_count, to_snap.units_per_pack, to_snap.unit_scale)?;
        // Exclude both source and destination lines while summing remaining reservations
        let mut other_reserved = 0i64;
        for (idx, it) in items.iter().enumerate() {
            if idx == from_idx || idx == to_idx || it.product_id != to_snap.product_id {
                continue;
            }
            let info: Option<(i64, i64)> = conn
                .query_row(
                    "SELECT pp.units_per_pack, u.scale
                     FROM product_presentation pp
                     JOIN product p ON p.id = pp.product_id
                     JOIN unit u ON u.id = p.unit_id
                     WHERE pp.id = ?1",
                    [&it.presentation_id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()
                .map_err(|e| format!("Error al consultar presentación en carrito: {e}"))?;
            if let Some((upp, scale)) = info {
                other_reserved = other_reserved
                    .checked_add(base_units_for_count(it.count, upp, scale)?)
                    .ok_or_else(|| "Cantidad fuera de rango.".to_string())?;
            }
        }
        if other_reserved + next_base_qty > to_snap.available_stock {
            return Err(format!(
                "Stock insuficiente para '{}'. Disponible: {}.",
                to_snap.product_name,
                format_qty(to_snap.available_stock, to_snap.unit_scale, &to_snap.unit_symbol)
            ));
        }

        items[to_idx].count = merged_count;
        items.remove(from_idx);
    } else {
        let next_base_qty =
            base_units_for_count(from_count, to_snap.units_per_pack, to_snap.unit_scale)?;
        let other_reserved =
            reserved_base_units_for_product(conn, items, &to_snap.product_id, Some(from_id))?;
        if other_reserved + next_base_qty > to_snap.available_stock {
            return Err(format!(
                "Stock insuficiente para '{}'. Disponible: {}.",
                to_snap.product_name,
                format_qty(to_snap.available_stock, to_snap.unit_scale, &to_snap.unit_symbol)
            ));
        }

        items[from_idx].presentation_id = to_snap.presentation_id;
        items[from_idx].charged_price_cents = None;
    }

    Ok(())
}

pub fn remove_cart_item(
    store: &CartStore,
    scanner_id: &str,
    product_id: &str,
    presentation_id_opt: Option<&str>,
) -> Result<(), String> {
    let mut map = store
        .0
        .lock()
        .map_err(|_| "Error interno al acceder a los carritos.".to_string())?;
    if let Some(items) = map.get_mut(scanner_id) {
        if let Some(pres_id) = presentation_id_opt.map(str::trim).filter(|s| !s.is_empty()) {
            items.retain(|i| i.presentation_id != pres_id);
        } else {
            items.retain(|i| i.product_id != product_id);
        }
    }
    Ok(())
}

pub fn remove_last_cart_item(store: &CartStore, scanner_id: &str) -> Result<bool, String> {
    let mut map = store
        .0
        .lock()
        .map_err(|_| "Error interno al acceder a los carritos.".to_string())?;
    let Some(items) = map.get_mut(scanner_id) else {
        return Ok(false);
    };
    Ok(items.pop().is_some())
}

pub fn clear_cart(store: &CartStore, scanner_id: &str) -> Result<(), String> {
    let mut map = store
        .0
        .lock()
        .map_err(|_| "Error interno al acceder a los carritos.".to_string())?;
    map.remove(scanner_id);
    Ok(())
}

struct ResolvedSaleLine {
    product_id: String,
    product_name: String,
    presentation_id: String,
    unit_symbol: String,
    unit_scale: i64,
    pack_count: i64,
    quantity: i64,
    list_price_cents: i64,
    charged_price_cents: i64,
    subtotal_cents: i64,
}

/// Executes an atomic FEFO sale inside an open SQLite transaction.
/// Used both for cart checkouts and replacement sales on returns/exchanges.
pub fn execute_fefo_sale(
    tx: &Transaction<'_>,
    scanner_id: &str,
    items: &[SaleItemInput],
    now: &str,
) -> Result<CheckoutResultDto, String> {
    if items.is_empty() {
        return Err("No se puede registrar una venta vacía.".to_string());
    }

    ensure_active_scanner(tx, scanner_id)?;

    let mut resolved = Vec::with_capacity(items.len());
    let mut total_cents = 0i64;

    for input in items {
        let snap = match input
            .presentation_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(pres_id) => {
                let s = fetch_presentation_snapshot_by_id(tx, pres_id)?
                    .ok_or_else(|| "Una de las presentaciones ya no existe o fue archivada.".to_string())?;
                if s.product_id != input.product_id {
                    return Err("La presentación indicada no pertenece al producto.".to_string());
                }
                s
            }
            None => fetch_base_presentation_snapshot_by_product(tx, &input.product_id)?
                .ok_or_else(|| "Uno de los productos ya no existe o fue eliminado.".to_string())?,
        };

        let (pack_count, quantity_base) = if snap.unit_scale > 1 {
            if input.quantity <= 0 {
                return Err("Todas las cantidades de la venta deben ser mayores a cero.".to_string());
            }
            ((input.quantity / snap.unit_scale).max(1), input.quantity)
        } else if let Some(pc) = input.pack_count {
            if pc <= 0 {
                return Err("Todas las cantidades de la venta deben ser mayores a cero.".to_string());
            }
            let qty = pc
                .checked_mul(snap.units_per_pack.max(1))
                .ok_or_else(|| "Cantidad fuera de rango.".to_string())?;
            (pc, qty)
        } else {
            if input.quantity <= 0 {
                return Err("Todas las cantidades de la venta deben ser mayores a cero.".to_string());
            }
            let upp = snap.units_per_pack.max(1);
            if upp == 1 {
                (input.quantity, input.quantity)
            } else {
                if input.quantity % upp != 0 {
                    return Err(format!(
                        "La cantidad para '{} ({})' debe ser múltiplo de {upp}.",
                        snap.product_name, snap.presentation_name
                    ));
                }
                (input.quantity / upp, input.quantity)
            }
        };

        let list_price = snap.list_price_cents.ok_or_else(|| {
            format!(
                "El producto '{}' no tiene precio de venta vigente.",
                snap.product_name
            )
        })?;
        let charged_price = input.charged_price_cents.unwrap_or(list_price);
        if charged_price < 0 {
            return Err(format!(
                "El precio cobrado de '{}' no puede ser negativo.",
                snap.product_name
            ));
        }

        let subtotal = compute_sale_line_total_cents(
            pack_count,
            quantity_base,
            charged_price,
            snap.unit_scale,
        );
        total_cents += subtotal;

        resolved.push(ResolvedSaleLine {
            product_id: snap.product_id,
            product_name: snap.product_name,
            presentation_id: snap.presentation_id,
            unit_symbol: snap.unit_symbol,
            unit_scale: snap.unit_scale,
            pack_count,
            quantity: quantity_base,
            list_price_cents: list_price,
            charged_price_cents: charged_price,
            subtotal_cents: subtotal,
        });
    }

    let sale_id = db::new_id();
    tx.execute(
        "INSERT INTO sale (id, scanner_id, total_cents, status, created_at)
         VALUES (?1, ?2, ?3, 'COMPLETED', ?4)",
        (&sale_id, scanner_id, total_cents, now),
    )
    .map_err(|e| format!("Error al crear la venta: {e}"))?;

    for line in resolved {
        let sale_item_id = db::new_id();
        let _ = line.subtotal_cents;
        tx.execute(
            "INSERT INTO sale_item (
                id, sale_id, product_id, presentation_id, pack_count,
                quantity, list_price_cents, charged_price_cents
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            (
                &sale_item_id,
                &sale_id,
                &line.product_id,
                &line.presentation_id,
                line.pack_count,
                line.quantity,
                line.list_price_cents,
                line.charged_price_cents,
            ),
        )
        .map_err(|e| format!("Error al guardar ítem de venta: {e}"))?;

        let mut stmt = tx
            .prepare(
                "SELECT id, quantity, unit_cost_mcents
                 FROM batch
                 WHERE product_id = ?1 AND quantity > 0
                 ORDER BY CASE WHEN expiry_date IS NULL THEN 1 ELSE 0 END ASC,
                          expiry_date ASC,
                          received_at ASC,
                          id ASC",
            )
            .map_err(|e| format!("Error al consultar lotes FEFO: {e}"))?;

        let batches: Vec<(String, i64, i64)> = stmt
            .query_map([&line.product_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .map_err(|e| format!("Error al leer lotes FEFO: {e}"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("Error al mapear lotes FEFO: {e}"))?;
        drop(stmt);

        let mut remaining = line.quantity;

        for (batch_id, batch_qty, batch_unit_cost_mcents) in batches {
            if remaining == 0 {
                break;
            }
            let take = remaining.min(batch_qty);
            remaining -= take;

            tx.execute(
                "UPDATE batch SET quantity = quantity - ?1 WHERE id = ?2",
                (take, &batch_id),
            )
            .map_err(|e| format!("Error al descontar lote: {e}"))?;

            tx.execute(
                "INSERT INTO sale_item_batch (sale_item_id, batch_id, quantity, unit_cost_mcents)
                 VALUES (?1, ?2, ?3, ?4)",
                (&sale_item_id, &batch_id, take, batch_unit_cost_mcents),
            )
            .map_err(|e| format!("Error al registrar costo por lote: {e}"))?;

            tx.execute(
                "INSERT INTO stock_movement (
                    id, product_id, batch_id, quantity_delta, reason,
                    scanner_id, reference_type, reference_id, note, created_at
                 ) VALUES (?1, ?2, ?3, ?4, 'SALE', ?5, 'SALE', ?6, NULL, ?7)",
                (
                    db::new_id(),
                    &line.product_id,
                    &batch_id,
                    -take,
                    scanner_id,
                    &sale_id,
                    now,
                ),
            )
            .map_err(|e| format!("Error al registrar movimiento de stock: {e}"))?;
        }

        if remaining > 0 {
            return Err(format!(
                "Stock insuficiente para '{}': faltan {}.",
                line.product_name,
                format_qty(remaining, line.unit_scale, &line.unit_symbol)
            ));
        }
    }

    Ok(CheckoutResultDto {
        sale_id,
        total_cents,
        created_at: now.to_string(),
    })
}

pub fn checkout_cart(
    conn: &mut Connection,
    store: &CartStore,
    scanner_id: &str,
) -> Result<CheckoutResultDto, String> {
    let state_items = {
        let map = store
            .0
            .lock()
            .map_err(|_| "Error interno al acceder a los carritos.".to_string())?;
        let items = map.get(scanner_id).cloned().unwrap_or_default();
        if items.is_empty() {
            return Err("El carrito está vacío.".to_string());
        }
        items
    };

    let mut items = Vec::with_capacity(state_items.len());
    for i in state_items {
        let snap = fetch_presentation_snapshot_by_id(conn, &i.presentation_id)?
            .ok_or_else(|| "Una de las presentaciones del carrito ya no existe.".to_string())?;
        let (pack_count_opt, quantity_base) = if snap.unit_scale > 1 {
            (None, i.count)
        } else {
            let qty = base_units_for_count(i.count, snap.units_per_pack, snap.unit_scale)?;
            (Some(i.count), qty)
        };
        items.push(SaleItemInput {
            product_id: i.product_id,
            presentation_id: Some(i.presentation_id),
            pack_count: pack_count_opt,
            quantity: quantity_base,
            charged_price_cents: i.charged_price_cents,
        });
    }

    let now = db::now_utc_iso(conn).map_err(|e| format!("Error al obtener fecha UTC: {e}"))?;
    let tx = conn
        .transaction()
        .map_err(|e| format!("Error al iniciar transacción de venta: {e}"))?;

    let result = execute_fefo_sale(&tx, scanner_id, &items, &now)?;
    tx.commit()
        .map_err(|e| format!("Error al confirmar la venta: {e}"))?;

    clear_cart(store, scanner_id)?;
    Ok(result)
}
