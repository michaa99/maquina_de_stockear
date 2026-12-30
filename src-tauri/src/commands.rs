use std::collections::HashMap;

use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::carts::{self, ActiveCartDto, CartStore, CheckoutResultDto, SaleItemInput};
use crate::db::{self, Db};
use crate::hid_scanners::{self, DetectedUsbDeviceDto, HidScannerState};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppConfigSummaryDto {
    pub business_name: Option<String>,
    pub expiry_alert_days: i64,
    pub has_admin_password: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExpiringBatchDto {
    pub batch_id: String,
    pub product_id: String,
    pub product_name: String,
    pub barcode: Option<String>,
    pub unit_code: String,
    pub unit_symbol: String,
    pub unit_scale: i64,
    pub expiry_date: String,
    pub quantity: i64,
    pub days_until_expiry: i64,
    pub is_expired: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScannerDto {
    pub id: String,
    pub name: String,
    pub code: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProductSearchDto {
    pub id: String,
    pub name: String,
    pub brand: Option<String>,
    pub barcode: Option<String>,
    pub sku: Option<String>,
    pub unit_code: String,
    pub unit_symbol: String,
    pub unit_scale: i64,
    pub is_perishable: bool,
    pub sale_price_cents: Option<i64>,
    pub stock_quantity: i64,
    pub image_preview_path: Option<String>,
    pub presentations: Vec<carts::SalePresentationDto>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TodaySaleItemSummaryDto {
    pub product_name: String,
    pub presentation_name: String,
    pub units_per_pack: i64,
    pub pack_count: i64,
    pub quantity: i64,
    pub unit_symbol: String,
    pub unit_scale: i64,
    pub charged_price_cents: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TodaySaleDto {
    pub id: String,
    pub scanner_id: String,
    pub scanner_name: String,
    pub total_cents: i64,
    pub status: String,
    pub created_at: String,
    pub cancelled_at: Option<String>,
    pub item_count: usize,
    pub has_returns: bool,
    pub items_summary: Vec<TodaySaleItemSummaryDto>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SaleDetailItemDto {
    pub id: String,
    pub product_id: String,
    pub product_name: String,
    pub presentation_id: String,
    pub presentation_name: String,
    pub units_per_pack: i64,
    pub pack_count: i64,
    pub unit_code: String,
    pub unit_symbol: String,
    pub unit_scale: i64,
    pub quantity: i64,
    pub returned_quantity: i64,
    pub list_price_cents: i64,
    pub charged_price_cents: i64,
    pub subtotal_cents: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SaleReturnSummaryDto {
    pub id: String,
    pub replacement_sale_id: Option<String>,
    pub scanner_name: String,
    pub note: Option<String>,
    pub created_at: String,
    pub total_refund_cents: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SaleDetailDto {
    pub id: String,
    pub scanner_id: String,
    pub scanner_name: String,
    pub total_cents: i64,
    pub status: String,
    pub created_at: String,
    pub cancelled_at: Option<String>,
    pub items: Vec<SaleDetailItemDto>,
    pub returns: Vec<SaleReturnSummaryDto>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReturnItemInput {
    pub sale_item_id: String,
    pub quantity: i64,
    pub reason: String,
    pub destination: String,
    pub refund_cents: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateSaleReturnInput {
    pub sale_id: String,
    pub scanner_id: String,
    pub note: Option<String>,
    pub items: Vec<ReturnItemInput>,
    pub replacement_items: Vec<SaleItemInput>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateSaleReturnResultDto {
    pub return_id: String,
    pub replacement_sale_id: Option<String>,
    pub replacement_total_cents: i64,
    pub total_refund_cents: i64,
}

fn read_config_value(conn: &Connection, key: &str) -> Result<Option<String>, String> {
    conn.query_row(
        "SELECT value FROM app_config WHERE key = ?1",
        [key],
        |r| r.get(0),
    )
    .optional()
    .map_err(|e| format!("Error al leer configuración '{key}': {e}"))
}

pub fn get_app_config_summary_svc(conn: &Connection) -> Result<AppConfigSummaryDto, String> {
    let business_name = read_config_value(conn, "business_name")?;
    let expiry_alert_days = read_config_value(conn, "expiry_alert_days")?
        .and_then(|v| v.parse::<i64>().ok())
        .filter(|&d| (1..=365).contains(&d))
        .unwrap_or(14);
    let has_admin_password = read_config_value(conn, "admin_password_hash")?.is_some();

    Ok(AppConfigSummaryDto {
        business_name,
        expiry_alert_days,
        has_admin_password,
    })
}

pub fn set_expiry_alert_days_svc(conn: &Connection, days: i64) -> Result<i64, String> {
    if !(1..=365).contains(&days) {
        return Err("El plazo de vencimientos debe estar entre 1 y 365 días.".to_string());
    }

    conn.execute(
        "INSERT INTO app_config (key, value) VALUES ('expiry_alert_days', ?1)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        [days.to_string()],
    )
    .map_err(|e| format!("Error al guardar plazo de vencimientos: {e}"))?;

    Ok(days)
}

pub fn get_expiring_batches_svc(
    conn: &Connection,
    days_opt: Option<i64>,
) -> Result<Vec<ExpiringBatchDto>, String> {
    let days = match days_opt {
        Some(d) => {
            if !(1..=365).contains(&d) {
                return Err("El plazo de vencimientos debe estar entre 1 y 365 días.".to_string());
            }
            d
        }
        None => get_app_config_summary_svc(conn)?.expiry_alert_days,
    };

    let offset = format!("+{days} days");
    let mut stmt = conn
        .prepare(
            "SELECT b.id,
                    b.product_id,
                    p.name,
                    p.barcode,
                    u.code,
                    u.symbol,
                    u.scale,
                    b.expiry_date,
                    b.quantity,
                    CAST(julianday(b.expiry_date) - julianday(date('now', 'localtime')) AS INTEGER) AS days_until
             FROM batch b
             JOIN product p ON p.id = b.product_id
             JOIN unit u ON u.id = p.unit_id
             WHERE b.quantity > 0
               AND p.is_deleted = 0
               AND b.expiry_date IS NOT NULL
               AND b.expiry_date <= date('now', 'localtime', ?1)
             ORDER BY b.expiry_date ASC, p.name ASC",
        )
        .map_err(|e| format!("Error al preparar consulta de vencimientos: {e}"))?;

    let rows = stmt
        .query_map([offset], |r| {
            let days_until_expiry: i64 = r.get(9)?;
            Ok(ExpiringBatchDto {
                batch_id: r.get(0)?,
                product_id: r.get(1)?,
                product_name: r.get(2)?,
                barcode: r.get(3)?,
                unit_code: r.get(4)?,
                unit_symbol: r.get(5)?,
                unit_scale: r.get(6)?,
                expiry_date: r.get(7)?,
                quantity: r.get(8)?,
                days_until_expiry,
                is_expired: days_until_expiry < 0,
            })
        })
        .map_err(|e| format!("Error al consultar lotes próximos a vencer: {e}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("Error al mapear vencimientos: {e}"))?;

    Ok(rows)
}

pub fn write_off_expired_batch_svc(
    conn: &mut Connection,
    batch_id: &str,
    quantity_opt: Option<i64>,
    scanner_id_opt: Option<&str>,
    note_opt: Option<&str>,
) -> Result<(), String> {
    let now = db::now_utc_iso(conn).map_err(|e| format!("Error al obtener fecha UTC: {e}"))?;
    let tx = conn
        .transaction()
        .map_err(|e| format!("Error al iniciar transacción de baja: {e}"))?;

    let row: Option<(String, i64)> = tx
        .query_row(
            "SELECT product_id, quantity FROM batch WHERE id = ?1",
            [batch_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(|e| format!("Error al buscar el lote: {e}"))?;

    let (product_id, current_qty) =
        row.ok_or_else(|| "El lote seleccionado no existe.".to_string())?;
    if current_qty <= 0 {
        return Err("El lote ya no tiene stock disponible.".to_string());
    }

    let qty = quantity_opt.unwrap_or(current_qty);
    if qty <= 0 || qty > current_qty {
        return Err(format!(
            "La cantidad a dar de baja debe estar entre 1 y {current_qty}."
        ));
    }

    if let Some(sid) = scanner_id_opt {
        let exists: Option<String> = tx
            .query_row(
                "SELECT id FROM scanner WHERE id = ?1 AND is_deleted = 0",
                [sid],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| format!("Error al validar scanner: {e}"))?;
        if exists.is_none() {
            return Err("El scanner indicado no existe o fue eliminado.".to_string());
        }
    }

    tx.execute(
        "UPDATE batch SET quantity = quantity - ?1 WHERE id = ?2",
        (qty, batch_id),
    )
    .map_err(|e| format!("Error al descontar el lote: {e}"))?;

    let clean_note = note_opt
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Baja por vencimiento");

    tx.execute(
        "INSERT INTO stock_movement (
            id, product_id, batch_id, quantity_delta, reason,
            scanner_id, reference_type, reference_id, note, created_at
         ) VALUES (?1, ?2, ?3, ?4, 'WASTE_EXPIRED', ?5, NULL, NULL, ?6, ?7)",
        (
            db::new_id(),
            &product_id,
            batch_id,
            -qty,
            scanner_id_opt,
            clean_note,
            &now,
        ),
    )
    .map_err(|e| format!("Error al registrar movimiento de baja: {e}"))?;

    tx.commit()
        .map_err(|e| format!("Error al confirmar la baja: {e}"))?;
    Ok(())
}

pub fn list_scanners_svc(conn: &Connection) -> Result<Vec<ScannerDto>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT id, name, code, created_at
             FROM scanner
             WHERE is_deleted = 0
             ORDER BY created_at ASC, name ASC",
        )
        .map_err(|e| format!("Error al listar scanners: {e}"))?;

    let scanners = stmt
        .query_map([], |r| {
            Ok(ScannerDto {
                id: r.get(0)?,
                name: r.get(1)?,
                code: r.get(2)?,
                created_at: r.get(3)?,
            })
        })
        .map_err(|e| format!("Error al consultar scanners: {e}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("Error al mapear scanners: {e}"))?;

    Ok(scanners)
}

pub fn create_scanner_svc(conn: &Connection, name: &str, code: &str) -> Result<ScannerDto, String> {
    let name = name.trim();
    let code = code.trim();
    if name.is_empty() || code.is_empty() {
        return Err("El nombre y código del scanner son obligatorios.".to_string());
    }

    let id = db::new_id();
    let now = db::now_utc_iso(conn).map_err(|e| format!("Error al obtener fecha UTC: {e}"))?;

    conn.execute(
        "INSERT INTO scanner (id, name, code, is_deleted, created_at)
         VALUES (?1, ?2, ?3, 0, ?4)",
        (&id, name, code, &now),
    )
    .map_err(|e| {
        if e.to_string().contains("UNIQUE") {
            format!("Ya existe un scanner activo con el código '{code}'.")
        } else {
            format!("Error al crear scanner: {e}")
        }
    })?;

    Ok(ScannerDto {
        id,
        name: name.to_string(),
        code: code.to_string(),
        created_at: now,
    })
}

pub fn search_products_for_sale_svc(
    conn: &Connection,
    query: &str,
    app_paths: Option<&db::AppPaths>,
    catalog: Option<&crate::catalog::CatalogDb>,
) -> Result<Vec<ProductSearchDto>, String> {
    let q = query.trim();
    let q_text = crate::util::normalize_search_text(q);
    let q_norm_bc = crate::util::normalize_barcode(q);

    let mut stmt = conn
        .prepare(
            "SELECT p.id,
                    p.name,
                    p.brand,
                    p.barcode,
                    p.sku,
                    u.code,
                    u.symbol,
                    u.scale,
                    p.is_perishable,
                    sp.price_cents,
                    COALESCE((SELECT SUM(b.quantity) FROM batch b WHERE b.product_id = p.id), 0) AS stock,
                    p.image_path
             FROM product p
             JOIN unit u ON u.id = p.unit_id
             LEFT JOIN product_presentation pp ON pp.product_id = p.id AND pp.is_base = 1 AND pp.is_deleted = 0
             LEFT JOIN sale_price sp ON sp.presentation_id = pp.id AND sp.end_date IS NULL
             WHERE p.is_deleted = 0
             ORDER BY p.name ASC",
        )
        .map_err(|e| format!("Error al preparar búsqueda de productos: {e}"))?;

    let raw_rows = stmt
        .query_map([], |r| {
            let perishable: i64 = r.get(8)?;
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, Option<String>>(2)?,
                r.get::<_, Option<String>>(3)?,
                r.get::<_, Option<String>>(4)?,
                r.get::<_, String>(5)?,
                r.get::<_, String>(6)?,
                r.get::<_, i64>(7)?,
                perishable == 1,
                r.get::<_, Option<i64>>(9)?,
                r.get::<_, i64>(10)?,
                r.get::<_, Option<String>>(11)?,
            ))
        })
        .map_err(|e| format!("Error al buscar productos: {e}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("Error al mapear productos: {e}"))?;

    let mut rows = Vec::new();
    for (
        id,
        name,
        brand,
        barcode,
        sku,
        unit_code,
        unit_symbol,
        unit_scale,
        is_perishable,
        sale_price_cents,
        stock_quantity,
        rel_image_path,
    ) in raw_rows
    {
        let presentations = carts::list_sale_presentations(conn, &id)?;
        if !q.is_empty() {
            let name_match = crate::util::normalize_search_text(&name).contains(&q_text);
            let brand_match = brand
                .as_deref()
                .is_some_and(|b| crate::util::normalize_search_text(b).contains(&q_text));
            let sku_match = sku
                .as_deref()
                .is_some_and(|s| s.to_lowercase().contains(&q.to_lowercase()));
            let prod_bc_match = barcode.as_deref().is_some_and(|bc| {
                let bt = bc.trim();
                let bn = crate::util::normalize_barcode(bt);
                bt.contains(q) || (!q_norm_bc.is_empty() && bn == q_norm_bc)
            });
            let pres_bc_match = presentations.iter().any(|pr| {
                pr.barcode.as_deref().is_some_and(|bc| {
                    let bt = bc.trim();
                    let bn = crate::util::normalize_barcode(bt);
                    bt.contains(q) || (!q_norm_bc.is_empty() && bn == q_norm_bc)
                })
            });
            if !name_match && !brand_match && !sku_match && !prod_bc_match && !pres_bc_match {
                continue;
            }
        }

        let fallback_bc = barcode
            .as_deref()
            .or_else(|| presentations.iter().find_map(|p| p.barcode.as_deref()));
        let image_preview_path = carts::resolve_sale_product_image(
            app_paths,
            catalog,
            rel_image_path.as_deref(),
            fallback_bc,
        );

        rows.push(ProductSearchDto {
            id,
            name,
            brand,
            barcode,
            sku,
            unit_code,
            unit_symbol,
            unit_scale,
            is_perishable,
            sale_price_cents,
            stock_quantity,
            image_preview_path,
            presentations,
        });
        if rows.len() >= 30 {
            break;
        }
    }

    Ok(rows)
}

pub fn get_today_sales_svc(conn: &Connection) -> Result<Vec<TodaySaleDto>, String> {
    let (start_utc, end_utc) =
        db::local_day_utc_bounds(conn).map_err(|e| format!("Error al calcular fecha del día: {e}"))?;

    let mut stmt = conn
        .prepare(
            "SELECT s.id,
                    s.scanner_id,
                    sc.name,
                    s.total_cents,
                    s.status,
                    s.created_at,
                    s.cancelled_at,
                    EXISTS(SELECT 1 FROM sale_return sr WHERE sr.sale_id = s.id) AS has_returns
             FROM sale s
             JOIN scanner sc ON sc.id = s.scanner_id
             WHERE s.created_at >= ?1 AND s.created_at < ?2
             ORDER BY s.created_at DESC",
        )
        .map_err(|e| format!("Error al consultar ventas del día: {e}"))?;

    let headers: Vec<(String, String, String, i64, String, String, Option<String>, bool)> = stmt
        .query_map((&start_utc, &end_utc), |r| {
            let has_ret: i64 = r.get(7)?;
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
                r.get(6)?,
                has_ret == 1,
            ))
        })
        .map_err(|e| format!("Error al leer ventas del día: {e}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("Error al mapear ventas del día: {e}"))?;

    let mut item_stmt = conn
        .prepare(
            "SELECT p.name, pp.name, pp.units_per_pack, si.pack_count, si.quantity, u.symbol, u.scale, si.charged_price_cents
             FROM sale_item si
             JOIN product p ON p.id = si.product_id
             JOIN product_presentation pp ON pp.id = si.presentation_id
             JOIN unit u ON u.id = p.unit_id
             WHERE si.sale_id = ?1
             ORDER BY si.rowid ASC",
        )
        .map_err(|e| format!("Error al consultar ítems de venta: {e}"))?;

    let mut sales = Vec::with_capacity(headers.len());

    for (id, scanner_id, scanner_name, total_cents, status, created_at, cancelled_at, has_returns) in
        headers
    {
        let items_summary = item_stmt
            .query_map([&id], |r| {
                Ok(TodaySaleItemSummaryDto {
                    product_name: r.get(0)?,
                    presentation_name: r.get(1)?,
                    units_per_pack: r.get(2)?,
                    pack_count: r.get(3)?,
                    quantity: r.get(4)?,
                    unit_symbol: r.get(5)?,
                    unit_scale: r.get(6)?,
                    charged_price_cents: r.get(7)?,
                })
            })
            .map_err(|e| format!("Error al leer ítems de venta: {e}"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("Error al mapear ítems de venta: {e}"))?;

        let item_count = items_summary.len();
        sales.push(TodaySaleDto {
            id,
            scanner_id,
            scanner_name,
            total_cents,
            status,
            created_at,
            cancelled_at,
            item_count,
            has_returns,
            items_summary,
        });
    }

    Ok(sales)
}

pub fn get_sale_detail_svc(conn: &Connection, sale_id: &str) -> Result<SaleDetailDto, String> {
    let header: Option<(String, String, String, i64, String, String, Option<String>)> = conn
        .query_row(
            "SELECT s.id, s.scanner_id, sc.name, s.total_cents, s.status, s.created_at, s.cancelled_at
             FROM sale s
             JOIN scanner sc ON sc.id = s.scanner_id
             WHERE s.id = ?1",
            [sale_id],
            |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                    r.get(6)?,
                ))
            },
        )
        .optional()
        .map_err(|e| format!("Error al consultar detalle de venta: {e}"))?;

    let (id, scanner_id, scanner_name, total_cents, status, created_at, cancelled_at) =
        header.ok_or_else(|| "La venta no existe.".to_string())?;

    let mut item_stmt = conn
        .prepare(
            "SELECT si.id,
                    si.product_id,
                    p.name,
                    si.presentation_id,
                    pp.name,
                    pp.units_per_pack,
                    si.pack_count,
                    u.code,
                    u.symbol,
                    u.scale,
                    si.quantity,
                    COALESCE((SELECT SUM(sri.quantity) FROM sale_return_item sri WHERE sri.sale_item_id = si.id), 0) AS returned_qty,
                    si.list_price_cents,
                    si.charged_price_cents
             FROM sale_item si
             JOIN product p ON p.id = si.product_id
             JOIN product_presentation pp ON pp.id = si.presentation_id
             JOIN unit u ON u.id = p.unit_id
             WHERE si.sale_id = ?1
             ORDER BY si.rowid ASC",
        )
        .map_err(|e| format!("Error al consultar ítems de la venta: {e}"))?;

    let items = item_stmt
        .query_map([sale_id], |r| {
            let pack_count: i64 = r.get(6)?;
            let unit_scale: i64 = r.get(9)?;
            let quantity: i64 = r.get(10)?;
            let charged_price_cents: i64 = r.get(13)?;
            Ok(SaleDetailItemDto {
                id: r.get(0)?,
                product_id: r.get(1)?,
                product_name: r.get(2)?,
                presentation_id: r.get(3)?,
                presentation_name: r.get(4)?,
                units_per_pack: r.get(5)?,
                pack_count,
                unit_code: r.get(7)?,
                unit_symbol: r.get(8)?,
                unit_scale,
                quantity,
                returned_quantity: r.get(11)?,
                list_price_cents: r.get(12)?,
                charged_price_cents,
                subtotal_cents: carts::compute_sale_line_total_cents(
                    pack_count,
                    quantity,
                    charged_price_cents,
                    unit_scale,
                ),
            })
        })
        .map_err(|e| format!("Error al leer ítems de la venta: {e}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("Error al mapear ítems de la venta: {e}"))?;

    let mut ret_stmt = conn
        .prepare(
            "SELECT sr.id,
                    sr.replacement_sale_id,
                    sc.name,
                    sr.note,
                    sr.created_at,
                    COALESCE((SELECT SUM(sri.refund_cents) FROM sale_return_item sri WHERE sri.return_id = sr.id), 0) AS total_refund
             FROM sale_return sr
             JOIN scanner sc ON sc.id = sr.scanner_id
             WHERE sr.sale_id = ?1
             ORDER BY sr.created_at DESC",
        )
        .map_err(|e| format!("Error al consultar devoluciones de la venta: {e}"))?;

    let returns = ret_stmt
        .query_map([sale_id], |r| {
            Ok(SaleReturnSummaryDto {
                id: r.get(0)?,
                replacement_sale_id: r.get(1)?,
                scanner_name: r.get(2)?,
                note: r.get(3)?,
                created_at: r.get(4)?,
                total_refund_cents: r.get(5)?,
            })
        })
        .map_err(|e| format!("Error al leer devoluciones: {e}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("Error al mapear devoluciones: {e}"))?;

    Ok(SaleDetailDto {
        id,
        scanner_id,
        scanner_name,
        total_cents,
        status,
        created_at,
        cancelled_at,
        items,
        returns,
    })
}

pub fn cancel_sale_svc(
    conn: &mut Connection,
    sale_id: &str,
    note_opt: Option<&str>,
) -> Result<(), String> {
    let now = db::now_utc_iso(conn).map_err(|e| format!("Error al obtener fecha UTC: {e}"))?;
    let tx = conn
        .transaction()
        .map_err(|e| format!("Error al iniciar transacción de anulación: {e}"))?;

    let sale_row: Option<(String, String)> = tx
        .query_row(
            "SELECT scanner_id, status FROM sale WHERE id = ?1",
            [sale_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(|e| format!("Error al buscar la venta: {e}"))?;

    let (scanner_id, status) = sale_row.ok_or_else(|| "La venta no existe.".to_string())?;
    if status != "COMPLETED" {
        return Err("La venta ya se encuentra anulada.".to_string());
    }

    let return_count: i64 = tx
        .query_row(
            "SELECT COUNT(*) FROM sale_return WHERE sale_id = ?1",
            [sale_id],
            |r| r.get(0),
        )
        .map_err(|e| format!("Error al verificar devoluciones asociadas: {e}"))?;
    if return_count > 0 {
        return Err(
            "No se puede anular una venta que ya tiene devoluciones o cambios registrados."
                .to_string(),
        );
    }

    let mut stmt = tx
        .prepare(
            "SELECT si.product_id, sib.batch_id, sib.quantity
             FROM sale_item si
             JOIN sale_item_batch sib ON sib.sale_item_id = si.id
             WHERE si.sale_id = ?1",
        )
        .map_err(|e| format!("Error al consultar lotes de la venta: {e}"))?;

    let batches: Vec<(String, String, i64)> = stmt
        .query_map([sale_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .map_err(|e| format!("Error al leer lotes de la venta: {e}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("Error al mapear lotes de la venta: {e}"))?;
    drop(stmt);

    let clean_note = note_opt
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Anulación de venta");

    for (product_id, batch_id, qty) in batches {
        tx.execute(
            "UPDATE batch SET quantity = quantity + ?1 WHERE id = ?2",
            (qty, &batch_id),
        )
        .map_err(|e| format!("Error al reponer stock del lote: {e}"))?;

        tx.execute(
            "INSERT INTO stock_movement (
                id, product_id, batch_id, quantity_delta, reason,
                scanner_id, reference_type, reference_id, note, created_at
             ) VALUES (?1, ?2, ?3, ?4, 'SALE_CANCEL', ?5, 'SALE', ?6, ?7, ?8)",
            (
                db::new_id(),
                &product_id,
                &batch_id,
                qty,
                &scanner_id,
                sale_id,
                clean_note,
                &now,
            ),
        )
        .map_err(|e| format!("Error al registrar movimiento de anulación: {e}"))?;
    }

    tx.execute(
        "UPDATE sale SET status = 'CANCELLED', cancelled_at = ?1 WHERE id = ?2",
        (&now, sale_id),
    )
    .map_err(|e| format!("Error al marcar la venta como anulada: {e}"))?;

    tx.commit()
        .map_err(|e| format!("Error al confirmar la anulación: {e}"))?;
    Ok(())
}

pub fn create_sale_return_svc(
    conn: &mut Connection,
    input: &CreateSaleReturnInput,
) -> Result<CreateSaleReturnResultDto, String> {
    if input.items.is_empty() {
        return Err("Seleccioná al menos un ítem para devolver o cambiar.".to_string());
    }

    let now = db::now_utc_iso(conn).map_err(|e| format!("Error al obtener fecha UTC: {e}"))?;
    let tx = conn
        .transaction()
        .map_err(|e| format!("Error al iniciar transacción de devolución: {e}"))?;

    let sale_status: Option<String> = tx
        .query_row("SELECT status FROM sale WHERE id = ?1", [&input.sale_id], |r| {
            r.get(0)
        })
        .optional()
        .map_err(|e| format!("Error al consultar la venta original: {e}"))?;

    match sale_status.as_deref() {
        None => return Err("La venta original no existe.".to_string()),
        Some("COMPLETED") => {}
        Some(_) => {
            return Err("No se puede registrar una devolución sobre una venta anulada.".to_string())
        }
    }

    let scanner_exists: Option<String> = tx
        .query_row(
            "SELECT id FROM scanner WHERE id = ?1 AND is_deleted = 0",
            [&input.scanner_id],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| format!("Error al verificar scanner: {e}"))?;
    if scanner_exists.is_none() {
        return Err("El scanner indicado no existe o fue eliminado.".to_string());
    }

    let mut total_refund_cents = 0i64;
    let mut validated_items = Vec::with_capacity(input.items.len());

    for item in &input.items {
        if item.quantity <= 0 {
            return Err("La cantidad a devolver debe ser mayor a cero.".to_string());
        }
        if item.refund_cents < 0 {
            return Err("El monto a reintegrar no puede ser negativo.".to_string());
        }
        if !matches!(
            item.reason.as_str(),
            "EXCHANGE" | "EXPIRED" | "DAMAGED" | "OTHER"
        ) {
            return Err(format!("Motivo de devolución inválido: '{}'.", item.reason));
        }
        if !matches!(item.destination.as_str(), "RESTOCK" | "DISCARD") {
            return Err(format!(
                "Destino de devolución inválido: '{}'.",
                item.destination
            ));
        }

        let row: Option<(String, i64, String)> = tx
            .query_row(
                "SELECT si.product_id, si.quantity, p.name
                 FROM sale_item si
                 JOIN product p ON p.id = si.product_id
                 WHERE si.id = ?1 AND si.sale_id = ?2",
                (&item.sale_item_id, &input.sale_id),
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
            .map_err(|e| format!("Error al verificar ítem de venta: {e}"))?;

        let (product_id, original_qty, product_name) =
            row.ok_or_else(|| "El ítem no pertenece a la venta indicada.".to_string())?;

        let already_returned: i64 = tx
            .query_row(
                "SELECT COALESCE(SUM(quantity), 0)
                 FROM sale_return_item
                 WHERE sale_item_id = ?1",
                [&item.sale_item_id],
                |r| r.get(0),
            )
            .map_err(|e| format!("Error al calcular cantidad ya devuelta: {e}"))?;

        let available_to_return = original_qty - already_returned;
        if item.quantity > available_to_return {
            return Err(format!(
                "No podés devolver más de lo pendiente para '{product_name}'."
            ));
        }

        total_refund_cents += item.refund_cents;
        validated_items.push((item, product_id));
    }

    let replacement_res = if input.replacement_items.is_empty() {
        None
    } else {
        Some(carts::execute_fefo_sale(
            &tx,
            &input.scanner_id,
            &input.replacement_items,
            &now,
        )?)
    };

    let replacement_sale_id = replacement_res.as_ref().map(|r| r.sale_id.clone());
    let replacement_total_cents = replacement_res.as_ref().map(|r| r.total_cents).unwrap_or(0);

    let return_id = db::new_id();
    let clean_note = input.note.as_deref().map(str::trim).filter(|s| !s.is_empty());

    tx.execute(
        "INSERT INTO sale_return (id, sale_id, replacement_sale_id, scanner_id, note, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        (
            &return_id,
            &input.sale_id,
            &replacement_sale_id,
            &input.scanner_id,
            clean_note,
            &now,
        ),
    )
    .map_err(|e| format!("Error al crear el registro de devolución: {e}"))?;

    for (item, product_id) in validated_items {
        let mut batch_stmt = tx
            .prepare(
                "SELECT sib.batch_id,
                        sib.quantity - COALESCE((
                            SELECT SUM(sri.quantity)
                            FROM sale_return_item sri
                            WHERE sri.sale_item_id = sib.sale_item_id
                              AND sri.batch_id = sib.batch_id
                        ), 0) AS remaining_qty
                 FROM sale_item_batch sib
                 WHERE sib.sale_item_id = ?1
                 ORDER BY sib.rowid ASC",
            )
            .map_err(|e| format!("Error al consultar lotes vendidos del ítem: {e}"))?;

        let batch_slices: Vec<(String, i64)> = batch_stmt
            .query_map([&item.sale_item_id], |r| Ok((r.get(0)?, r.get(1)?)))
            .map_err(|e| format!("Error al leer lotes vendidos: {e}"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("Error al mapear lotes vendidos: {e}"))?;
        drop(batch_stmt);

        let mut remaining_qty = item.quantity;
        let mut remaining_refund = item.refund_cents;

        let positive_batches: Vec<(String, i64)> = batch_slices
            .into_iter()
            .filter(|(_, avail)| *avail > 0)
            .collect();

        if positive_batches.is_empty() {
            tx.execute(
                "INSERT INTO sale_return_item (
                    id, return_id, sale_item_id, batch_id, quantity, reason, destination, refund_cents
                 ) VALUES (?1, ?2, ?3, NULL, ?4, ?5, ?6, ?7)",
                (
                    db::new_id(),
                    &return_id,
                    &item.sale_item_id,
                    item.quantity,
                    &item.reason,
                    &item.destination,
                    item.refund_cents,
                ),
            )
            .map_err(|e| format!("Error al registrar ítem devuelto: {e}"))?;
        } else {
            for (batch_id, avail_in_batch) in positive_batches {
                if remaining_qty == 0 {
                    break;
                }
                let take = remaining_qty.min(avail_in_batch);
                let slice_refund = if take == remaining_qty {
                    remaining_refund
                } else {
                    ((remaining_refund as i128 * take as i128) / remaining_qty as i128) as i64
                };
                remaining_qty -= take;
                remaining_refund -= slice_refund;

                tx.execute(
                    "INSERT INTO sale_return_item (
                        id, return_id, sale_item_id, batch_id, quantity, reason, destination, refund_cents
                     ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                    (
                        db::new_id(),
                        &return_id,
                        &item.sale_item_id,
                        &batch_id,
                        take,
                        &item.reason,
                        &item.destination,
                        slice_refund,
                    ),
                )
                .map_err(|e| format!("Error al registrar ítem devuelto: {e}"))?;

                if item.destination == "RESTOCK" {
                    tx.execute(
                        "UPDATE batch SET quantity = quantity + ?1 WHERE id = ?2",
                        (take, &batch_id),
                    )
                    .map_err(|e| format!("Error al reingresar lote por devolución: {e}"))?;

                    tx.execute(
                        "INSERT INTO stock_movement (
                            id, product_id, batch_id, quantity_delta, reason,
                            scanner_id, reference_type, reference_id, note, created_at
                         ) VALUES (?1, ?2, ?3, ?4, 'RETURN_RESTOCK', ?5, 'SALE_RETURN', ?6, ?7, ?8)",
                        (
                            db::new_id(),
                            &product_id,
                            &batch_id,
                            take,
                            &input.scanner_id,
                            &return_id,
                            clean_note,
                            &now,
                        ),
                    )
                    .map_err(|e| format!("Error al registrar movimiento RETURN_RESTOCK: {e}"))?;
                }
            }

            if remaining_qty > 0 {
                return Err("No hay suficiente cantidad pendiente en los lotes de la venta.".to_string());
            }
        }
    }

    tx.commit()
        .map_err(|e| format!("Error al confirmar la devolución: {e}"))?;

    Ok(CreateSaleReturnResultDto {
        return_id,
        replacement_sale_id,
        replacement_total_cents,
        total_refund_cents,
    })
}

pub fn seed_demo_data_svc(conn: &mut Connection) -> Result<(), String> {
    let scanner_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM scanner", [], |r| r.get(0))
        .map_err(|e| format!("Error al verificar scanners: {e}"))?;
    let product_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM product", [], |r| r.get(0))
        .map_err(|e| format!("Error al verificar productos: {e}"))?;

    if scanner_count > 0 || product_count > 0 {
        return Err(
            "Los datos de prueba solo pueden cargarse cuando no hay scanners ni productos creados."
                .to_string(),
        );
    }

    let now = db::now_utc_iso(conn).map_err(|e| format!("Error al obtener fecha UTC: {e}"))?;
    let tx = conn
        .transaction()
        .map_err(|e| format!("Error al iniciar transacción de datos de prueba: {e}"))?;

    let unit_id: String = tx
        .query_row("SELECT id FROM unit WHERE code = 'UNIT'", [], |r| r.get(0))
        .map_err(|e| format!("No se encontró la unidad UNIT: {e}"))?;
    let kg_id: String = tx
        .query_row("SELECT id FROM unit WHERE code = 'KG'", [], |r| r.get(0))
        .map_err(|e| format!("No se encontró la unidad KG: {e}"))?;
    let liter_id: String = tx
        .query_row("SELECT id FROM unit WHERE code = 'LITER'", [], |r| r.get(0))
        .map_err(|e| format!("No se encontró la unidad LITER: {e}"))?;

    let scanner_caja = db::new_id();
    let scanner_deposito = db::new_id();
    tx.execute(
        "INSERT INTO scanner (id, name, code, is_deleted, created_at) VALUES (?1, 'Caja 1', 'SCAN-CAJA-1', 0, ?2)",
        (&scanner_caja, &now),
    )
    .map_err(|e| format!("Error al insertar scanner Caja 1: {e}"))?;
    tx.execute(
        "INSERT INTO scanner (id, name, code, is_deleted, created_at) VALUES (?1, 'Depósito', 'SCAN-DEP-1', 0, ?2)",
        (&scanner_deposito, &now),
    )
    .map_err(|e| format!("Error al insertar scanner Depósito: {e}"))?;

    let supplier_id = db::new_id();
    tx.execute(
        "INSERT INTO supplier (id, name, phone, notes, is_deleted, created_at)
         VALUES (?1, 'Distribuidora Norte', '11-5555-0101', 'Proveedor de prueba', 0, ?2)",
        (&supplier_id, &now),
    )
    .map_err(|e| format!("Error al insertar proveedor demo: {e}"))?;

    let p_yogur = db::new_id();
    let p_leche = db::new_id();
    let p_queso = db::new_id();
    let p_aceite = db::new_id();

    let products = [
        (&p_yogur, "Yogur Entero Vainilla 1L", "7791234000011", "YOG-1L", &liter_id, "Litro", 1000i64, 1i64, 5000i64, 240_000i64, 150_000i64),
        (&p_leche, "Leche Larga Vida 1L", "7791234000028", "LEC-1L", &unit_id, "Unidad", 1i64, 1i64, 6i64, 185_000i64, 120_000i64),
        (&p_queso, "Queso Cremoso", "7791234000035", "QUE-KG", &kg_id, "Kilogramo", 1000i64, 1i64, 2000i64, 980_000i64, 650_000i64),
        (&p_aceite, "Aceite Girasol 900ml", "7791234000042", "ACE-900", &unit_id, "Unidad", 1i64, 0i64, 4i64, 310_000i64, 210_000i64),
    ];

    let mut base_pres_by_prod = HashMap::new();

    for (pid, name, barcode, sku, uid, pres_name, scale, is_perishable, min_stock, sale_cents, cost_cents) in products
    {
        tx.execute(
            "INSERT INTO product (id, name, description, barcode, sku, unit_id, is_perishable, min_stock, is_deleted, created_at, updated_at)
             VALUES (?1, ?2, NULL, ?3, ?4, ?5, ?6, ?7, 0, ?8, ?8)",
            (pid, name, barcode, sku, uid, is_perishable, min_stock, &now),
        )
        .map_err(|e| format!("Error al insertar producto demo '{name}': {e}"))?;

        let pres_id = db::new_id();
        tx.execute(
            "INSERT INTO product_presentation (id, product_id, name, units_per_pack, barcode, is_base, is_deleted, created_at)
             VALUES (?1, ?2, ?3, 1, NULL, 1, 0, ?4)",
            (&pres_id, pid, pres_name, &now),
        )
        .map_err(|e| format!("Error al insertar presentación base demo: {e}"))?;
        base_pres_by_prod.insert((*pid).clone(), (pres_id.clone(), scale));

        tx.execute(
            "INSERT INTO sale_price (id, presentation_id, price_cents, start_date, end_date)
             VALUES (?1, ?2, ?3, ?4, NULL)",
            (db::new_id(), &pres_id, sale_cents, &now),
        )
        .map_err(|e| format!("Error al insertar precio de venta demo: {e}"))?;

        let unit_cost_mcents = crate::util::compute_unit_cost_mcents(cost_cents, scale);
        tx.execute(
            "INSERT INTO purchase_price (id, product_id, unit_cost_mcents, start_date, end_date)
             VALUES (?1, ?2, ?3, ?4, NULL)",
            (db::new_id(), pid, unit_cost_mcents, &now),
        )
        .map_err(|e| format!("Error al insertar precio de compra demo: {e}"))?;
    }

    let exp_expired: String = tx
        .query_row("SELECT date('now', 'localtime', '-2 days')", [], |r| r.get(0))
        .map_err(|e| format!("Error al calcular fecha vencida demo: {e}"))?;
    let exp_soon: String = tx
        .query_row("SELECT date('now', 'localtime', '+4 days')", [], |r| r.get(0))
        .map_err(|e| format!("Error al calcular fecha próxima demo: {e}"))?;
    let exp_twelve: String = tx
        .query_row("SELECT date('now', 'localtime', '+12 days')", [], |r| r.get(0))
        .map_err(|e| format!("Error al calcular fecha a 12 días demo: {e}"))?;

    let purchase_id = db::new_id();
    tx.execute(
        "INSERT INTO purchase (id, supplier_id, scanner_id, document_number, purchase_date, total_cents, status, notes, created_at)
         VALUES (?1, ?2, ?3, 'R-0001-00001', ?4, 5770000, 'COMPLETED', 'Compra inicial de prueba', ?4)",
        (&purchase_id, &supplier_id, &scanner_deposito, &now),
    )
    .map_err(|e| format!("Error al insertar compra demo: {e}"))?;

    let items = [
        (&p_yogur, 6000i64, 150_000i64, Some(exp_expired.as_str())),
        (&p_leche, 12i64, 120_000i64, Some(exp_soon.as_str())),
        (&p_queso, 3500i64, 650_000i64, Some(exp_twelve.as_str())),
        (&p_aceite, 15i64, 210_000i64, None),
    ];

    for (pid, qty, cost_cents, exp) in items {
        let (pres_id, scale) = &base_pres_by_prod[pid.as_str()];
        let line_total_cents = crate::util::compute_purchase_line_total_cents(qty, cost_cents, *scale);
        let unit_cost_mcents = crate::util::compute_unit_cost_mcents(line_total_cents, qty);

        let purchase_item_id = db::new_id();
        tx.execute(
            "INSERT INTO purchase_item (id, purchase_id, product_id, presentation_id, pack_count, quantity, line_total_cents, expiry_date)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            (&purchase_item_id, &purchase_id, pid, pres_id, qty, qty, line_total_cents, exp),
        )
        .map_err(|e| format!("Error al insertar ítem de compra demo: {e}"))?;

        let batch_id = db::new_id();
        tx.execute(
            "INSERT INTO batch (id, product_id, purchase_item_id, expiry_date, quantity, unit_cost_mcents, received_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            (&batch_id, pid, &purchase_item_id, exp, qty, unit_cost_mcents, &now),
        )
        .map_err(|e| format!("Error al insertar lote demo: {e}"))?;

        tx.execute(
            "INSERT INTO stock_movement (
                id, product_id, batch_id, quantity_delta, reason,
                scanner_id, reference_type, reference_id, note, created_at
             ) VALUES (?1, ?2, ?3, ?4, 'PURCHASE', ?5, 'PURCHASE', ?6, 'Compra inicial de prueba', ?7)",
            (
                db::new_id(),
                pid,
                &batch_id,
                qty,
                &scanner_deposito,
                &purchase_id,
                &now,
            ),
        )
        .map_err(|e| format!("Error al registrar movimiento demo: {e}"))?;
    }

    tx.commit()
        .map_err(|e| format!("Error al confirmar datos de prueba: {e}"))?;
    Ok(())
}

// =====================================================================
// Tauri commands
// =====================================================================

#[tauri::command]
pub fn get_app_config_summary(db: State<'_, Db>) -> Result<AppConfigSummaryDto, String> {
    let conn = db
        .0
        .lock()
        .map_err(|_| "Error interno al acceder a la base de datos.".to_string())?;
    get_app_config_summary_svc(&conn)
}

#[tauri::command]
pub fn set_expiry_alert_days(db: State<'_, Db>, days: i64) -> Result<i64, String> {
    let conn = db
        .0
        .lock()
        .map_err(|_| "Error interno al acceder a la base de datos.".to_string())?;
    set_expiry_alert_days_svc(&conn, days)
}

#[tauri::command]
pub fn get_expiring_batches(
    db: State<'_, Db>,
    days: Option<i64>,
) -> Result<Vec<ExpiringBatchDto>, String> {
    let conn = db
        .0
        .lock()
        .map_err(|_| "Error interno al acceder a la base de datos.".to_string())?;
    get_expiring_batches_svc(&conn, days)
}

#[tauri::command]
pub fn write_off_expired_batch(
    db: State<'_, Db>,
    batch_id: String,
    quantity: Option<i64>,
    scanner_id: Option<String>,
    note: Option<String>,
) -> Result<(), String> {
    let mut conn = db
        .0
        .lock()
        .map_err(|_| "Error interno al acceder a la base de datos.".to_string())?;
    write_off_expired_batch_svc(
        &mut conn,
        &batch_id,
        quantity,
        scanner_id.as_deref(),
        note.as_deref(),
    )
}

#[tauri::command]
pub fn list_scanners(db: State<'_, Db>) -> Result<Vec<ScannerDto>, String> {
    let conn = db
        .0
        .lock()
        .map_err(|_| "Error interno al acceder a la base de datos.".to_string())?;
    list_scanners_svc(&conn)
}

#[tauri::command]
pub fn create_scanner(
    db: State<'_, Db>,
    name: String,
    code: String,
) -> Result<ScannerDto, String> {
    let conn = db
        .0
        .lock()
        .map_err(|_| "Error interno al acceder a la base de datos.".to_string())?;
    create_scanner_svc(&conn, &name, &code)
}

#[tauri::command]
pub fn unlink_scanner(
    db: State<'_, Db>,
    carts: State<'_, CartStore>,
    scanner_id: String,
) -> Result<(), String> {
    let conn = db
        .0
        .lock()
        .map_err(|_| "Error interno al acceder a la base de datos.".to_string())?;
    conn.execute(
        "UPDATE scanner SET is_deleted = 1 WHERE id = ?1",
        [&scanner_id],
    )
    .map_err(|e| format!("Error al desvincular scanner: {e}"))?;
    carts::clear_cart(&carts, &scanner_id)?;
    Ok(())
}

#[tauri::command]
pub fn list_detected_usb_scanners(
    db: State<'_, Db>,
    hid: State<'_, HidScannerState>,
) -> Result<Vec<DetectedUsbDeviceDto>, String> {
    let devices = hid_scanners::enumerate_connected_hid_keyboards()?;
    hid.replace_connected(devices.clone());

    let conn = db
        .0
        .lock()
        .map_err(|_| "Error interno al acceder a la base de datos.".to_string())?;
    let registered = list_scanners_svc(&conn)?;
    let by_code: HashMap<String, ScannerDto> = registered
        .into_iter()
        .map(|s| (s.code.clone(), s))
        .collect();

    Ok(devices
        .into_iter()
        .map(|dev| {
            let linked = by_code.get(&dev.device_code);
            DetectedUsbDeviceDto {
                device_code: dev.device_code,
                vid: dev.vid,
                pid: dev.pid,
                instance_id: dev.instance_id,
                manufacturer: dev.manufacturer,
                product_name: dev.product_name,
                serial_number: dev.serial_number,
                likely_scanner: dev.likely_scanner,
                device_kind_label: dev.device_kind_label,
                display_label: dev.display_label,
                already_linked: linked.is_some(),
                linked_scanner_id: linked.map(|s| s.id.clone()),
                linked_scanner_name: linked.map(|s| s.name.clone()),
            }
        })
        .collect())
}

#[tauri::command]
pub fn refresh_usb_scanners(hid: State<'_, HidScannerState>) -> Result<usize, String> {
    let devices = hid_scanners::enumerate_connected_hid_keyboards()?;
    let count = devices.len();
    hid.replace_connected(devices);
    Ok(count)
}

#[tauri::command]
pub fn set_scanner_pairing_mode(
    hid: State<'_, HidScannerState>,
    enabled: bool,
) -> Result<(), String> {
    hid.set_pairing_mode(enabled);
    Ok(())
}

#[tauri::command]
pub fn search_products_for_sale(
    db: State<'_, Db>,
    app_paths: State<'_, db::AppPaths>,
    catalog: State<'_, crate::catalog::CatalogDb>,
    query: String,
) -> Result<Vec<ProductSearchDto>, String> {
    let conn = db
        .0
        .lock()
        .map_err(|_| "Error interno al acceder a la base de datos.".to_string())?;
    search_products_for_sale_svc(&conn, &query, Some(&app_paths), Some(&catalog))
}

#[tauri::command]
pub fn get_active_carts(
    db: State<'_, Db>,
    carts: State<'_, CartStore>,
    hid: State<'_, HidScannerState>,
    app_paths: State<'_, db::AppPaths>,
    catalog: State<'_, crate::catalog::CatalogDb>,
) -> Result<Vec<ActiveCartDto>, String> {
    let conn = db
        .0
        .lock()
        .map_err(|_| "Error interno al acceder a la base de datos.".to_string())?;
    let connected_codes = hid.connected_codes_set();
    carts::list_active_carts(&conn, &carts, &connected_codes, Some(&app_paths), Some(&catalog))
}

#[tauri::command]
pub fn cart_scan_barcode(
    db: State<'_, Db>,
    carts: State<'_, CartStore>,
    scanner_id: String,
    barcode: String,
    quantity: Option<i64>,
) -> Result<(), String> {
    let conn = db
        .0
        .lock()
        .map_err(|_| "Error interno al acceder a la base de datos.".to_string())?;
    carts::add_barcode_to_cart(&conn, &carts, &scanner_id, &barcode, quantity)
}

#[tauri::command]
pub fn cart_add_product(
    db: State<'_, Db>,
    carts: State<'_, CartStore>,
    scanner_id: String,
    product_id: String,
    quantity: Option<i64>,
    presentation_id: Option<String>,
) -> Result<(), String> {
    let conn = db
        .0
        .lock()
        .map_err(|_| "Error interno al acceder a la base de datos.".to_string())?;
    carts::add_product_to_cart(
        &conn,
        &carts,
        &scanner_id,
        &product_id,
        presentation_id.as_deref(),
        quantity,
    )
}

#[tauri::command]
pub fn cart_update_item(
    db: State<'_, Db>,
    carts: State<'_, CartStore>,
    scanner_id: String,
    product_id: String,
    quantity: i64,
    charged_price_cents: Option<i64>,
    presentation_id: Option<String>,
) -> Result<(), String> {
    let conn = db
        .0
        .lock()
        .map_err(|_| "Error interno al acceder a la base de datos.".to_string())?;
    carts::update_cart_item(
        &conn,
        &carts,
        &scanner_id,
        &product_id,
        presentation_id.as_deref(),
        quantity,
        charged_price_cents,
    )
}

#[tauri::command]
pub fn cart_change_item_presentation(
    db: State<'_, Db>,
    carts: State<'_, CartStore>,
    scanner_id: String,
    from_presentation_id: String,
    to_presentation_id: String,
) -> Result<(), String> {
    let conn = db
        .0
        .lock()
        .map_err(|_| "Error interno al acceder a la base de datos.".to_string())?;
    carts::change_cart_item_presentation(
        &conn,
        &carts,
        &scanner_id,
        &from_presentation_id,
        &to_presentation_id,
    )
}

#[tauri::command]
pub fn cart_remove_item(
    carts: State<'_, CartStore>,
    scanner_id: String,
    product_id: String,
    presentation_id: Option<String>,
) -> Result<(), String> {
    carts::remove_cart_item(&carts, &scanner_id, &product_id, presentation_id.as_deref())
}

#[tauri::command]
pub fn cart_cancel(carts: State<'_, CartStore>, scanner_id: String) -> Result<(), String> {
    carts::clear_cart(&carts, &scanner_id)
}

#[tauri::command]
pub fn cart_checkout(
    db: State<'_, Db>,
    carts: State<'_, CartStore>,
    scanner_id: String,
) -> Result<CheckoutResultDto, String> {
    let mut conn = db
        .0
        .lock()
        .map_err(|_| "Error interno al acceder a la base de datos.".to_string())?;
    carts::checkout_cart(&mut conn, &carts, &scanner_id)
}

#[tauri::command]
pub fn get_today_sales(db: State<'_, Db>) -> Result<Vec<TodaySaleDto>, String> {
    let conn = db
        .0
        .lock()
        .map_err(|_| "Error interno al acceder a la base de datos.".to_string())?;
    get_today_sales_svc(&conn)
}

#[tauri::command]
pub fn get_sale_detail(db: State<'_, Db>, sale_id: String) -> Result<SaleDetailDto, String> {
    let conn = db
        .0
        .lock()
        .map_err(|_| "Error interno al acceder a la base de datos.".to_string())?;
    get_sale_detail_svc(&conn, &sale_id)
}

#[tauri::command]
pub fn cancel_sale(
    db: State<'_, Db>,
    sale_id: String,
    note: Option<String>,
) -> Result<(), String> {
    let mut conn = db
        .0
        .lock()
        .map_err(|_| "Error interno al acceder a la base de datos.".to_string())?;
    cancel_sale_svc(&mut conn, &sale_id, note.as_deref())
}

#[tauri::command]
pub fn create_sale_return(
    db: State<'_, Db>,
    input: CreateSaleReturnInput,
) -> Result<CreateSaleReturnResultDto, String> {
    let mut conn = db
        .0
        .lock()
        .map_err(|_| "Error interno al acceder a la base de datos.".to_string())?;
    create_sale_return_svc(&mut conn, &input)
}

#[tauri::command]
pub fn seed_demo_data(db: State<'_, Db>) -> Result<(), String> {
    #[cfg(not(debug_assertions))]
    {
        let _ = db;
        Err("Los datos de prueba solo están disponibles en modo desarrollo.".to_string())
    }
    #[cfg(debug_assertions)]
    {
        let mut conn = db
            .0
            .lock()
            .map_err(|_| "Error interno al acceder a la base de datos.".to_string())?;
        seed_demo_data_svc(&mut conn)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn setup_test_fixture(conn: &Connection) -> (String, String, String, String, String) {
        let now = db::now_utc_iso(conn).expect("now_utc_iso");
        let unit_id: String = conn
            .query_row("SELECT id FROM unit WHERE code = 'UNIT'", [], |r| r.get(0))
            .expect("UNIT exists");

        let scanner_id = db::new_id();
        conn.execute(
            "INSERT INTO scanner (id, name, code, is_deleted, created_at) VALUES (?1, 'Caja Test', 'TEST-1', 0, ?2)",
            (&scanner_id, &now),
        )
        .expect("insert scanner");

        let prod_a = db::new_id();
        let prod_b = db::new_id();
        for (pid, name, price) in [(&prod_a, "Producto A", 10_000i64), (&prod_b, "Producto B", 15_000i64)] {
            conn.execute(
                "INSERT INTO product (id, name, unit_id, is_perishable, min_stock, is_deleted, created_at, updated_at)
                 VALUES (?1, ?2, ?3, 1, 0, 0, ?4, ?4)",
                (pid, name, &unit_id, &now),
            )
            .expect("insert product");
            let pres_id = db::new_id();
            conn.execute(
                "INSERT INTO product_presentation (id, product_id, name, units_per_pack, barcode, is_base, is_deleted, created_at)
                 VALUES (?1, ?2, 'Unidad', 1, NULL, 1, 0, ?3)",
                (&pres_id, pid, &now),
            )
            .expect("insert base presentation");
            conn.execute(
                "INSERT INTO sale_price (id, presentation_id, price_cents, start_date, end_date)
                 VALUES (?1, ?2, ?3, ?4, NULL)",
                (db::new_id(), &pres_id, price, &now),
            )
            .expect("insert sale_price");
        }

        let batch_1 = db::new_id();
        let batch_2 = db::new_id();
        let batch_b = db::new_id();

        conn.execute(
            "INSERT INTO batch (id, product_id, expiry_date, quantity, unit_cost_mcents, received_at)
             VALUES (?1, ?2, date('now', 'localtime', '+2 days'), 3, 5_000_000, ?3)",
            (&batch_1, &prod_a, &now),
        )
        .expect("insert batch 1");
        conn.execute(
            "INSERT INTO batch (id, product_id, expiry_date, quantity, unit_cost_mcents, received_at)
             VALUES (?1, ?2, date('now', 'localtime', '+10 days'), 5, 6_000_000, ?3)",
            (&batch_2, &prod_a, &now),
        )
        .expect("insert batch 2");
        conn.execute(
            "INSERT INTO batch (id, product_id, expiry_date, quantity, unit_cost_mcents, received_at)
             VALUES (?1, ?2, date('now', 'localtime', '+20 days'), 4, 8_000_000, ?3)",
            (&batch_b, &prod_b, &now),
        )
        .expect("insert batch b");

        (scanner_id, prod_a, prod_b, batch_1, batch_2)
    }

    #[test]
    fn timestamps_and_local_day_bounds_are_valid() {
        let db = Db::open_in_memory().expect("open db");
        let conn = db.0.lock().expect("lock");
        let now = db::now_utc_iso(&conn).expect("now_utc_iso");
        assert_eq!(now.len(), 20);
        assert!(now.ends_with('Z'));

        let (start, end) = db::local_day_utc_bounds(&conn).expect("bounds");
        assert_eq!(start.len(), 20);
        assert_eq!(end.len(), 20);
        assert!(start < end);
    }

    #[test]
    fn fefo_checkout_splits_across_batches_and_preserves_costs() {
        let db = Db::open_in_memory().expect("open db");
        let mut conn = db.0.lock().expect("lock");
        let (scanner_id, prod_a, _, batch_1, batch_2) = setup_test_fixture(&conn);

        let store = CartStore::default();
        carts::add_product_to_cart(&conn, &store, &scanner_id, &prod_a, None, Some(5))
            .expect("add 5 units");
        let checkout = carts::checkout_cart(&mut conn, &store, &scanner_id).expect("checkout");
        assert_eq!(checkout.total_cents, 50_000);

        let q1: i64 = conn
            .query_row("SELECT quantity FROM batch WHERE id = ?1", [&batch_1], |r| r.get(0))
            .expect("q1");
        let q2: i64 = conn
            .query_row("SELECT quantity FROM batch WHERE id = ?1", [&batch_2], |r| r.get(0))
            .expect("q2");
        assert_eq!(q1, 0);
        assert_eq!(q2, 3);

        let sib: Vec<(String, i64, i64)> = conn
            .prepare(
                "SELECT sib.batch_id, sib.quantity, sib.unit_cost_mcents
                 FROM sale_item_batch sib
                 JOIN sale_item si ON si.id = sib.sale_item_id
                 WHERE si.sale_id = ?1
                 ORDER BY sib.unit_cost_mcents ASC",
            )
            .unwrap()
            .query_map([&checkout.sale_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();

        assert_eq!(
            sib,
            vec![(batch_1, 3, 5_000_000), (batch_2, 2, 6_000_000)]
        );

        let movement_sum: i64 = conn
            .query_row(
                "SELECT SUM(quantity_delta) FROM stock_movement WHERE reference_id = ?1 AND reason = 'SALE'",
                [&checkout.sale_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(movement_sum, -5);

        let carts_after =
            carts::list_active_carts(&conn, &store, &HashSet::new(), None, None).unwrap();
        assert!(carts_after[0].items.is_empty());
    }

    #[test]
    fn checkout_fails_on_insufficient_stock_without_partial_writes() {
        let db = Db::open_in_memory().expect("open db");
        let mut conn = db.0.lock().expect("lock");
        let (scanner_id, prod_a, _, _, _) = setup_test_fixture(&conn);

        let now = db::now_utc_iso(&conn).unwrap();
        let tx = conn.transaction().unwrap();
        let err = carts::execute_fefo_sale(
            &tx,
            &scanner_id,
            &[SaleItemInput {
                product_id: prod_a.clone(),
                presentation_id: None,
                pack_count: None,
                quantity: 99,
                charged_price_cents: None,
            }],
            &now,
        )
        .expect_err("should fail for 99 units");
        assert!(err.contains("Stock insuficiente"));
        drop(tx);

        let sale_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM sale", [], |r| r.get(0))
            .unwrap();
        assert_eq!(sale_count, 0);
    }

    #[test]
    fn cancel_sale_restores_batches_and_logs_sale_cancel() {
        let db = Db::open_in_memory().expect("open db");
        let mut conn = db.0.lock().expect("lock");
        let (scanner_id, prod_a, _, batch_1, batch_2) = setup_test_fixture(&conn);

        let store = CartStore::default();
        carts::add_product_to_cart(&conn, &store, &scanner_id, &prod_a, None, Some(5)).unwrap();
        let checkout = carts::checkout_cart(&mut conn, &store, &scanner_id).unwrap();

        cancel_sale_svc(&mut conn, &checkout.sale_id, Some("Error de caja")).unwrap();

        let q1: i64 = conn
            .query_row("SELECT quantity FROM batch WHERE id = ?1", [&batch_1], |r| r.get(0))
            .unwrap();
        let q2: i64 = conn
            .query_row("SELECT quantity FROM batch WHERE id = ?1", [&batch_2], |r| r.get(0))
            .unwrap();
        assert_eq!(q1, 3);
        assert_eq!(q2, 5);

        let status: String = conn
            .query_row("SELECT status FROM sale WHERE id = ?1", [&checkout.sale_id], |r| r.get(0))
            .unwrap();
        assert_eq!(status, "CANCELLED");

        let cancel_sum: i64 = conn
            .query_row(
                "SELECT SUM(quantity_delta) FROM stock_movement WHERE reference_id = ?1 AND reason = 'SALE_CANCEL'",
                [&checkout.sale_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(cancel_sum, 5);
    }

    #[test]
    fn sale_return_restock_with_exchange_and_discard_work_as_expected() {
        let db = Db::open_in_memory().expect("open db");
        let mut conn = db.0.lock().expect("lock");
        let (scanner_id, prod_a, prod_b, batch_1, _) = setup_test_fixture(&conn);

        let store = CartStore::default();
        carts::add_product_to_cart(&conn, &store, &scanner_id, &prod_a, None, Some(2)).unwrap();
        let checkout = carts::checkout_cart(&mut conn, &store, &scanner_id).unwrap();

        let detail = get_sale_detail_svc(&conn, &checkout.sale_id).unwrap();
        let sale_item_id = detail.items[0].id.clone();

        // Return 1 with RESTOCK + replacement product B
        let ret1 = create_sale_return_svc(
            &mut conn,
            &CreateSaleReturnInput {
                sale_id: checkout.sale_id.clone(),
                scanner_id: scanner_id.clone(),
                note: Some("Cambio por B".to_string()),
                items: vec![ReturnItemInput {
                    sale_item_id: sale_item_id.clone(),
                    quantity: 1,
                    reason: "EXCHANGE".to_string(),
                    destination: "RESTOCK".to_string(),
                    refund_cents: 10_000,
                }],
                replacement_items: vec![SaleItemInput {
                    product_id: prod_b.clone(),
                    presentation_id: None,
                    pack_count: None,
                    quantity: 1,
                    charged_price_cents: None,
                }],
            },
        )
        .expect("return with exchange");

        assert!(ret1.replacement_sale_id.is_some());
        assert_eq!(ret1.replacement_total_cents, 15_000);

        let q1_after_restock: i64 = conn
            .query_row("SELECT quantity FROM batch WHERE id = ?1", [&batch_1], |r| r.get(0))
            .unwrap();
        assert_eq!(q1_after_restock, 2); // 3 - 2 + 1

        // Return remaining 1 with DISCARD (must NOT restock batch_1)
        let ret2 = create_sale_return_svc(
            &mut conn,
            &CreateSaleReturnInput {
                sale_id: checkout.sale_id.clone(),
                scanner_id: scanner_id.clone(),
                note: Some("Estaba roto".to_string()),
                items: vec![ReturnItemInput {
                    sale_item_id,
                    quantity: 1,
                    reason: "DAMAGED".to_string(),
                    destination: "DISCARD".to_string(),
                    refund_cents: 10_000,
                }],
                replacement_items: vec![],
            },
        )
        .expect("return with discard");
        assert!(ret2.replacement_sale_id.is_none());

        let q1_after_discard: i64 = conn
            .query_row("SELECT quantity FROM batch WHERE id = ?1", [&batch_1], |r| r.get(0))
            .unwrap();
        assert_eq!(q1_after_discard, 2);
    }

    #[test]
    fn expiry_window_config_and_waste_write_off_work() {
        let db = Db::open_in_memory().expect("open db");
        let mut conn = db.0.lock().expect("lock");
        let (scanner_id, _, _, batch_1, batch_2) = setup_test_fixture(&conn);

        assert_eq!(get_app_config_summary_svc(&conn).unwrap().expiry_alert_days, 14);
        assert_eq!(get_expiring_batches_svc(&conn, None).unwrap().len(), 2);

        set_expiry_alert_days_svc(&conn, 5).unwrap();
        let within_5 = get_expiring_batches_svc(&conn, None).unwrap();
        assert_eq!(within_5.len(), 1);
        assert_eq!(within_5[0].batch_id, batch_1);

        write_off_expired_batch_svc(
            &mut conn,
            &batch_1,
            None,
            Some(&scanner_id),
            Some("Vencido en góndola"),
        )
        .unwrap();

        let q1: i64 = conn
            .query_row("SELECT quantity FROM batch WHERE id = ?1", [&batch_1], |r| r.get(0))
            .unwrap();
        assert_eq!(q1, 0);

        let waste_delta: i64 = conn
            .query_row(
                "SELECT quantity_delta FROM stock_movement WHERE batch_id = ?1 AND reason = 'WASTE_EXPIRED'",
                [&batch_1],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(waste_delta, -3);

        // batch_2 (+10 days) becomes visible if we raise window to 14
        set_expiry_alert_days_svc(&conn, 14).unwrap();
        let within_14 = get_expiring_batches_svc(&conn, None).unwrap();
        assert_eq!(within_14.len(), 1);
        assert_eq!(within_14[0].batch_id, batch_2);
    }

    #[test]
    fn box_and_unit_sales_enforce_combined_stock_fefo_cancel_and_partial_return() {
        let db = Db::open_in_memory().expect("open db");
        let mut conn = db.0.lock().expect("lock");
        let (scanner_id, _, _, _, _) = setup_test_fixture(&conn);
        let now = db::now_utc_iso(&conn).unwrap();
        let unit_id: String = conn
            .query_row("SELECT id FROM unit WHERE code = 'UNIT'", [], |r| r.get(0))
            .unwrap();

        let prod_id = db::new_id();
        let base_pres_id = db::new_id();
        let box_pres_id = db::new_id();
        conn.execute(
            "INSERT INTO product (id, name, barcode, unit_id, is_perishable, min_stock, is_deleted, created_at, updated_at)
             VALUES (?1, 'Baggio Chocolatada', '7790036000011', ?2, 1, 0, 0, ?3, ?3)",
            (&prod_id, &unit_id, &now),
        )
        .unwrap();
        conn.execute(
            "INSERT INTO product_presentation (id, product_id, name, units_per_pack, barcode, is_base, is_deleted, created_at)
             VALUES (?1, ?2, 'Unidad', 1, NULL, 1, 0, ?3)",
            (&base_pres_id, &prod_id, &now),
        )
        .unwrap();
        conn.execute(
            "INSERT INTO product_presentation (id, product_id, name, units_per_pack, barcode, is_base, is_deleted, created_at)
             VALUES (?1, ?2, 'Caja x 12', 12, '17790036000011', 0, 0, ?3)",
            (&box_pres_id, &prod_id, &now),
        )
        .unwrap();
        conn.execute(
            "INSERT INTO sale_price (id, presentation_id, price_cents, start_date, end_date)
             VALUES (?1, ?2, 100_000, ?3, NULL)",
            (db::new_id(), &base_pres_id, &now),
        )
        .unwrap();
        conn.execute(
            "INSERT INTO sale_price (id, presentation_id, price_cents, start_date, end_date)
             VALUES (?1, ?2, 1_000_000, ?3, NULL)",
            (db::new_id(), &box_pres_id, &now),
        )
        .unwrap();

        // Total stock = 14 units across 2 FEFO batches (5 + 9)
        let batch_old = db::new_id();
        let batch_new = db::new_id();
        conn.execute(
            "INSERT INTO batch (id, product_id, expiry_date, quantity, unit_cost_mcents, received_at)
             VALUES (?1, ?2, date('now', 'localtime', '+5 days'), 5, 60_000_000, ?3)",
            (&batch_old, &prod_id, &now),
        )
        .unwrap();
        conn.execute(
            "INSERT INTO batch (id, product_id, expiry_date, quantity, unit_cost_mcents, received_at)
             VALUES (?1, ?2, date('now', 'localtime', '+30 days'), 9, 70_000_000, ?3)",
            (&batch_new, &prod_id, &now),
        )
        .unwrap();

        let store = CartStore::default();
        // Scan box with leading zeros -> 1 x Caja x 12 (12 base)
        carts::add_barcode_to_cart(&conn, &store, &scanner_id, "0017790036000011", None).unwrap();
        // Scan unit -> 1 x Unidad (total 13 base <= 14)
        carts::add_barcode_to_cart(&conn, &store, &scanner_id, "7790036000011", None).unwrap();

        // Adding 2 more units (12 + 3 = 15 > 14) must be rejected
        let err_over =
            carts::add_barcode_to_cart(&conn, &store, &scanner_id, "7790036000011", Some(2))
                .unwrap_err();
        assert!(err_over.contains("Stock insuficiente"));

        let active =
            carts::list_active_carts(&conn, &store, &HashSet::new(), None, None).unwrap();
        assert_eq!(active[0].items.len(), 2);
        assert_eq!(active[0].total_cents, 1_100_000);

        // Search by box barcode finds the product with both presentations
        let found = search_products_for_sale_svc(&conn, "0017790036000011", None, None).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].presentations.len(), 2);

        // Checkout deducts 13 units via FEFO (batch_old -> 0, batch_new -> 1)
        let checkout = carts::checkout_cart(&mut conn, &store, &scanner_id).unwrap();
        assert_eq!(checkout.total_cents, 1_100_000);

        let q_old: i64 = conn
            .query_row("SELECT quantity FROM batch WHERE id = ?1", [&batch_old], |r| r.get(0))
            .unwrap();
        let q_new: i64 = conn
            .query_row("SELECT quantity FROM batch WHERE id = ?1", [&batch_new], |r| r.get(0))
            .unwrap();
        assert_eq!(q_old, 0);
        assert_eq!(q_new, 1);

        let detail = get_sale_detail_svc(&conn, &checkout.sale_id).unwrap();
        let box_item = detail
            .items
            .iter()
            .find(|i| i.presentation_id == box_pres_id)
            .unwrap();
        assert_eq!(box_item.pack_count, 1);
        assert_eq!(box_item.quantity, 12);
        assert_eq!(box_item.subtotal_cents, 1_000_000);

        // Partial return of 3 loose units from the sold box of 12
        create_sale_return_svc(
            &mut conn,
            &CreateSaleReturnInput {
                sale_id: checkout.sale_id.clone(),
                scanner_id: scanner_id.clone(),
                note: Some("Devolución parcial caja".to_string()),
                items: vec![ReturnItemInput {
                    sale_item_id: box_item.id.clone(),
                    quantity: 3,
                    reason: "EXCHANGE".to_string(),
                    destination: "RESTOCK".to_string(),
                    refund_cents: 250_000,
                }],
                replacement_items: vec![],
            },
        )
        .unwrap();

        let q_restored_old: i64 = conn
            .query_row("SELECT quantity FROM batch WHERE id = ?1", [&batch_old], |r| r.get(0))
            .unwrap();
        assert_eq!(q_restored_old, 3);

        // Cancel a box sale restores full base units (12)
        carts::add_product_to_cart(&conn, &store, &scanner_id, &prod_id, Some(&box_pres_id), Some(1))
            .ok(); // insufficient (only 4 left)
        let stock_now: i64 = conn
            .query_row(
                "SELECT COALESCE(SUM(quantity), 0) FROM batch WHERE product_id = ?1",
                [&prod_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(stock_now, 4);

        conn.execute(
            "UPDATE batch SET quantity = 12 WHERE id = ?1",
            [&batch_new],
        )
        .unwrap();
        carts::add_barcode_to_cart(&conn, &store, &scanner_id, "17790036000011", None).unwrap();
        let box_sale = carts::checkout_cart(&mut conn, &store, &scanner_id).unwrap();
        cancel_sale_svc(&mut conn, &box_sale.sale_id, Some("Cancelación caja")).unwrap();
        let stock_after_cancel: i64 = conn
            .query_row(
                "SELECT COALESCE(SUM(quantity), 0) FROM batch WHERE product_id = ?1",
                [&prod_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(stock_after_cancel, 15);
    }

    #[test]
    fn codeless_unit_product_can_switch_box_to_unit_and_merge_in_cart() {
        let db = Db::open_in_memory().expect("open db");
        let conn = db.0.lock().expect("lock");
        let (scanner_id, _, _, _, _) = setup_test_fixture(&conn);
        let now = db::now_utc_iso(&conn).unwrap();
        let unit_id: String = conn
            .query_row("SELECT id FROM unit WHERE code = 'UNIT'", [], |r| r.get(0))
            .unwrap();

        let prod_id = db::new_id();
        let base_pres_id = db::new_id();
        let box_pres_id = db::new_id();
        conn.execute(
            "INSERT INTO product (id, name, barcode, unit_id, is_perishable, min_stock, is_deleted, created_at, updated_at)
             VALUES (?1, 'Turrón Namur', NULL, ?2, 0, 0, 0, ?3, ?3)",
            (&prod_id, &unit_id, &now),
        )
        .unwrap();
        conn.execute(
            "INSERT INTO product_presentation (id, product_id, name, units_per_pack, barcode, is_base, is_deleted, created_at)
             VALUES (?1, ?2, 'Unidad', 1, NULL, 1, 0, ?3)",
            (&base_pres_id, &prod_id, &now),
        )
        .unwrap();
        conn.execute(
            "INSERT INTO product_presentation (id, product_id, name, units_per_pack, barcode, is_base, is_deleted, created_at)
             VALUES (?1, ?2, 'Caja x 20', 20, '7790380011223', 0, 0, ?3)",
            (&box_pres_id, &prod_id, &now),
        )
        .unwrap();
        conn.execute(
            "INSERT INTO sale_price (id, presentation_id, price_cents, start_date, end_date)
             VALUES (?1, ?2, 60_000, ?3, NULL)",
            (db::new_id(), &base_pres_id, &now),
        )
        .unwrap();
        conn.execute(
            "INSERT INTO sale_price (id, presentation_id, price_cents, start_date, end_date)
             VALUES (?1, ?2, 1_000_000, ?3, NULL)",
            (db::new_id(), &box_pres_id, &now),
        )
        .unwrap();
        conn.execute(
            "INSERT INTO batch (id, product_id, expiry_date, quantity, unit_cost_mcents, received_at)
             VALUES (?1, ?2, NULL, 25, 40_000_000, ?3)",
            (db::new_id(), &prod_id, &now),
        )
        .unwrap();

        let store = CartStore::default();
        // Scan box barcode (unit has NULL barcode)
        carts::add_barcode_to_cart(&conn, &store, &scanner_id, "7790380011223", None).unwrap();
        // Switch box line -> unit line (adopts unit price $600)
        carts::change_cart_item_presentation(&conn, &store, &scanner_id, &box_pres_id, &base_pres_id)
            .unwrap();
        let active =
            carts::list_active_carts(&conn, &store, &HashSet::new(), None, None).unwrap();
        assert_eq!(active[0].items.len(), 1);
        assert_eq!(active[0].items[0].presentation_id, base_pres_id);
        assert_eq!(active[0].items[0].charged_price_cents, 60_000);
        assert_eq!(active[0].items[0].pack_count, 1);

        // Scan box again, then switch box -> unit; both lines merge to 2 units
        carts::add_barcode_to_cart(&conn, &store, &scanner_id, "7790380011223", None).unwrap();
        carts::change_cart_item_presentation(&conn, &store, &scanner_id, &box_pres_id, &base_pres_id)
            .unwrap();
        let merged =
            carts::list_active_carts(&conn, &store, &HashSet::new(), None, None).unwrap();
        assert_eq!(merged[0].items.len(), 1);
        assert_eq!(merged[0].items[0].pack_count, 2);
        assert_eq!(merged[0].total_cents, 120_000);
    }

    #[test]
    fn sale_cart_and_search_resolve_product_image_when_present_and_none_when_missing() {
        let db = Db::open_in_memory().expect("open db");
        let conn = db.0.lock().expect("lock");
        let (scanner_id, prod_a, prod_b, _, _) = setup_test_fixture(&conn);

        let root = std::env::temp_dir().join(format!("ms_sale_img_{}", db::new_id()));
        let imgs_dir = root.join("product_images");
        std::fs::create_dir_all(&imgs_dir).unwrap();
        let img_file = imgs_dir.join(format!("{prod_a}.jpg"));
        std::fs::write(&img_file, b"jpg").unwrap();
        let app_paths = db::AppPaths::from_app_data_dir(root.clone());

        conn.execute(
            "UPDATE product SET image_path = ?1 WHERE id = ?2",
            (format!("product_images/{prod_a}.jpg"), &prod_a),
        )
        .unwrap();

        let store = CartStore::default();
        carts::add_product_to_cart(&conn, &store, &scanner_id, &prod_a, None, Some(1)).unwrap();
        carts::add_product_to_cart(&conn, &store, &scanner_id, &prod_b, None, Some(1)).unwrap();

        let carts_dto =
            carts::list_active_carts(&conn, &store, &HashSet::new(), Some(&app_paths), None)
                .unwrap();
        let item_a = carts_dto[0]
            .items
            .iter()
            .find(|i| i.product_id == prod_a)
            .unwrap();
        let item_b = carts_dto[0]
            .items
            .iter()
            .find(|i| i.product_id == prod_b)
            .unwrap();
        assert!(item_a.image_preview_path.is_some());
        assert!(item_b.image_preview_path.is_none());

        let searched =
            search_products_for_sale_svc(&conn, "Producto", Some(&app_paths), None).unwrap();
        let s_a = searched.iter().find(|p| p.id == prod_a).unwrap();
        let s_b = searched.iter().find(|p| p.id == prod_b).unwrap();
        assert!(s_a.image_preview_path.is_some());
        assert!(s_b.image_preview_path.is_none());

        let _ = std::fs::remove_dir_all(&root);
    }
}
