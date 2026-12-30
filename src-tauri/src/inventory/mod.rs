pub mod counts;

use std::collections::HashMap;

use rusqlite::{params_from_iter, types::Value, Connection, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::admin::AdminState;
use crate::db::{self, AppPaths, Db};
use crate::error::{AppError, AppResult};
use crate::products;
use crate::util;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InventorySummaryDto {
    pub total_products: i64,
    pub products_with_stock: i64,
    pub low_stock_count: i64,
    pub out_of_stock_count: i64,
    pub expired_batches_count: i64,
    pub expiring_soon_batches_count: i64,
    pub expiry_alert_days: i64,
    pub has_open_stock_count: bool,
    pub open_stock_count_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total_valuation_cents: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InventoryPresentationMiniDto {
    pub id: String,
    pub name: String,
    pub units_per_pack: i64,
    pub is_base: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InventoryBatchDto {
    pub id: String,
    pub product_id: String,
    pub expiry_date: Option<String>,
    pub quantity: i64,
    pub received_at: String,
    pub days_until_expiry: Option<i64>,
    pub is_expired: bool,
    pub is_expiring_soon: bool,
    pub source_kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unit_cost_mcents: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unit_cost_cents: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub valuation_cents: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InventoryStockItemDto {
    pub product_id: String,
    pub name: String,
    pub brand: Option<String>,
    pub barcode: Option<String>,
    pub unit_id: String,
    pub unit_code: String,
    pub unit_symbol: String,
    pub unit_scale: i64,
    pub is_perishable: bool,
    pub min_stock: i64,
    pub stock_quantity: i64,
    pub active_batches_count: usize,
    pub is_low_stock: bool,
    pub is_out_of_stock: bool,
    pub has_expired_batch: bool,
    pub has_expiring_soon_batch: bool,
    pub nearest_expiry_date: Option<String>,
    pub image_preview_path: Option<String>,
    pub presentations: Vec<InventoryPresentationMiniDto>,
    pub batches: Vec<InventoryBatchDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub valuation_cents: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_unit_cost_cents: Option<i64>,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct InventoryStockListFilter {
    pub query: Option<String>,
    /// `"ALL"` | `"WITH_STOCK"` | `"LOW_STOCK"` | `"OUT_OF_STOCK"` | `"EXPIRED"` | `"EXPIRING_SOON"`
    pub filter: Option<String>,
    /// `"NAME_ASC"` | `"NAME_DESC"` | `"STOCK_ASC"` | `"STOCK_DESC"` | `"EXPIRY_ASC"`
    pub sort: Option<String>,
    pub page: Option<u32>,
    pub page_size: Option<u32>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InventoryStockListResultDto {
    pub items: Vec<InventoryStockItemDto>,
    pub total_count: usize,
    pub page: u32,
    pub page_size: u32,
    pub expiry_alert_days: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InventoryBatchActionInput {
    pub batch_id: String,
    /// `"WASTE_EXPIRED"` | `"WASTE_DAMAGED"` | `"MANUAL_ADJUSTMENT"`
    pub kind: String,
    pub quantity: Option<i64>,
    pub new_quantity: Option<i64>,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InventoryAddManualBatchInput {
    pub product_id: String,
    pub quantity: i64,
    pub expiry_date: Option<String>,
    pub unit_cost_cents: Option<i64>,
    pub note: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InventorySetMinStockInput {
    pub product_id: String,
    pub min_stock: i64,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct StockMovementFilter {
    pub query: Option<String>,
    pub product_id: Option<String>,
    /// `"ALL"`, `"WASTE"`, `"ADJUSTMENTS"`, `"CANCELLATIONS"`, or exact DB reason
    pub reason: Option<String>,
    pub date_from: Option<String>,
    pub date_to: Option<String>,
    pub page: Option<u32>,
    pub page_size: Option<u32>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StockMovementDto {
    pub id: String,
    pub product_id: String,
    pub product_name: String,
    pub product_brand: Option<String>,
    pub product_barcode: Option<String>,
    pub unit_symbol: String,
    pub unit_scale: i64,
    pub batch_id: String,
    pub batch_expiry_date: Option<String>,
    pub quantity_delta: i64,
    pub reason: String,
    pub scanner_name: Option<String>,
    pub reference_type: Option<String>,
    pub reference_id: Option<String>,
    pub note: Option<String>,
    pub created_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost_impact_cents: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StockMovementListResultDto {
    pub items: Vec<StockMovementDto>,
    pub total_count: usize,
    pub page: u32,
    pub page_size: u32,
}

fn expiry_cutoff_local_iso(conn: &Connection, expiry_alert_days: i64) -> AppResult<String> {
    conn.query_row(
        "SELECT date('now', 'localtime', ?1)",
        [format!("+{expiry_alert_days} days")],
        |r| r.get(0),
    )
    .map_err(|e| AppError::db("Error al calcular fecha límite de vencimiento", e))
}

pub fn inventory_summary_svc(
    conn: &Connection,
    admin_unlocked: bool,
) -> AppResult<InventorySummaryDto> {
    let expiry_alert_days = products::get_expiry_alert_days(conn);
    let today_iso =
        db::today_local_iso(conn).map_err(|e| AppError::db("Error al obtener fecha local", e))?;
    let cutoff_iso = expiry_cutoff_local_iso(conn, expiry_alert_days)?;

    let mut prod_stmt = conn
        .prepare(
            "SELECT p.min_stock, COALESCE(vs.quantity, 0) AS qty
             FROM product p
             LEFT JOIN v_stock vs ON vs.product_id = p.id
             WHERE p.is_deleted = 0",
        )
        .map_err(|e| AppError::db("Error al consultar resumen de productos", e))?;

    let mut total_products: i64 = 0;
    let mut products_with_stock: i64 = 0;
    let mut low_stock_count: i64 = 0;
    let mut out_of_stock_count: i64 = 0;

    let prod_rows = prod_stmt
        .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))
        .map_err(|e| AppError::db("Error al leer resumen de productos", e))?;
    for row in prod_rows {
        let (min_stock, qty) =
            row.map_err(|e| AppError::db("Error al mapear resumen de productos", e))?;
        total_products += 1;
        if qty > 0 {
            products_with_stock += 1;
        } else {
            out_of_stock_count += 1;
        }
        if min_stock > 0 && qty <= min_stock {
            low_stock_count += 1;
        }
    }

    let mut batch_stmt = conn
        .prepare(
            "SELECT b.expiry_date, b.quantity, b.unit_cost_mcents
             FROM batch b
             JOIN product p ON p.id = b.product_id
             WHERE b.quantity > 0 AND p.is_deleted = 0",
        )
        .map_err(|e| AppError::db("Error al consultar lotes activos", e))?;

    let mut expired_batches_count: i64 = 0;
    let mut expiring_soon_batches_count: i64 = 0;
    let mut total_valuation: i64 = 0;

    let batch_rows = batch_stmt
        .query_map([], |r| {
            Ok((
                r.get::<_, Option<String>>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, i64>(2)?,
            ))
        })
        .map_err(|e| AppError::db("Error al leer lotes activos", e))?;
    for row in batch_rows {
        let (expiry_date, qty, unit_cost_mcents) =
            row.map_err(|e| AppError::db("Error al mapear lotes activos", e))?;
        if let Some(exp) = expiry_date.as_deref() {
            if exp < today_iso.as_str() {
                expired_batches_count += 1;
            } else if exp <= cutoff_iso.as_str() {
                expiring_soon_batches_count += 1;
            }
        }
        if admin_unlocked {
            total_valuation =
                total_valuation.saturating_add(util::compute_slice_cost_cents(qty, unit_cost_mcents));
        }
    }

    let open_stock_count_id: Option<String> = conn
        .query_row(
            "SELECT id FROM stock_count WHERE status = 'OPEN' LIMIT 1",
            [],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| AppError::db("Error al consultar conteo abierto", e))?;

    Ok(InventorySummaryDto {
        total_products,
        products_with_stock,
        low_stock_count,
        out_of_stock_count,
        expired_batches_count,
        expiring_soon_batches_count,
        expiry_alert_days,
        has_open_stock_count: open_stock_count_id.is_some(),
        open_stock_count_id,
        total_valuation_cents: if admin_unlocked {
            Some(total_valuation)
        } else {
            None
        },
    })
}

pub fn inventory_stock_list_svc(
    conn: &Connection,
    app_paths: &AppPaths,
    filter: InventoryStockListFilter,
    admin_unlocked: bool,
) -> AppResult<InventoryStockListResultDto> {
    let expiry_alert_days = products::get_expiry_alert_days(conn);
    let today_iso =
        db::today_local_iso(conn).map_err(|e| AppError::db("Error al obtener fecha local", e))?;
    let cutoff_iso = expiry_cutoff_local_iso(conn, expiry_alert_days)?;

    let mut prod_stmt = conn
        .prepare(
            "SELECT p.id,
                    p.name,
                    p.brand,
                    p.barcode,
                    u.id,
                    u.code,
                    u.symbol,
                    u.scale,
                    p.is_perishable,
                    p.min_stock,
                    p.image_path
             FROM product p
             JOIN unit u ON u.id = p.unit_id
             WHERE p.is_deleted = 0
             ORDER BY p.name ASC",
        )
        .map_err(|e| AppError::db("Error al consultar productos de inventario", e))?;

    struct RawProduct {
        id: String,
        name: String,
        brand: Option<String>,
        barcode: Option<String>,
        unit_id: String,
        unit_code: String,
        unit_symbol: String,
        unit_scale: i64,
        is_perishable: bool,
        min_stock: i64,
        image_path: Option<String>,
    }

    let raw_products = prod_stmt
        .query_map([], |r| {
            Ok(RawProduct {
                id: r.get(0)?,
                name: r.get(1)?,
                brand: r.get(2)?,
                barcode: r.get(3)?,
                unit_id: r.get(4)?,
                unit_code: r.get(5)?,
                unit_symbol: r.get(6)?,
                unit_scale: r.get(7)?,
                is_perishable: r.get::<_, i64>(8)? == 1,
                min_stock: r.get(9)?,
                image_path: r.get(10)?,
            })
        })
        .map_err(|e| AppError::db("Error al leer productos de inventario", e))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| AppError::db("Error al mapear productos de inventario", e))?;

    let mut pres_stmt = conn
        .prepare(
            "SELECT pp.id, pp.product_id, pp.name, pp.units_per_pack, pp.barcode, pp.is_base
             FROM product_presentation pp
             JOIN product p ON p.id = pp.product_id
             WHERE pp.is_deleted = 0 AND p.is_deleted = 0
             ORDER BY pp.is_base DESC, pp.units_per_pack ASC, pp.name ASC",
        )
        .map_err(|e| AppError::db("Error al consultar presentaciones", e))?;

    struct RawPres {
        id: String,
        product_id: String,
        name: String,
        units_per_pack: i64,
        barcode: Option<String>,
        is_base: bool,
    }

    let mut pres_by_product: HashMap<String, Vec<RawPres>> = HashMap::new();
    let pres_rows = pres_stmt
        .query_map([], |r| {
            Ok(RawPres {
                id: r.get(0)?,
                product_id: r.get(1)?,
                name: r.get(2)?,
                units_per_pack: r.get(3)?,
                barcode: r.get(4)?,
                is_base: r.get::<_, i64>(5)? == 1,
            })
        })
        .map_err(|e| AppError::db("Error al leer presentaciones", e))?;
    for row in pres_rows {
        let pr = row.map_err(|e| AppError::db("Error al mapear presentaciones", e))?;
        pres_by_product
            .entry(pr.product_id.clone())
            .or_default()
            .push(pr);
    }

    let mut batch_stmt = conn
        .prepare(
            "SELECT b.id,
                    b.product_id,
                    b.expiry_date,
                    b.quantity,
                    b.unit_cost_mcents,
                    b.received_at,
                    b.purchase_item_id,
                    CASE
                        WHEN b.expiry_date IS NOT NULL
                        THEN CAST(julianday(b.expiry_date) - julianday(date('now', 'localtime')) AS INTEGER)
                        ELSE NULL
                    END AS days_until_expiry
             FROM batch b
             JOIN product p ON p.id = b.product_id
             WHERE b.quantity > 0 AND p.is_deleted = 0
             ORDER BY b.expiry_date IS NULL ASC, b.expiry_date ASC, b.received_at ASC, b.id ASC",
        )
        .map_err(|e| AppError::db("Error al consultar lotes", e))?;

    struct RawBatch {
        id: String,
        product_id: String,
        expiry_date: Option<String>,
        quantity: i64,
        unit_cost_mcents: i64,
        received_at: String,
        purchase_item_id: Option<String>,
        days_until_expiry: Option<i64>,
    }

    let mut batches_by_product: HashMap<String, Vec<RawBatch>> = HashMap::new();
    let batch_rows = batch_stmt
        .query_map([], |r| {
            Ok(RawBatch {
                id: r.get(0)?,
                product_id: r.get(1)?,
                expiry_date: r.get(2)?,
                quantity: r.get(3)?,
                unit_cost_mcents: r.get(4)?,
                received_at: r.get(5)?,
                purchase_item_id: r.get(6)?,
                days_until_expiry: r.get(7)?,
            })
        })
        .map_err(|e| AppError::db("Error al leer lotes", e))?;
    for row in batch_rows {
        let b = row.map_err(|e| AppError::db("Error al mapear lotes", e))?;
        batches_by_product
            .entry(b.product_id.clone())
            .or_default()
            .push(b);
    }

    let mut last_cost_by_product: HashMap<String, i64> = HashMap::new();
    if admin_unlocked {
        let mut cost_stmt = conn
            .prepare(
                "SELECT product_id, unit_cost_mcents
                 FROM purchase_price
                 WHERE end_date IS NULL",
            )
            .map_err(|e| AppError::db("Error al consultar costos vigentes", e))?;
        let cost_rows = cost_stmt
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))
            .map_err(|e| AppError::db("Error al leer costos vigentes", e))?;
        for row in cost_rows {
            let (pid, mc) = row.map_err(|e| AppError::db("Error al mapear costos vigentes", e))?;
            last_cost_by_product.insert(pid, mc);
        }
    }

    let raw_query = filter.query.unwrap_or_default();
    let norm_query = util::normalize_search_text(&raw_query);
    let norm_bc = util::normalize_barcode(&raw_query);
    let has_query = !norm_query.is_empty();
    let has_bc = !norm_bc.is_empty();

    let filter_key = filter
        .filter
        .unwrap_or_else(|| "ALL".to_string())
        .trim()
        .to_ascii_uppercase();

    let mut matched: Vec<InventoryStockItemDto> = Vec::new();

    for p in raw_products {
        let pres_list = pres_by_product.remove(&p.id).unwrap_or_default();
        if has_query {
            let name_match = util::normalize_search_text(&p.name).contains(&norm_query);
            let brand_match = p
                .brand
                .as_deref()
                .is_some_and(|b| util::normalize_search_text(b).contains(&norm_query));
            let prod_bc_match = p.barcode.as_deref().is_some_and(|bc| {
                bc.to_lowercase().contains(&norm_query)
                    || (has_bc && util::normalize_barcode(bc) == norm_bc)
            });
            let pres_bc_match = pres_list.iter().any(|pr| {
                pr.barcode.as_deref().is_some_and(|bc| {
                    bc.to_lowercase().contains(&norm_query)
                        || (has_bc && util::normalize_barcode(bc) == norm_bc)
                })
            });
            if !name_match && !brand_match && !prod_bc_match && !pres_bc_match {
                continue;
            }
        }

        let raw_batches = batches_by_product.remove(&p.id).unwrap_or_default();
        let mut stock_quantity: i64 = 0;
        let mut has_expired_batch = false;
        let mut has_expiring_soon_batch = false;
        let mut nearest_expiry_date: Option<String> = None;
        let mut valuation_total: i64 = 0;

        let mut batch_dtos: Vec<InventoryBatchDto> = Vec::with_capacity(raw_batches.len());
        for b in raw_batches {
            stock_quantity = stock_quantity.saturating_add(b.quantity);
            let is_expired = b
                .expiry_date
                .as_deref()
                .is_some_and(|d| d < today_iso.as_str());
            let is_expiring_soon = b
                .expiry_date
                .as_deref()
                .is_some_and(|d| d >= today_iso.as_str() && d <= cutoff_iso.as_str());
            if is_expired {
                has_expired_batch = true;
            }
            if is_expiring_soon {
                has_expiring_soon_batch = true;
            }
            if nearest_expiry_date.is_none() && b.expiry_date.is_some() {
                nearest_expiry_date = b.expiry_date.clone();
            }
            let slice_val = util::compute_slice_cost_cents(b.quantity, b.unit_cost_mcents);
            if admin_unlocked {
                valuation_total = valuation_total.saturating_add(slice_val);
            }
            batch_dtos.push(InventoryBatchDto {
                id: b.id,
                product_id: b.product_id,
                expiry_date: b.expiry_date,
                quantity: b.quantity,
                received_at: b.received_at,
                days_until_expiry: b.days_until_expiry,
                is_expired,
                is_expiring_soon,
                source_kind: if b.purchase_item_id.is_some() {
                    "PURCHASE".to_string()
                } else {
                    "MANUAL".to_string()
                },
                unit_cost_mcents: if admin_unlocked {
                    Some(b.unit_cost_mcents)
                } else {
                    None
                },
                unit_cost_cents: if admin_unlocked {
                    Some(util::unit_cost_mcents_to_sale_unit_cents(
                        b.unit_cost_mcents,
                        p.unit_scale,
                    ))
                } else {
                    None
                },
                valuation_cents: if admin_unlocked { Some(slice_val) } else { None },
            });
        }

        let is_out_of_stock = stock_quantity == 0;
        let is_low_stock = p.min_stock > 0 && stock_quantity <= p.min_stock;

        let passes_filter = match filter_key.as_str() {
            "WITH_STOCK" => stock_quantity > 0,
            "LOW_STOCK" => is_low_stock,
            "OUT_OF_STOCK" => is_out_of_stock,
            "EXPIRED" => has_expired_batch,
            "EXPIRING_SOON" => has_expiring_soon_batch,
            _ => true,
        };
        if !passes_filter {
            continue;
        }

        let last_unit_cost_cents = if admin_unlocked {
            last_cost_by_product
                .get(&p.id)
                .map(|mc| util::unit_cost_mcents_to_sale_unit_cents(*mc, p.unit_scale))
        } else {
            None
        };

        let active_batches_count = batch_dtos.len();
        let pres_minis = pres_list
            .into_iter()
            .map(|pr| InventoryPresentationMiniDto {
                id: pr.id,
                name: pr.name,
                units_per_pack: pr.units_per_pack,
                is_base: pr.is_base,
            })
            .collect();

        matched.push(InventoryStockItemDto {
            image_preview_path: app_paths.resolve_product_image(p.image_path.as_deref()),
            product_id: p.id,
            name: p.name,
            brand: p.brand,
            barcode: p.barcode,
            unit_id: p.unit_id,
            unit_code: p.unit_code,
            unit_symbol: p.unit_symbol,
            unit_scale: p.unit_scale,
            is_perishable: p.is_perishable,
            min_stock: p.min_stock,
            stock_quantity,
            active_batches_count,
            is_low_stock,
            is_out_of_stock,
            has_expired_batch,
            has_expiring_soon_batch,
            nearest_expiry_date,
            presentations: pres_minis,
            batches: batch_dtos,
            valuation_cents: if admin_unlocked {
                Some(valuation_total)
            } else {
                None
            },
            last_unit_cost_cents,
        });
    }

    let sort_key = filter
        .sort
        .unwrap_or_else(|| "NAME_ASC".to_string())
        .trim()
        .to_ascii_uppercase();
    matched.sort_by(|a, b| match sort_key.as_str() {
        "NAME_DESC" => util::normalize_search_text(&b.name)
            .cmp(&util::normalize_search_text(&a.name)),
        "STOCK_ASC" => a
            .stock_quantity
            .cmp(&b.stock_quantity)
            .then_with(|| util::normalize_search_text(&a.name).cmp(&util::normalize_search_text(&b.name))),
        "STOCK_DESC" => b
            .stock_quantity
            .cmp(&a.stock_quantity)
            .then_with(|| util::normalize_search_text(&a.name).cmp(&util::normalize_search_text(&b.name))),
        "EXPIRY_ASC" => match (a.nearest_expiry_date.as_deref(), b.nearest_expiry_date.as_deref()) {
            (Some(ea), Some(eb)) => ea
                .cmp(eb)
                .then_with(|| util::normalize_search_text(&a.name).cmp(&util::normalize_search_text(&b.name))),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => util::normalize_search_text(&a.name).cmp(&util::normalize_search_text(&b.name)),
        },
        _ => util::normalize_search_text(&a.name)
            .cmp(&util::normalize_search_text(&b.name)),
    });

    let total_count = matched.len();
    let page_size = filter.page_size.unwrap_or(50).clamp(1, 200);
    let page = filter.page.unwrap_or(1).max(1);
    let start = ((page - 1) as usize).saturating_mul(page_size as usize);
    let items = if start >= total_count {
        Vec::new()
    } else {
        matched
            .into_iter()
            .skip(start)
            .take(page_size as usize)
            .collect()
    };

    Ok(InventoryStockListResultDto {
        items,
        total_count,
        page,
        page_size,
        expiry_alert_days,
    })
}

pub fn inventory_batch_action_svc(
    conn: &mut Connection,
    input: InventoryBatchActionInput,
    admin_unlocked: bool,
) -> AppResult<()> {
    let kind = input.kind.trim().to_ascii_uppercase();
    if !matches!(
        kind.as_str(),
        "WASTE_EXPIRED" | "WASTE_DAMAGED" | "MANUAL_ADJUSTMENT"
    ) {
        return Err(AppError::validation(
            "Tipo de movimiento inválido. Usá WASTE_EXPIRED, WASTE_DAMAGED o MANUAL_ADJUSTMENT.",
        ));
    }

    if kind == "MANUAL_ADJUSTMENT" && !admin_unlocked {
        return Err(AppError::admin_required());
    }

    let trimmed_note = input
        .note
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    if kind == "WASTE_DAMAGED" && trimmed_note.is_none() {
        return Err(AppError::validation(
            "Indicá un motivo o nota para registrar la baja por rotura/daño.",
        ));
    }
    if kind == "MANUAL_ADJUSTMENT" && trimmed_note.is_none() {
        return Err(AppError::validation(
            "Indicá un motivo o nota para registrar el ajuste manual.",
        ));
    }

    let now = db::now_utc_iso(conn).map_err(|e| AppError::db("Error al obtener fecha UTC", e))?;
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|e| AppError::db("Error al iniciar transacción de inventario", e))?;

    let row: Option<(String, i64)> = tx
        .query_row(
            "SELECT b.product_id, b.quantity
             FROM batch b
             JOIN product p ON p.id = b.product_id
             WHERE b.id = ?1 AND p.is_deleted = 0",
            [&input.batch_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(|e| AppError::db("Error al buscar lote", e))?;

    let (product_id, current_qty) =
        row.ok_or_else(|| AppError::validation("El lote indicado no existe."))?;

    let (updated_qty, delta, final_note) = if kind == "MANUAL_ADJUSTMENT" {
        let new_qty = input.new_quantity.ok_or_else(|| {
            AppError::invalid_quantity("Indicá la nueva cantidad exacta del lote.")
        })?;
        if new_qty < 0 {
            return Err(AppError::invalid_quantity(
                "La cantidad del lote no puede ser negativa.",
            ));
        }
        let d = new_qty - current_qty;
        if d == 0 {
            return Err(AppError::invalid_quantity(
                "La nueva cantidad es igual a la actual; no hay ajuste para registrar.",
            ));
        }
        (new_qty, d, trimmed_note.unwrap_or("Ajuste manual").to_string())
    } else {
        if current_qty <= 0 {
            return Err(AppError::invalid_quantity(
                "El lote ya no tiene stock disponible.",
            ));
        }
        let qty = input.quantity.unwrap_or(current_qty);
        if qty <= 0 || qty > current_qty {
            return Err(AppError::invalid_quantity(format!(
                "La cantidad a dar de baja debe estar entre 1 y {current_qty}."
            )));
        }
        let default_note = if kind == "WASTE_EXPIRED" {
            "Baja por vencimiento"
        } else {
            "Baja por rotura / daño"
        };
        (
            current_qty - qty,
            -qty,
            trimmed_note.unwrap_or(default_note).to_string(),
        )
    };

    tx.execute(
        "UPDATE batch SET quantity = ?1 WHERE id = ?2",
        (updated_qty, &input.batch_id),
    )
    .map_err(|e| AppError::db("Error al actualizar stock del lote", e))?;

    tx.execute(
        "INSERT INTO stock_movement (
            id, product_id, batch_id, quantity_delta, reason,
            scanner_id, reference_type, reference_id, note, created_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, NULL, NULL, NULL, ?6, ?7)",
        (
            db::new_id(),
            &product_id,
            &input.batch_id,
            delta,
            &kind,
            &final_note,
            &now,
        ),
    )
    .map_err(|e| AppError::db("Error al registrar movimiento de stock", e))?;

    tx.commit()
        .map_err(|e| AppError::db("Error al confirmar movimiento de inventario", e))?;
    Ok(())
}

pub fn inventory_add_manual_batch_svc(
    conn: &mut Connection,
    input: InventoryAddManualBatchInput,
    admin_unlocked: bool,
) -> AppResult<String> {
    if !admin_unlocked {
        return Err(AppError::admin_required());
    }

    if input.quantity <= 0 {
        return Err(AppError::invalid_quantity(
            "La cantidad inicial del lote debe ser mayor a 0.",
        ));
    }
    let note = input.note.trim();
    if note.is_empty() {
        return Err(AppError::validation(
            "Indicá un motivo o nota para crear el lote manual.",
        ));
    }
    if let Some(cost) = input.unit_cost_cents {
        if cost < 0 {
            return Err(AppError::invalid_price(
                "El costo unitario no puede ser negativo.",
            ));
        }
    }

    let now = db::now_utc_iso(conn).map_err(|e| AppError::db("Error al obtener fecha UTC", e))?;
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|e| AppError::db("Error al iniciar transacción de lote manual", e))?;

    let prod_row: Option<(String, bool, i64)> = tx
        .query_row(
            "SELECT p.name, p.is_perishable, u.scale
             FROM product p
             JOIN unit u ON u.id = p.unit_id
             WHERE p.id = ?1 AND p.is_deleted = 0",
            [&input.product_id],
            |r| Ok((r.get(0)?, r.get::<_, i64>(1)? == 1, r.get(2)?)),
        )
        .optional()
        .map_err(|e| AppError::db("Error al buscar producto", e))?;

    let (product_name, is_perishable, unit_scale) =
        prod_row.ok_or_else(|| AppError::validation("El producto indicado no existe."))?;

    let expiry_date: Option<String> = if is_perishable {
        let raw = input
            .expiry_date
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| AppError::expiry_required(&product_name))?;
        util::validate_iso_date_format(raw)?;
        Some(raw.to_string())
    } else {
        None
    };

    let unit_cost_mcents = if let Some(cost_cents) = input.unit_cost_cents {
        util::compute_unit_cost_mcents(cost_cents, unit_scale)
    } else {
        tx.query_row(
            "SELECT unit_cost_mcents
             FROM purchase_price
             WHERE product_id = ?1 AND end_date IS NULL",
            [&input.product_id],
            |r| r.get::<_, i64>(0),
        )
        .optional()
        .map_err(|e| AppError::db("Error al consultar último costo del producto", e))?
        .unwrap_or(0)
    };

    let batch_id = db::new_id();
    tx.execute(
        "INSERT INTO batch (
            id, product_id, purchase_item_id, expiry_date,
            quantity, unit_cost_mcents, received_at
         ) VALUES (?1, ?2, NULL, ?3, ?4, ?5, ?6)",
        (
            &batch_id,
            &input.product_id,
            &expiry_date,
            input.quantity,
            unit_cost_mcents,
            &now,
        ),
    )
    .map_err(|e| AppError::db("Error al crear lote manual", e))?;

    tx.execute(
        "INSERT INTO stock_movement (
            id, product_id, batch_id, quantity_delta, reason,
            scanner_id, reference_type, reference_id, note, created_at
         ) VALUES (?1, ?2, ?3, ?4, 'MANUAL_ADJUSTMENT', NULL, NULL, NULL, ?5, ?6)",
        (
            db::new_id(),
            &input.product_id,
            &batch_id,
            input.quantity,
            note,
            &now,
        ),
    )
    .map_err(|e| AppError::db("Error al registrar movimiento de lote manual", e))?;

    tx.commit()
        .map_err(|e| AppError::db("Error al confirmar lote manual", e))?;
    Ok(batch_id)
}

pub fn inventory_set_min_stock_svc(
    conn: &Connection,
    input: InventorySetMinStockInput,
) -> AppResult<()> {
    if input.min_stock < 0 {
        return Err(AppError::invalid_quantity(
            "El stock mínimo no puede ser negativo.",
        ));
    }
    let now = db::now_utc_iso(conn).map_err(|e| AppError::db("Error al obtener fecha UTC", e))?;
    let updated = conn
        .execute(
            "UPDATE product SET min_stock = ?1, updated_at = ?2 WHERE id = ?3 AND is_deleted = 0",
            (input.min_stock, &now, &input.product_id),
        )
        .map_err(|e| AppError::db("Error al actualizar stock mínimo", e))?;
    if updated == 0 {
        return Err(AppError::validation("El producto indicado no existe."));
    }
    Ok(())
}

pub fn inventory_movement_list_svc(
    conn: &Connection,
    filter: StockMovementFilter,
    admin_unlocked: bool,
) -> AppResult<StockMovementListResultDto> {
    let mut clauses: Vec<String> = Vec::new();
    let mut params: Vec<Value> = Vec::new();

    if let Some(pid) = filter
        .product_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        clauses.push("sm.product_id = ?".to_string());
        params.push(Value::Text(pid.to_string()));
    }

    if let Some(reason_raw) = filter
        .reason
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let r = reason_raw.to_ascii_uppercase();
        match r.as_str() {
            "ALL" => {}
            "WASTE" => clauses.push("sm.reason IN ('WASTE_EXPIRED', 'WASTE_DAMAGED')".to_string()),
            "ADJUSTMENTS" => {
                clauses.push("sm.reason IN ('MANUAL_ADJUSTMENT', 'COUNT_ADJUSTMENT')".to_string())
            }
            "CANCELLATIONS" => {
                clauses.push("sm.reason IN ('SALE_CANCEL', 'PURCHASE_CANCEL')".to_string())
            }
            exact @ ("PURCHASE" | "SALE" | "SALE_CANCEL" | "PURCHASE_CANCEL"
            | "RETURN_RESTOCK" | "WASTE_EXPIRED" | "WASTE_DAMAGED"
            | "COUNT_ADJUSTMENT" | "MANUAL_ADJUSTMENT") => {
                clauses.push("sm.reason = ?".to_string());
                params.push(Value::Text(exact.to_string()));
            }
            _ => {
                return Err(AppError::validation(
                    "Filtro de motivo de movimiento inválido.",
                ));
            }
        }
    }

    if let Some(df) = filter
        .date_from
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        util::validate_iso_date_format(df)?;
        let start_utc: String = conn
            .query_row(
                "SELECT strftime('%Y-%m-%dT%H:%M:%SZ', ?1 || ' 00:00:00', 'utc')",
                [df],
                |r| r.get(0),
            )
            .map_err(|e| AppError::db("Error al convertir fecha desde", e))?;
        clauses.push("sm.created_at >= ?".to_string());
        params.push(Value::Text(start_utc));
    }

    if let Some(dt) = filter
        .date_to
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        util::validate_iso_date_format(dt)?;
        let end_utc: String = conn
            .query_row(
                "SELECT strftime('%Y-%m-%dT%H:%M:%SZ', date(?1, '+1 day') || ' 00:00:00', 'utc')",
                [dt],
                |r| r.get(0),
            )
            .map_err(|e| AppError::db("Error al convertir fecha hasta", e))?;
        clauses.push("sm.created_at < ?".to_string());
        params.push(Value::Text(end_utc));
    }

    let where_sql = if clauses.is_empty() {
        String::new()
    } else {
        format!("WHERE {}", clauses.join(" AND "))
    };

    let sql = format!(
        "SELECT sm.id,
                sm.product_id,
                p.name,
                p.brand,
                p.barcode,
                u.symbol,
                u.scale,
                sm.batch_id,
                b.expiry_date,
                sm.quantity_delta,
                sm.reason,
                s.name,
                sm.reference_type,
                sm.reference_id,
                sm.note,
                sm.created_at,
                b.unit_cost_mcents
         FROM stock_movement sm
         JOIN product p ON p.id = sm.product_id
         JOIN unit u ON u.id = p.unit_id
         JOIN batch b ON b.id = sm.batch_id
         LEFT JOIN scanner s ON s.id = sm.scanner_id
         {where_sql}
         ORDER BY sm.created_at DESC, sm.id DESC"
    );

    let mut stmt = conn
        .prepare(&sql)
        .map_err(|e| AppError::db("Error al consultar movimientos de stock", e))?;

    struct RawMov {
        id: String,
        product_id: String,
        product_name: String,
        product_brand: Option<String>,
        product_barcode: Option<String>,
        unit_symbol: String,
        unit_scale: i64,
        batch_id: String,
        batch_expiry_date: Option<String>,
        quantity_delta: i64,
        reason: String,
        scanner_name: Option<String>,
        reference_type: Option<String>,
        reference_id: Option<String>,
        note: Option<String>,
        created_at: String,
        unit_cost_mcents: i64,
    }

    let raw_rows = stmt
        .query_map(params_from_iter(params.iter()), |r| {
            Ok(RawMov {
                id: r.get(0)?,
                product_id: r.get(1)?,
                product_name: r.get(2)?,
                product_brand: r.get(3)?,
                product_barcode: r.get(4)?,
                unit_symbol: r.get(5)?,
                unit_scale: r.get(6)?,
                batch_id: r.get(7)?,
                batch_expiry_date: r.get(8)?,
                quantity_delta: r.get(9)?,
                reason: r.get(10)?,
                scanner_name: r.get(11)?,
                reference_type: r.get(12)?,
                reference_id: r.get(13)?,
                note: r.get(14)?,
                created_at: r.get(15)?,
                unit_cost_mcents: r.get(16)?,
            })
        })
        .map_err(|e| AppError::db("Error al ejecutar consulta de movimientos", e))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| AppError::db("Error al mapear movimientos de stock", e))?;

    let raw_query = filter.query.unwrap_or_default();
    let norm_query = util::normalize_search_text(&raw_query);
    let norm_bc = util::normalize_barcode(&raw_query);
    let has_query = !norm_query.is_empty();
    let has_bc = !norm_bc.is_empty();

    let mut matched: Vec<StockMovementDto> = Vec::new();
    for m in raw_rows {
        if has_query {
            let name_match = util::normalize_search_text(&m.product_name).contains(&norm_query);
            let brand_match = m
                .product_brand
                .as_deref()
                .is_some_and(|b| util::normalize_search_text(b).contains(&norm_query));
            let bc_match = m.product_barcode.as_deref().is_some_and(|bc| {
                bc.to_lowercase().contains(&norm_query)
                    || (has_bc && util::normalize_barcode(bc) == norm_bc)
            });
            let note_match = m
                .note
                .as_deref()
                .is_some_and(|n| util::normalize_search_text(n).contains(&norm_query));
            if !name_match && !brand_match && !bc_match && !note_match {
                continue;
            }
        }

        let cost_impact_cents = if admin_unlocked {
            let abs_qty = m.quantity_delta.saturating_abs();
            let slice = util::compute_slice_cost_cents(abs_qty, m.unit_cost_mcents);
            Some(if m.quantity_delta >= 0 { slice } else { -slice })
        } else {
            None
        };

        matched.push(StockMovementDto {
            id: m.id,
            product_id: m.product_id,
            product_name: m.product_name,
            product_brand: m.product_brand,
            product_barcode: m.product_barcode,
            unit_symbol: m.unit_symbol,
            unit_scale: m.unit_scale,
            batch_id: m.batch_id,
            batch_expiry_date: m.batch_expiry_date,
            quantity_delta: m.quantity_delta,
            reason: m.reason,
            scanner_name: m.scanner_name,
            reference_type: m.reference_type,
            reference_id: m.reference_id,
            note: m.note,
            created_at: m.created_at,
            cost_impact_cents,
        });
    }

    let total_count = matched.len();
    let page_size = filter.page_size.unwrap_or(50).clamp(1, 200);
    let page = filter.page.unwrap_or(1).max(1);
    let start = ((page - 1) as usize).saturating_mul(page_size as usize);
    let items = if start >= total_count {
        Vec::new()
    } else {
        matched
            .into_iter()
            .skip(start)
            .take(page_size as usize)
            .collect()
    };

    Ok(StockMovementListResultDto {
        items,
        total_count,
        page,
        page_size,
    })
}

#[tauri::command]
pub fn inventory_summary(
    db: State<'_, Db>,
    admin: State<'_, AdminState>,
) -> AppResult<InventorySummaryDto> {
    let conn = db
        .0
        .lock()
        .map_err(|_| AppError::new("DB_ERROR", "No se pudo bloquear la base de datos."))?;
    let unlocked = admin.is_unlocked();
    let res = inventory_summary_svc(&conn, unlocked)?;
    if unlocked {
        admin.touch_on_success(&conn);
    }
    Ok(res)
}

#[tauri::command]
pub fn inventory_stock_list(
    db: State<'_, Db>,
    app_paths: State<'_, AppPaths>,
    admin: State<'_, AdminState>,
    filter: InventoryStockListFilter,
) -> AppResult<InventoryStockListResultDto> {
    let conn = db
        .0
        .lock()
        .map_err(|_| AppError::new("DB_ERROR", "No se pudo bloquear la base de datos."))?;
    let unlocked = admin.is_unlocked();
    let res = inventory_stock_list_svc(&conn, &app_paths, filter, unlocked)?;
    if unlocked {
        admin.touch_on_success(&conn);
    }
    Ok(res)
}

#[tauri::command]
pub fn inventory_batch_action(
    db: State<'_, Db>,
    admin: State<'_, AdminState>,
    input: InventoryBatchActionInput,
) -> AppResult<()> {
    let is_manual = input.kind.trim().eq_ignore_ascii_case("MANUAL_ADJUSTMENT");
    let unlocked = if is_manual {
        admin.require_unlocked()?;
        true
    } else {
        admin.is_unlocked()
    };

    let mut conn = db
        .0
        .lock()
        .map_err(|_| AppError::new("DB_ERROR", "No se pudo bloquear la base de datos."))?;
    inventory_batch_action_svc(&mut conn, input, unlocked)?;
    if is_manual {
        admin.touch_on_success(&conn);
    }
    Ok(())
}

#[tauri::command]
pub fn inventory_add_manual_batch(
    db: State<'_, Db>,
    admin: State<'_, AdminState>,
    input: InventoryAddManualBatchInput,
) -> AppResult<String> {
    admin.require_unlocked()?;
    let mut conn = db
        .0
        .lock()
        .map_err(|_| AppError::new("DB_ERROR", "No se pudo bloquear la base de datos."))?;
    let batch_id = inventory_add_manual_batch_svc(&mut conn, input, true)?;
    admin.touch_on_success(&conn);
    Ok(batch_id)
}

#[tauri::command]
pub fn inventory_set_min_stock(
    db: State<'_, Db>,
    input: InventorySetMinStockInput,
) -> AppResult<()> {
    let conn = db
        .0
        .lock()
        .map_err(|_| AppError::new("DB_ERROR", "No se pudo bloquear la base de datos."))?;
    inventory_set_min_stock_svc(&conn, input)
}

#[tauri::command]
pub fn inventory_movement_list(
    db: State<'_, Db>,
    admin: State<'_, AdminState>,
    filter: StockMovementFilter,
) -> AppResult<StockMovementListResultDto> {
    let conn = db
        .0
        .lock()
        .map_err(|_| AppError::new("DB_ERROR", "No se pudo bloquear la base de datos."))?;
    let unlocked = admin.is_unlocked();
    let res = inventory_movement_list_svc(&conn, filter, unlocked)?;
    if unlocked {
        admin.touch_on_success(&conn);
    }
    Ok(res)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn unit_id(conn: &Connection) -> String {
        conn.query_row("SELECT id FROM unit WHERE code = 'UNIT'", [], |r| r.get(0))
            .unwrap()
    }

    fn insert_product(
        conn: &Connection,
        id: &str,
        name: &str,
        barcode: Option<&str>,
        is_perishable: bool,
        min_stock: i64,
    ) {
        let uid = unit_id(conn);
        conn.execute(
            "INSERT INTO product (id, name, barcode, unit_id, is_perishable, min_stock, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z')",
            (id, name, barcode, uid, if is_perishable { 1 } else { 0 }, min_stock),
        )
        .unwrap();
        conn.execute(
            "INSERT INTO product_presentation (id, product_id, name, units_per_pack, is_base, created_at)
             VALUES (?1, ?2, 'Unidad', 1, 1, '2026-01-01T00:00:00Z')",
            (db::new_id(), id),
        )
        .unwrap();
    }

    fn insert_batch(
        conn: &Connection,
        id: &str,
        product_id: &str,
        qty: i64,
        unit_cost_mcents: i64,
        expiry: Option<&str>,
    ) {
        conn.execute(
            "INSERT INTO batch (id, product_id, expiry_date, quantity, unit_cost_mcents, received_at)
             VALUES (?1, ?2, ?3, ?4, ?5, '2026-01-02T10:00:00Z')",
            (id, product_id, expiry, qty, unit_cost_mcents),
        )
        .unwrap();
    }

    #[test]
    fn summary_hides_valuation_when_locked_and_counts_states() {
        let db = Db::open_in_memory().unwrap();
        let conn = db.0.lock().unwrap();
        insert_product(&conn, "p1", "Leche", Some("7791"), true, 10);
        insert_product(&conn, "p2", "Yerba", Some("7792"), false, 5);
        insert_batch(&conn, "b1", "p1", 4, 100_000, Some("2020-01-01")); // expired, 4 * $1 = $4 (400 cents)
        insert_batch(&conn, "b2", "p2", 0, 200_000, None);

        let locked = inventory_summary_svc(&conn, false).unwrap();
        assert_eq!(locked.total_products, 2);
        assert_eq!(locked.products_with_stock, 1);
        assert_eq!(locked.low_stock_count, 2);
        assert_eq!(locked.out_of_stock_count, 1);
        assert_eq!(locked.expired_batches_count, 1);
        assert_eq!(locked.total_valuation_cents, None);

        let unlocked = inventory_summary_svc(&conn, true).unwrap();
        assert_eq!(unlocked.total_valuation_cents, Some(400));
    }

    #[test]
    fn waste_actions_work_without_admin_and_validate_quantity_and_note() {
        let db = Db::open_in_memory().unwrap();
        let mut conn = db.0.lock().unwrap();
        insert_product(&conn, "p1", "Yogur", Some("7793"), true, 0);
        insert_batch(&conn, "b1", "p1", 5, 100_000, Some("2026-12-01"));

        // Damaged requires note
        let err = inventory_batch_action_svc(
            &mut conn,
            InventoryBatchActionInput {
                batch_id: "b1".into(),
                kind: "WASTE_DAMAGED".into(),
                quantity: Some(1),
                new_quantity: None,
                note: Some("   ".into()),
            },
            false,
        )
        .unwrap_err();
        assert_eq!(err.code, "VALIDATION_ERROR");

        // Over-quantity rejected
        let err = inventory_batch_action_svc(
            &mut conn,
            InventoryBatchActionInput {
                batch_id: "b1".into(),
                kind: "WASTE_EXPIRED".into(),
                quantity: Some(9),
                new_quantity: None,
                note: None,
            },
            false,
        )
        .unwrap_err();
        assert_eq!(err.code, "INVALID_QUANTITY");

        // Valid expired write-off (no admin, empty note defaults)
        inventory_batch_action_svc(
            &mut conn,
            InventoryBatchActionInput {
                batch_id: "b1".into(),
                kind: "WASTE_EXPIRED".into(),
                quantity: Some(2),
                new_quantity: None,
                note: None,
            },
            false,
        )
        .unwrap();

        // Valid damaged write-off (no admin, with note)
        inventory_batch_action_svc(
            &mut conn,
            InventoryBatchActionInput {
                batch_id: "b1".into(),
                kind: "WASTE_DAMAGED".into(),
                quantity: Some(1),
                new_quantity: None,
                note: Some("Envase pinchado".into()),
            },
            false,
        )
        .unwrap();

        let remaining: i64 = conn
            .query_row("SELECT quantity FROM batch WHERE id = 'b1'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(remaining, 2);

        let mov_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM stock_movement WHERE batch_id = 'b1' AND quantity_delta < 0",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(mov_count, 2);
    }

    #[test]
    fn manual_adjustment_and_manual_batch_require_admin_and_audit() {
        let db = Db::open_in_memory().unwrap();
        let mut conn = db.0.lock().unwrap();
        insert_product(&conn, "p1", "Arroz", Some("7794"), false, 3);
        insert_batch(&conn, "b1", "p1", 10, 50_000, None);

        // Locked manual adjustment fails
        let err = inventory_batch_action_svc(
            &mut conn,
            InventoryBatchActionInput {
                batch_id: "b1".into(),
                kind: "MANUAL_ADJUSTMENT".into(),
                quantity: None,
                new_quantity: Some(12),
                note: Some("Conteo rápido".into()),
            },
            false,
        )
        .unwrap_err();
        assert_eq!(err.code, "ADMIN_REQUIRED");

        // Unlocked manual adjustment succeeds (+2)
        inventory_batch_action_svc(
            &mut conn,
            InventoryBatchActionInput {
                batch_id: "b1".into(),
                kind: "MANUAL_ADJUSTMENT".into(),
                quantity: None,
                new_quantity: Some(12),
                note: Some("Sobran 2 paquetes".into()),
            },
            true,
        )
        .unwrap();

        // Locked add manual batch fails
        let err = inventory_add_manual_batch_svc(
            &mut conn,
            InventoryAddManualBatchInput {
                product_id: "p1".into(),
                quantity: 5,
                expiry_date: None,
                unit_cost_cents: Some(1500),
                note: "Carga manual".into(),
            },
            false,
        )
        .unwrap_err();
        assert_eq!(err.code, "ADMIN_REQUIRED");

        // Unlocked add manual batch succeeds
        let new_bid = inventory_add_manual_batch_svc(
            &mut conn,
            InventoryAddManualBatchInput {
                product_id: "p1".into(),
                quantity: 5,
                expiry_date: None,
                unit_cost_cents: Some(1500),
                note: "Stock encontrado".into(),
            },
            true,
        )
        .unwrap();
        assert!(!new_bid.is_empty());

        let total_stock: i64 = conn
            .query_row(
                "SELECT SUM(quantity) FROM batch WHERE product_id = 'p1'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(total_stock, 17);

        // Set min stock works without admin and rejects negative
        assert_eq!(
            inventory_set_min_stock_svc(
                &conn,
                InventorySetMinStockInput {
                    product_id: "p1".into(),
                    min_stock: -1,
                },
            )
            .unwrap_err()
            .code,
            "INVALID_QUANTITY"
        );
        inventory_set_min_stock_svc(
            &conn,
            InventorySetMinStockInput {
                product_id: "p1".into(),
                min_stock: 8,
            },
        )
        .unwrap();
        let ms: i64 = conn
            .query_row("SELECT min_stock FROM product WHERE id = 'p1'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(ms, 8);
    }

    #[test]
    fn movement_list_filters_and_hides_cost_when_locked() {
        let db = Db::open_in_memory().unwrap();
        let mut conn = db.0.lock().unwrap();
        insert_product(&conn, "p1", "Galletitas", Some("7795"), false, 0);
        insert_batch(&conn, "b1", "p1", 10, 100_000, None);
        let today = db::today_local_iso(&conn).unwrap();

        inventory_batch_action_svc(
            &mut conn,
            InventoryBatchActionInput {
                batch_id: "b1".into(),
                kind: "WASTE_DAMAGED".into(),
                quantity: Some(2),
                new_quantity: None,
                note: Some("Caja rota".into()),
            },
            false,
        )
        .unwrap();
        inventory_batch_action_svc(
            &mut conn,
            InventoryBatchActionInput {
                batch_id: "b1".into(),
                kind: "MANUAL_ADJUSTMENT".into(),
                quantity: None,
                new_quantity: Some(11),
                note: Some("Ajuste positivo".into()),
            },
            true,
        )
        .unwrap();

        let locked = inventory_movement_list_svc(
            &conn,
            StockMovementFilter {
                reason: Some("WASTE".into()),
                date_from: Some(today.clone()),
                date_to: Some(today.clone()),
                ..Default::default()
            },
            false,
        )
        .unwrap();
        assert_eq!(locked.total_count, 1);
        assert_eq!(locked.items[0].reason, "WASTE_DAMAGED");
        assert_eq!(locked.items[0].quantity_delta, -2);
        assert_eq!(locked.items[0].cost_impact_cents, None);

        let unlocked = inventory_movement_list_svc(
            &conn,
            StockMovementFilter {
                reason: Some("ADJUSTMENTS".into()),
                query: Some("positivo".into()),
                date_from: Some(today.clone()),
                date_to: Some(today),
                ..Default::default()
            },
            true,
        )
        .unwrap();
        assert_eq!(unlocked.total_count, 1);
        assert_eq!(unlocked.items[0].quantity_delta, 3);
        assert_eq!(unlocked.items[0].cost_impact_cents, Some(300));
    }

    #[test]
    fn stock_list_searches_by_barcode_and_sorts_expiry() {
        let db = Db::open_in_memory().unwrap();
        let conn = db.0.lock().unwrap();
        insert_product(&conn, "p1", "Alfa", Some("007790001"), true, 0);
        insert_product(&conn, "p2", "Beta", Some("7790002"), true, 0);
        insert_batch(&conn, "b1", "p1", 5, 10_000, Some("2028-05-01"));
        insert_batch(&conn, "b2", "p2", 3, 10_000, Some("2027-02-01"));
        let paths = AppPaths::from_app_data_dir(PathBuf::from("."));

        let res = inventory_stock_list_svc(
            &conn,
            &paths,
            InventoryStockListFilter {
                sort: Some("EXPIRY_ASC".into()),
                ..Default::default()
            },
            false,
        )
        .unwrap();
        assert_eq!(res.items.len(), 2);
        assert_eq!(res.items[0].name, "Beta");
        assert_eq!(res.items[0].batches[0].unit_cost_cents, None);

        let by_bc = inventory_stock_list_svc(
            &conn,
            &paths,
            InventoryStockListFilter {
                query: Some("7790001".into()),
                ..Default::default()
            },
            true,
        )
        .unwrap();
        assert_eq!(by_bc.items.len(), 1);
        assert_eq!(by_bc.items[0].name, "Alfa");
        assert_eq!(by_bc.items[0].batches[0].unit_cost_cents, Some(10));
    }
}
