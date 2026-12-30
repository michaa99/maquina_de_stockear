use std::collections::HashSet;

use rusqlite::{Connection, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::db::{self, AppPaths, Db};
use crate::error::{AppError, AppResult};
use crate::util;

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PurchaseListFilter {
    pub date_from: Option<String>,
    pub date_to: Option<String>,
    pub supplier_id: Option<String>,
    pub document_number_query: Option<String>,
    pub product_query: Option<String>,
    pub status: Option<String>,
    pub page: Option<u32>,
    pub page_size: Option<u32>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PurchaseSummaryDto {
    pub id: String,
    pub supplier_id: String,
    pub supplier_name: String,
    pub supplier_is_system: bool,
    pub document_number: Option<String>,
    pub purchase_date: String,
    pub total_cents: i64,
    pub status: String,
    pub items_count: usize,
    pub created_at: String,
    pub cancelled_at: Option<String>,
    pub cancel_reason: Option<String>,
    pub has_cost_increase: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PurchaseListResultDto {
    pub items: Vec<PurchaseSummaryDto>,
    pub total_count: usize,
    pub completed_total_cents: i64,
    pub page: u32,
    pub page_size: u32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PurchaseDetailItemDto {
    pub id: String,
    pub product_id: String,
    pub product_name: String,
    pub product_barcode: Option<String>,
    pub presentation_id: String,
    pub presentation_name: String,
    pub presentation_barcode: Option<String>,
    pub units_per_pack: i64,
    pub unit_symbol: String,
    pub unit_scale: i64,
    pub image_preview_path: Option<String>,
    pub pack_count: i64,
    pub quantity: i64,
    pub pack_cost_cents: i64,
    pub discount_bps: i64,
    pub iva_bps: i64,
    pub line_total_cents: i64,
    pub unit_cost_mcents: i64,
    pub prev_unit_cost_mcents: Option<i64>,
    pub cost_increase_pct: Option<i64>,
    pub expiry_date: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PurchasePriceChangeDto {
    pub id: String,
    pub product_id: String,
    pub product_name: String,
    pub presentation_id: String,
    pub presentation_name: String,
    pub units_per_pack: i64,
    pub prev_price_cents: i64,
    pub new_price_cents: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PurchaseDetailDto {
    pub id: String,
    pub supplier_id: String,
    pub supplier_name: String,
    pub supplier_is_system: bool,
    pub document_number: Option<String>,
    pub purchase_date: String,
    pub total_cents: i64,
    pub status: String,
    pub notes: Option<String>,
    pub created_at: String,
    pub cancelled_at: Option<String>,
    pub cancel_reason: Option<String>,
    pub cost_alert_pct: f64,
    pub items: Vec<PurchaseDetailItemDto>,
    pub price_changes: Vec<PurchasePriceChangeDto>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BlockingBatchDto {
    pub batch_id: String,
    pub product_id: String,
    pub product_name: String,
    pub unit_symbol: String,
    pub unit_scale: i64,
    pub expiry_date: Option<String>,
    pub original_quantity: i64,
    pub current_quantity: i64,
    pub non_purchase_movements_count: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PurchaseCancelCheckDto {
    pub purchase_id: String,
    pub supplier_name: String,
    pub document_number: Option<String>,
    pub purchase_date: String,
    pub total_cents: i64,
    pub status: String,
    pub can_cancel: bool,
    pub status_reason: Option<String>,
    pub affected_products: Vec<String>,
    pub blocking_batches: Vec<BlockingBatchDto>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RevertedCostDto {
    pub product_id: String,
    pub product_name: String,
    pub unit_symbol: String,
    pub unit_scale: i64,
    pub from_unit_cost_mcents: i64,
    pub to_unit_cost_mcents: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RevertedSalePriceDto {
    pub product_id: String,
    pub product_name: String,
    pub presentation_id: String,
    pub presentation_name: String,
    pub from_price_cents: i64,
    pub to_price_cents: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CancelReviewItemDto {
    pub product_id: String,
    pub product_name: String,
    pub unit_symbol: String,
    pub unit_scale: i64,
    pub from_unit_cost_mcents: i64,
    pub to_unit_cost_mcents: Option<i64>,
    pub current_base_sale_price_cents: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CancelPurchaseResultDto {
    pub purchase: PurchaseDetailDto,
    pub reverted_costs: Vec<RevertedCostDto>,
    pub reverted_sale_prices: Vec<RevertedSalePriceDto>,
    pub review: Vec<CancelReviewItemDto>,
}

struct RawPurchaseMatchItem {
    product_name: String,
    product_barcode: Option<String>,
    presentation_barcode: Option<String>,
    line_total_cents: i64,
    quantity: i64,
    prev_unit_cost_mcents: Option<i64>,
}

fn purchase_matches_product_query(
    conn: &Connection,
    purchase_id: &str,
    raw_query: &str,
    cost_alert_pct: f64,
) -> AppResult<(usize, bool, bool)> {
    let q_trimmed = raw_query.trim();
    let q_lower = q_trimmed.to_lowercase();
    let q_norm = util::normalize_barcode(q_trimmed);

    let mut stmt = conn
        .prepare(
            "SELECT pr.name, pr.barcode, pp.barcode, pi.line_total_cents, pi.quantity, pi.prev_unit_cost_mcents
             FROM purchase_item pi
             JOIN product pr ON pr.id = pi.product_id
             JOIN product_presentation pp ON pp.id = pi.presentation_id
             WHERE pi.purchase_id = ?1",
        )
        .map_err(|e| AppError::db("Error al consultar ítems de compra", e))?;

    let rows = stmt
        .query_map([purchase_id], |r| {
            Ok(RawPurchaseMatchItem {
                product_name: r.get(0)?,
                product_barcode: r.get(1)?,
                presentation_barcode: r.get(2)?,
                line_total_cents: r.get(3)?,
                quantity: r.get(4)?,
                prev_unit_cost_mcents: r.get(5)?,
            })
        })
        .map_err(|e| AppError::db("Error al leer ítems de compra", e))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| AppError::db("Error al mapear ítems de compra", e))?;

    let count = rows.len();
    let mut has_cost_increase = false;
    let mut matched = q_trimmed.is_empty();

    for row in &rows {
        if let Some(prev_mcents) = row.prev_unit_cost_mcents {
            let new_mcents = util::compute_unit_cost_mcents(row.line_total_cents, row.quantity);
            if let Some(pct) = util::compute_cost_increase_pct(prev_mcents, new_mcents) {
                if pct + 1e-9 >= cost_alert_pct {
                    has_cost_increase = true;
                }
            }
        }

        if !matched {
            if row.product_name.to_lowercase().contains(&q_lower) {
                matched = true;
                continue;
            }
            for bc_opt in [&row.product_barcode, &row.presentation_barcode] {
                if let Some(bc) = bc_opt {
                    let bc_trim = bc.trim();
                    let bc_norm = util::normalize_barcode(bc_trim);
                    if bc_trim.eq_ignore_ascii_case(q_trimmed)
                        || bc_trim.contains(q_trimmed)
                        || (!q_norm.is_empty() && bc_norm == q_norm)
                    {
                        matched = true;
                        break;
                    }
                }
            }
            // Also check any other active/archived presentation barcode of this product
            if !matched {
                let extra_bc_match: bool = conn
                    .query_row(
                        "SELECT EXISTS(
                            SELECT 1
                            FROM product_presentation pp2
                            JOIN purchase_item pi2 ON pi2.product_id = pp2.product_id
                            WHERE pi2.purchase_id = ?1
                              AND pp2.barcode IS NOT NULL
                              AND (
                                  pp2.barcode = ?2
                                  OR (?3 <> '' AND ltrim(pp2.barcode, '0') = ?3)
                              )
                         )",
                        (purchase_id, q_trimmed, &q_norm),
                        |r| r.get(0),
                    )
                    .unwrap_or(false);
                if extra_bc_match {
                    matched = true;
                }
            }
        }
    }

    Ok((count, has_cost_increase, matched))
}

pub fn list_purchases_svc(
    conn: &Connection,
    filter: PurchaseListFilter,
) -> AppResult<PurchaseListResultDto> {
    let date_from = filter
        .date_from
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    if let Some(ref d) = date_from {
        util::validate_iso_date_format(d)?;
    }

    let date_to = filter
        .date_to
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    if let Some(ref d) = date_to {
        util::validate_iso_date_format(d)?;
    }

    let supplier_id = filter
        .supplier_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    let status_filter = match filter.status.as_deref().map(str::trim) {
        Some("COMPLETED") => Some("COMPLETED"),
        Some("CANCELLED") => Some("CANCELLED"),
        _ => None,
    };

    let doc_query_norm = filter
        .document_number_query
        .as_deref()
        .map(|s| s.split_whitespace().collect::<Vec<_>>().join("").to_lowercase())
        .filter(|s| !s.is_empty());

    let prod_query = filter
        .product_query
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("");

    let page = filter.page.unwrap_or(1).max(1);
    let page_size = filter.page_size.unwrap_or(50).clamp(1, 100);
    let cost_alert_pct = util::get_cost_alert_pct(conn);

    let mut stmt = conn
        .prepare(
            "SELECT p.id, p.supplier_id, s.name, s.is_system, p.document_number,
                    p.purchase_date, p.total_cents, p.status, p.created_at,
                    p.cancelled_at, p.cancel_reason
             FROM purchase p
             JOIN supplier s ON s.id = p.supplier_id
             WHERE (?1 IS NULL OR p.purchase_date >= ?1)
               AND (?2 IS NULL OR p.purchase_date <= ?2)
               AND (?3 IS NULL OR p.supplier_id = ?3)
               AND (?4 IS NULL OR p.status = ?4)
             ORDER BY p.purchase_date DESC, p.created_at DESC",
        )
        .map_err(|e| AppError::db("Error al consultar historial de compras", e))?;

    let raw_rows = stmt
        .query_map(
            (&date_from, &date_to, &supplier_id, &status_filter),
            |r| {
                let sys_int: i64 = r.get(3)?;
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    sys_int == 1,
                    r.get::<_, Option<String>>(4)?,
                    r.get::<_, String>(5)?,
                    r.get::<_, i64>(6)?,
                    r.get::<_, String>(7)?,
                    r.get::<_, String>(8)?,
                    r.get::<_, Option<String>>(9)?,
                    r.get::<_, Option<String>>(10)?,
                ))
            },
        )
        .map_err(|e| AppError::db("Error al leer compras", e))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| AppError::db("Error al mapear compras", e))?;

    let mut filtered_all: Vec<PurchaseSummaryDto> = Vec::new();
    let mut completed_total_cents: i64 = 0;

    for row in raw_rows {
        if let Some(ref doc_q) = doc_query_norm {
            let candidate = row
                .4
                .as_deref()
                .map(|s| s.split_whitespace().collect::<Vec<_>>().join("").to_lowercase())
                .unwrap_or_default();
            if !candidate.contains(doc_q) {
                continue;
            }
        }

        let (items_count, has_cost_increase, prod_ok) =
            purchase_matches_product_query(conn, &row.0, prod_query, cost_alert_pct)?;
        if !prod_ok {
            continue;
        }

        if row.7 == "COMPLETED" {
            completed_total_cents += row.6;
        }

        filtered_all.push(PurchaseSummaryDto {
            id: row.0,
            supplier_id: row.1,
            supplier_name: row.2,
            supplier_is_system: row.3,
            document_number: row.4,
            purchase_date: row.5,
            total_cents: row.6,
            status: row.7,
            items_count,
            created_at: row.8,
            cancelled_at: row.9,
            cancel_reason: row.10,
            has_cost_increase,
        });
    }

    let total_count = filtered_all.len();
    let start = ((page - 1) as usize).saturating_mul(page_size as usize);
    let items = if start >= total_count {
        Vec::new()
    } else {
        let end = (start + page_size as usize).min(total_count);
        filtered_all[start..end].to_vec()
    };

    Ok(PurchaseListResultDto {
        items,
        total_count,
        completed_total_cents,
        page,
        page_size,
    })
}

pub fn get_purchase_svc(
    conn: &Connection,
    app_paths: &AppPaths,
    purchase_id: &str,
) -> AppResult<PurchaseDetailDto> {
    let header = conn
        .query_row(
            "SELECT p.id, p.supplier_id, s.name, s.is_system, p.document_number,
                    p.purchase_date, p.total_cents, p.status, p.notes,
                    p.created_at, p.cancelled_at, p.cancel_reason
             FROM purchase p
             JOIN supplier s ON s.id = p.supplier_id
             WHERE p.id = ?1",
            [purchase_id],
            |r| {
                let sys_int: i64 = r.get(3)?;
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    sys_int == 1,
                    r.get::<_, Option<String>>(4)?,
                    r.get::<_, String>(5)?,
                    r.get::<_, i64>(6)?,
                    r.get::<_, String>(7)?,
                    r.get::<_, Option<String>>(8)?,
                    r.get::<_, String>(9)?,
                    r.get::<_, Option<String>>(10)?,
                    r.get::<_, Option<String>>(11)?,
                ))
            },
        )
        .optional()
        .map_err(|e| AppError::db("Error al consultar compra", e))?
        .ok_or_else(|| AppError::validation("La compra indicada no existe."))?;

    let cost_alert_pct = util::get_cost_alert_pct(conn);

    let mut stmt = conn
        .prepare(
            "SELECT pi.id,
                    pi.product_id,
                    pr.name,
                    pr.barcode,
                    pi.presentation_id,
                    pp.name,
                    pp.barcode,
                    pp.units_per_pack,
                    u.symbol,
                    u.scale,
                    pr.image_path,
                    pi.pack_count,
                    pi.quantity,
                    pi.line_total_cents,
                    pi.prev_unit_cost_mcents,
                    pi.expiry_date,
                    b.unit_cost_mcents,
                    pi.discount_bps,
                    pi.iva_bps
             FROM purchase_item pi
             JOIN product pr ON pr.id = pi.product_id
             JOIN product_presentation pp ON pp.id = pi.presentation_id
             JOIN unit u ON u.id = pr.unit_id
             LEFT JOIN batch b ON b.purchase_item_id = pi.id
             WHERE pi.purchase_id = ?1
             ORDER BY pr.name ASC, pp.units_per_pack ASC, pi.expiry_date ASC",
        )
        .map_err(|e| AppError::db("Error al consultar líneas de compra", e))?;

    let items = stmt
        .query_map([purchase_id], |r| {
            let line_total_cents: i64 = r.get(13)?;
            let quantity: i64 = r.get(12)?;
            let pack_count: i64 = r.get(11)?;
            let unit_scale: i64 = r.get(9)?;
            let prev_mcents: Option<i64> = r.get(14)?;
            let batch_mcents: Option<i64> = r.get(16)?;
            let unit_cost_mcents =
                batch_mcents.unwrap_or_else(|| util::compute_unit_cost_mcents(line_total_cents, quantity));
            let pack_cost_cents = if unit_scale > 1 {
                util::unit_cost_mcents_to_sale_unit_cents(unit_cost_mcents, unit_scale)
            } else if pack_count > 0 {
                (line_total_cents + pack_count / 2) / pack_count
            } else {
                0
            };

            let cost_increase_pct = prev_mcents.and_then(|prev| {
                util::compute_cost_increase_pct(prev, unit_cost_mcents).and_then(|pct| {
                    if pct + 1e-9 >= cost_alert_pct {
                        Some((pct.round() as i64).max(1))
                    } else {
                        None
                    }
                })
            });

            let rel_img: Option<String> = r.get(10)?;
            Ok(PurchaseDetailItemDto {
                id: r.get(0)?,
                product_id: r.get(1)?,
                product_name: r.get(2)?,
                product_barcode: r.get(3)?,
                presentation_id: r.get(4)?,
                presentation_name: r.get(5)?,
                presentation_barcode: r.get(6)?,
                units_per_pack: r.get(7)?,
                unit_symbol: r.get(8)?,
                unit_scale,
                image_preview_path: app_paths.resolve_product_image(rel_img.as_deref()),
                pack_count,
                quantity,
                pack_cost_cents,
                discount_bps: r.get(17)?,
                iva_bps: r.get(18)?,
                line_total_cents,
                unit_cost_mcents,
                prev_unit_cost_mcents: prev_mcents,
                cost_increase_pct,
                expiry_date: r.get(15)?,
            })
        })
        .map_err(|e| AppError::db("Error al leer líneas de compra", e))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| AppError::db("Error al mapear líneas de compra", e))?;

    let mut pc_stmt = conn
        .prepare(
            "SELECT ppc.id,
                    pp.product_id,
                    pr.name,
                    ppc.presentation_id,
                    pp.name,
                    pp.units_per_pack,
                    ppc.prev_price_cents,
                    ppc.new_price_cents
             FROM purchase_price_change ppc
             JOIN product_presentation pp ON pp.id = ppc.presentation_id
             JOIN product pr ON pr.id = pp.product_id
             WHERE ppc.purchase_id = ?1
             ORDER BY pr.name ASC, pp.is_base DESC, pp.units_per_pack ASC, pp.name ASC",
        )
        .map_err(|e| AppError::db("Error al consultar cambios de precio de la compra", e))?;

    let price_changes = pc_stmt
        .query_map([purchase_id], |r| {
            Ok(PurchasePriceChangeDto {
                id: r.get(0)?,
                product_id: r.get(1)?,
                product_name: r.get(2)?,
                presentation_id: r.get(3)?,
                presentation_name: r.get(4)?,
                units_per_pack: r.get(5)?,
                prev_price_cents: r.get(6)?,
                new_price_cents: r.get(7)?,
            })
        })
        .map_err(|e| AppError::db("Error al leer cambios de precio de la compra", e))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| AppError::db("Error al mapear cambios de precio de la compra", e))?;

    Ok(PurchaseDetailDto {
        id: header.0,
        supplier_id: header.1,
        supplier_name: header.2,
        supplier_is_system: header.3,
        document_number: header.4,
        purchase_date: header.5,
        total_cents: header.6,
        status: header.7,
        notes: header.8,
        created_at: header.9,
        cancelled_at: header.10,
        cancel_reason: header.11,
        cost_alert_pct,
        items,
        price_changes,
    })
}

fn find_blocking_batches(conn: &Connection, purchase_id: &str) -> AppResult<Vec<BlockingBatchDto>> {
    let mut stmt = conn
        .prepare(
            "SELECT b.id,
                    b.product_id,
                    pr.name,
                    u.symbol,
                    u.scale,
                    b.expiry_date,
                    pi.quantity AS original_quantity,
                    b.quantity AS current_quantity,
                    (
                        SELECT COUNT(*)
                        FROM stock_movement sm
                        WHERE sm.batch_id = b.id
                          AND sm.reason <> 'PURCHASE'
                    ) AS non_purchase_cnt
             FROM batch b
             JOIN purchase_item pi ON pi.id = b.purchase_item_id
             JOIN product pr ON pr.id = b.product_id
             JOIN unit u ON u.id = pr.unit_id
             WHERE pi.purchase_id = ?1
             ORDER BY pr.name ASC, b.expiry_date ASC",
        )
        .map_err(|e| AppError::db("Error al verificar lotes de compra", e))?;

    let rows = stmt
        .query_map([purchase_id], |r| {
            Ok(BlockingBatchDto {
                batch_id: r.get(0)?,
                product_id: r.get(1)?,
                product_name: r.get(2)?,
                unit_symbol: r.get(3)?,
                unit_scale: r.get(4)?,
                expiry_date: r.get(5)?,
                original_quantity: r.get(6)?,
                current_quantity: r.get(7)?,
                non_purchase_movements_count: r.get(8)?,
            })
        })
        .map_err(|e| AppError::db("Error al leer lotes de compra", e))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| AppError::db("Error al mapear lotes de compra", e))?;

    Ok(rows
        .into_iter()
        .filter(|b| b.non_purchase_movements_count > 0 || b.current_quantity != b.original_quantity)
        .collect())
}

pub fn check_cancel_purchase_svc(
    conn: &Connection,
    purchase_id: &str,
) -> AppResult<PurchaseCancelCheckDto> {
    let header = conn
        .query_row(
            "SELECT s.name, p.document_number, p.purchase_date, p.total_cents, p.status
             FROM purchase p
             JOIN supplier s ON s.id = p.supplier_id
             WHERE p.id = ?1",
            [purchase_id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, Option<String>>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, i64>(3)?,
                    r.get::<_, String>(4)?,
                ))
            },
        )
        .optional()
        .map_err(|e| AppError::db("Error al consultar compra para anular", e))?
        .ok_or_else(|| AppError::validation("La compra indicada no existe."))?;

    let mut prod_stmt = conn
        .prepare(
            "SELECT DISTINCT pr.name
             FROM purchase_item pi
             JOIN product pr ON pr.id = pi.product_id
             WHERE pi.purchase_id = ?1
             ORDER BY pr.name ASC",
        )
        .map_err(|e| AppError::db("Error al listar productos afectados", e))?;
    let affected_products = prod_stmt
        .query_map([purchase_id], |r| r.get::<_, String>(0))
        .map_err(|e| AppError::db("Error al leer productos afectados", e))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| AppError::db("Error al mapear productos afectados", e))?;

    if header.4 != "COMPLETED" {
        return Ok(PurchaseCancelCheckDto {
            purchase_id: purchase_id.to_string(),
            supplier_name: header.0,
            document_number: header.1,
            purchase_date: header.2,
            total_cents: header.3,
            status: header.4,
            can_cancel: false,
            status_reason: Some("Esta compra ya fue anulada previamente.".to_string()),
            affected_products,
            blocking_batches: Vec::new(),
        });
    }

    let blocking_batches = find_blocking_batches(conn, purchase_id)?;
    let can_cancel = blocking_batches.is_empty();
    let status_reason = if can_cancel {
        None
    } else {
        Some(
            "Uno o más lotes de esta compra ya registraron salidas o ajustes y no se pueden revertir automáticamente. Si necesitás corregir la diferencia, usá un ajuste manual cuando esté disponible."
                .to_string(),
        )
    };

    Ok(PurchaseCancelCheckDto {
        purchase_id: purchase_id.to_string(),
        supplier_name: header.0,
        document_number: header.1,
        purchase_date: header.2,
        total_cents: header.3,
        status: header.4,
        can_cancel,
        status_reason,
        affected_products,
        blocking_batches,
    })
}

pub fn cancel_purchase_svc(
    conn: &mut Connection,
    app_paths: &AppPaths,
    purchase_id: &str,
    raw_reason: &str,
) -> AppResult<CancelPurchaseResultDto> {
    let clean_reason = raw_reason
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let reason_len = clean_reason.chars().count();
    if !(3..=200).contains(&reason_len) {
        return Err(AppError::validation(
            "El motivo de anulación es obligatorio y debe tener entre 3 y 200 caracteres.",
        ));
    }

    let now = db::now_utc_iso(conn).map_err(|e| AppError::db("Error al obtener fecha UTC", e))?;
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|e| AppError::db("Error al iniciar transacción de anulación", e))?;

    let status: Option<String> = tx
        .query_row(
            "SELECT status FROM purchase WHERE id = ?1",
            [purchase_id],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| AppError::db("Error al consultar estado de compra", e))?;

    match status.as_deref() {
        None => return Err(AppError::validation("La compra indicada no existe.")),
        Some("COMPLETED") => {}
        Some(_) => {
            return Err(AppError::purchase_not_cancellable(
                "Esta compra ya fue anulada previamente.",
                serde_json::json!([]),
            ));
        }
    }

    let blocking_batches = find_blocking_batches(&tx, purchase_id)?;
    if !blocking_batches.is_empty() {
        let names = blocking_batches
            .iter()
            .map(|b| b.product_name.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        let blocking_json =
            serde_json::to_value(&blocking_batches).unwrap_or_else(|_| serde_json::json!([]));
        return Err(AppError::purchase_not_cancellable(
            format!(
                "No se puede anular la compra porque ya hubo movimientos posteriores en: {names}. Corregí la diferencia con un ajuste manual."
            ),
            blocking_json,
        ));
    }

    let batches_to_revert: Vec<(String, String, i64)> = {
        let mut stmt = tx
            .prepare(
                "SELECT b.id, b.product_id, b.quantity
                 FROM batch b
                 JOIN purchase_item pi ON pi.id = b.purchase_item_id
                 WHERE pi.purchase_id = ?1",
            )
            .map_err(|e| AppError::db("Error al listar lotes a revertir", e))?;
        let rows = stmt
            .query_map([purchase_id], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)?,
                ))
            })
            .map_err(|e| AppError::db("Error al leer lotes a revertir", e))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| AppError::db("Error al mapear lotes a revertir", e))?;
        rows
    };

    for (batch_id, product_id, qty) in batches_to_revert {
        if qty > 0 {
            tx.execute(
                "INSERT INTO stock_movement (
                    id, product_id, batch_id, quantity_delta, reason,
                    scanner_id, reference_type, reference_id, note, created_at
                 ) VALUES (?1, ?2, ?3, ?4, 'PURCHASE_CANCEL', NULL, 'PURCHASE', ?5, ?6, ?7)",
                (
                    db::new_id(),
                    &product_id,
                    &batch_id,
                    -qty,
                    purchase_id,
                    &clean_reason,
                    &now,
                ),
            )
            .map_err(|e| AppError::db("Error al registrar movimiento de anulación", e))?;

            tx.execute("UPDATE batch SET quantity = 0 WHERE id = ?1", [&batch_id])
                .map_err(|e| AppError::db("Error al dejar lote en cero", e))?;
        }
    }

    tx.execute(
        "UPDATE purchase
         SET status = 'CANCELLED',
             cancelled_at = ?1,
             cancel_reason = ?2
         WHERE id = ?3",
        (&now, &clean_reason, purchase_id),
    )
    .map_err(|e| AppError::db("Error al marcar compra como anulada", e))?;

    // 4a. Append-only cost reversion for every product in this purchase.
    let touched_products: Vec<(String, String, String, i64)> = {
        let mut stmt = tx
            .prepare(
                "SELECT DISTINCT pi.product_id, pr.name, u.symbol, u.scale
                 FROM purchase_item pi
                 JOIN product pr ON pr.id = pi.product_id
                 JOIN unit u ON u.id = pr.unit_id
                 WHERE pi.purchase_id = ?1
                 ORDER BY pr.name ASC",
            )
            .map_err(|e| AppError::db("Error al listar productos para revertir costos", e))?;
        let rows = stmt
            .query_map([purchase_id], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, i64>(3)?,
                ))
            })
            .map_err(|e| AppError::db("Error al leer productos para revertir costos", e))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| AppError::db("Error al mapear productos para revertir costos", e))?;
        rows
    };

    let mut reverted_costs: Vec<RevertedCostDto> = Vec::new();
    for (prod_id, prod_name, unit_symbol, unit_scale) in touched_products {
        let current_pp: Option<(String, i64, Option<String>)> = tx
            .query_row(
                "SELECT id, unit_cost_mcents, purchase_id
                 FROM purchase_price
                 WHERE product_id = ?1 AND end_date IS NULL",
                [&prod_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
            .map_err(|e| AppError::db("Error al consultar costo vigente en anulación", e))?;

        let Some((cur_pp_id, cur_mcents, cur_pur_id)) = current_pp else {
            continue;
        };
        if cur_pur_id.as_deref() != Some(purchase_id) {
            continue;
        }

        tx.execute(
            "UPDATE purchase_price SET end_date = ?1 WHERE id = ?2",
            (&now, &cur_pp_id),
        )
        .map_err(|e| AppError::db("Error al cerrar costo vigente al anular", e))?;

        let prev_pp: Option<(i64, Option<String>)> = tx
            .query_row(
                "SELECT pp.unit_cost_mcents, pp.purchase_id
                 FROM purchase_price pp
                 LEFT JOIN purchase pur ON pur.id = pp.purchase_id
                 WHERE pp.product_id = ?1
                   AND (
                       pp.purchase_id IS NULL
                       OR (pp.purchase_id <> ?2 AND pur.status = 'COMPLETED')
                   )
                 ORDER BY pp.start_date DESC, pp.rowid DESC
                 LIMIT 1",
                (&prod_id, purchase_id),
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(|e| AppError::db("Error al buscar costo anterior en anulación", e))?;

        let to_unit_cost_mcents = if let Some((prev_mcents, prev_pur_id)) = prev_pp {
            tx.execute(
                "INSERT INTO purchase_price (
                    id, product_id, purchase_id, unit_cost_mcents, start_date, end_date
                 ) VALUES (?1, ?2, ?3, ?4, ?5, NULL)",
                (db::new_id(), &prod_id, &prev_pur_id, prev_mcents, &now),
            )
            .map_err(|e| AppError::db("Error al restaurar costo anterior", e))?;
            Some(prev_mcents)
        } else {
            None
        };

        reverted_costs.push(RevertedCostDto {
            product_id: prod_id,
            product_name: prod_name,
            unit_symbol,
            unit_scale,
            from_unit_cost_mcents: cur_mcents,
            to_unit_cost_mcents,
        });
    }

    // 4b. Append-only sale_price reversion for every presentation touched by this purchase.
    let touched_presentations: Vec<(String, String, String, String)> = {
        let mut stmt = tx
            .prepare(
                "SELECT DISTINCT pp.id, pp.product_id, pr.name, pp.name
                 FROM product_presentation pp
                 JOIN product pr ON pr.id = pp.product_id
                 WHERE pp.id IN (
                     SELECT presentation_id FROM purchase_item WHERE purchase_id = ?1
                     UNION
                     SELECT presentation_id FROM sale_price WHERE purchase_id = ?1
                 )
                 ORDER BY pr.name ASC, pp.is_base DESC, pp.name ASC",
            )
            .map_err(|e| AppError::db("Error al listar presentaciones para revertir precios", e))?;
        let rows = stmt
            .query_map([purchase_id], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                ))
            })
            .map_err(|e| AppError::db("Error al leer presentaciones para revertir precios", e))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| AppError::db("Error al mapear presentaciones para revertir precios", e))?;
        rows
    };

    let mut reverted_sale_prices: Vec<RevertedSalePriceDto> = Vec::new();
    let mut reverted_sale_price_products: HashSet<String> = HashSet::new();

    for (pres_id, prod_id, prod_name, pres_name) in touched_presentations {
        let current_sp: Option<(String, i64, Option<String>)> = tx
            .query_row(
                "SELECT id, price_cents, purchase_id
                 FROM sale_price
                 WHERE presentation_id = ?1 AND end_date IS NULL",
                [&pres_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
            .map_err(|e| AppError::db("Error al consultar precio vigente en anulación", e))?;

        let Some((cur_sp_id, cur_price_cents, cur_pur_id)) = current_sp else {
            continue;
        };
        if cur_pur_id.as_deref() != Some(purchase_id) {
            continue;
        }

        tx.execute(
            "UPDATE sale_price SET end_date = ?1 WHERE id = ?2",
            (&now, &cur_sp_id),
        )
        .map_err(|e| AppError::db("Error al cerrar precio de venta vigente al anular", e))?;

        let prev_sp: Option<(i64, String, Option<String>, Option<String>)> = tx
            .query_row(
                "SELECT sp.price_cents, sp.source, sp.purchase_id, sp.adjustment_id
                 FROM sale_price sp
                 LEFT JOIN purchase pur ON pur.id = sp.purchase_id
                 WHERE sp.presentation_id = ?1
                   AND (
                       sp.purchase_id IS NULL
                       OR (sp.purchase_id <> ?2 AND pur.status = 'COMPLETED')
                   )
                 ORDER BY sp.start_date DESC, sp.rowid DESC
                 LIMIT 1",
                (&pres_id, purchase_id),
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()
            .map_err(|e| AppError::db("Error al buscar precio de venta anterior", e))?;

        let to_price_cents = if let Some((prev_cents, prev_source, prev_pur_id, prev_adj_id)) = prev_sp {
            tx.execute(
                "INSERT INTO sale_price (
                    id, presentation_id, source, purchase_id, adjustment_id, price_cents, start_date, end_date
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, NULL)",
                (db::new_id(), &pres_id, &prev_source, &prev_pur_id, &prev_adj_id, prev_cents, &now),
            )
            .map_err(|e| AppError::db("Error al restaurar precio de venta anterior", e))?;
            Some(prev_cents)
        } else {
            None
        };

        reverted_sale_price_products.insert(prod_id.clone());
        reverted_sale_prices.push(RevertedSalePriceDto {
            product_id: prod_id,
            product_name: prod_name,
            presentation_id: pres_id,
            presentation_name: pres_name,
            from_price_cents: cur_price_cents,
            to_price_cents,
        });
    }

    // 4c. Flag products whose cost reverted to another value while sale price remained untouched.
    let mut review: Vec<CancelReviewItemDto> = Vec::new();
    for rc in &reverted_costs {
        if rc.to_unit_cost_mcents.is_some()
            && !reverted_sale_price_products.contains(&rc.product_id)
        {
            let cur_base_sale: Option<i64> = tx
                .query_row(
                    "SELECT sp.price_cents
                     FROM product_presentation pp
                     JOIN sale_price sp ON sp.presentation_id = pp.id AND sp.end_date IS NULL
                     WHERE pp.product_id = ?1 AND pp.is_base = 1 AND pp.is_deleted = 0",
                    [&rc.product_id],
                    |r| r.get(0),
                )
                .optional()
                .map_err(|e| AppError::db("Error al consultar precio base actual", e))?;

            review.push(CancelReviewItemDto {
                product_id: rc.product_id.clone(),
                product_name: rc.product_name.clone(),
                unit_symbol: rc.unit_symbol.clone(),
                unit_scale: rc.unit_scale,
                from_unit_cost_mcents: rc.from_unit_cost_mcents,
                to_unit_cost_mcents: rc.to_unit_cost_mcents,
                current_base_sale_price_cents: cur_base_sale,
            });
        }
    }

    tx.commit()
        .map_err(|e| AppError::db("Error al confirmar anulación de compra", e))?;

    let purchase = get_purchase_svc(conn, app_paths, purchase_id)?;
    Ok(CancelPurchaseResultDto {
        purchase,
        reverted_costs,
        reverted_sale_prices,
        review,
    })
}

#[tauri::command]
pub fn purchase_list(
    db: State<'_, Db>,
    filter: PurchaseListFilter,
) -> AppResult<PurchaseListResultDto> {
    let conn = db
        .0
        .lock()
        .map_err(|_| AppError::new("DB_ERROR", "No se pudo bloquear la base de datos."))?;
    list_purchases_svc(&conn, filter)
}

#[tauri::command]
pub fn purchase_get(
    db: State<'_, Db>,
    app_paths: State<'_, AppPaths>,
    purchase_id: String,
) -> AppResult<PurchaseDetailDto> {
    let conn = db
        .0
        .lock()
        .map_err(|_| AppError::new("DB_ERROR", "No se pudo bloquear la base de datos."))?;
    get_purchase_svc(&conn, &app_paths, &purchase_id)
}

#[tauri::command]
pub fn purchase_cancel_check(
    db: State<'_, Db>,
    purchase_id: String,
) -> AppResult<PurchaseCancelCheckDto> {
    let conn = db
        .0
        .lock()
        .map_err(|_| AppError::new("DB_ERROR", "No se pudo bloquear la base de datos."))?;
    check_cancel_purchase_svc(&conn, &purchase_id)
}

#[tauri::command]
pub fn purchase_cancel(
    db: State<'_, Db>,
    app_paths: State<'_, AppPaths>,
    purchase_id: String,
    reason: String,
) -> AppResult<CancelPurchaseResultDto> {
    let mut conn = db
        .0
        .lock()
        .map_err(|_| AppError::new("DB_ERROR", "No se pudo bloquear la base de datos."))?;
    cancel_purchase_svc(&mut conn, &app_paths, &purchase_id, &reason)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::{self, CatalogDb};
    use crate::db::{self, Db};
    use crate::purchases::confirm::{confirm_purchase_svc, find_duplicate_purchases_svc};
    use crate::purchases::draft::{
        add_draft_item_svc, open_draft_svc, update_draft_header_svc, AddDraftItemInput,
        NewProductInput, NewProductPresentationInput, UpdateDraftHeaderInput,
    };
    use crate::suppliers::{create_supplier_svc, list_suppliers_svc, CreateSupplierInput};
    use crate::units;

    fn test_paths(tag: &str) -> (std::path::PathBuf, AppPaths) {
        let root = std::env::temp_dir().join(format!("ms_hist_{tag}_{}", db::new_id()));
        let paths = AppPaths::from_app_data_dir(root.clone());
        (root, paths)
    }

    fn create_sample_purchase(
        conn: &mut Connection,
        paths: &AppPaths,
        supplier_id: &str,
        doc_num: Option<&str>,
        purchase_date: &str,
        barcode: &str,
        prod_name: &str,
        pack_count: i64,
        pack_cost_cents: i64,
        with_box: bool,
    ) -> (String, String, String) {
        let unit = units::find_unit_by_code_svc(conn, "UNIT").unwrap();
        let base_id = db::new_id();
        let box_id = db::new_id();
        let mut presentations = vec![NewProductPresentationInput {
            id: Some(base_id.clone()),
            name: "Unidad".to_string(),
            units_per_pack: 1,
            barcode: None,
            is_base: true,
            sale_price_cents: 150_000,
        }];
        if with_box {
            presentations.push(NewProductPresentationInput {
                id: Some(box_id.clone()),
                name: "Caja x12".to_string(),
                units_per_pack: 12,
                barcode: Some(format!("BOX{barcode}")),
                is_base: false,
                sale_price_cents: 1_600_000,
            });
        }

        let draft = open_draft_svc(conn, paths).unwrap();
        update_draft_header_svc(
            conn,
            paths,
            &draft.id,
            UpdateDraftHeaderInput {
                supplier_id: Some(supplier_id.to_string()),
                document_number: doc_num.map(str::to_string),
                purchase_date: Some(purchase_date.to_string()),
                notes: None,
                default_iva_bps: None,
            },
        )
        .unwrap();

        add_draft_item_svc(
            conn,
            paths,
            &draft.id,
            AddDraftItemInput {
                barcode: barcode.to_string(),
                product_id: None,
                presentation_id: Some(if with_box {
                    box_id.clone()
                } else {
                    base_id.clone()
                }),
                new_product: Some(NewProductInput {
                    name: prod_name.to_string(),
                    brand: None,
                    unit_id: unit.id,
                    is_perishable: false,
                    image_source_path: None,
                    unit_barcode_is_null: false,
                    barcode: None,
                    presentations,
                }),
                new_presentation: None,
                pack_count,
                pack_cost_cents,
                expiry_date: None,
                cost_input_mode: None,
                cost_input_cents: None,
                discount_bps: None,
                iva_bps: None,
            },
        )
        .unwrap();

        let confirmed = confirm_purchase_svc(conn, paths, &draft.id, None).unwrap();
        let prod_id: String = conn
            .query_row(
                "SELECT id FROM product WHERE barcode = ?1",
                [barcode],
                |r| r.get(0),
            )
            .unwrap();
        (confirmed.purchase_id, prod_id, if with_box { box_id } else { base_id })
    }

    #[test]
    fn cancel_purchase_with_intact_stock_reverts_batches_and_excludes_totals_and_duplicates() {
        let db = Db::open_in_memory().unwrap();
        let mut conn = db.0.lock().unwrap();
        let (root, paths) = test_paths("cancel_ok");

        let sup = create_supplier_svc(
            &conn,
            CreateSupplierInput {
                name: "Distribuidora Norte".to_string(),
                phone: None,
                notes: None,
            },
        )
        .unwrap();
        let today = db::today_local_iso(&conn).unwrap();

        let (purchase_id, prod_id, _) = create_sample_purchase(
            &mut conn,
            &paths,
            &sup.id,
            Some("R 0001-00099"),
            &today,
            "779000100001",
            "Gaseosa Cola",
            10,
            100_000,
            false,
        );

        // Short/empty cancel reason must fail
        let short_err = cancel_purchase_svc(&mut conn, &paths, &purchase_id, "no").unwrap_err();
        assert_eq!(short_err.code, "VALIDATION_ERROR");
        let empty_err = cancel_purchase_svc(&mut conn, &paths, &purchase_id, "   ").unwrap_err();
        assert_eq!(empty_err.code, "VALIDATION_ERROR");

        let check = check_cancel_purchase_svc(&conn, &purchase_id).unwrap();
        assert!(check.can_cancel);
        assert!(check.blocking_batches.is_empty());

        let cancel_res =
            cancel_purchase_svc(&mut conn, &paths, &purchase_id, "Cargada al proveedor incorrecto")
                .unwrap();
        let cancelled = cancel_res.purchase;
        assert_eq!(cancelled.status, "CANCELLED");
        assert_eq!(
            cancelled.cancel_reason.as_deref(),
            Some("Cargada al proveedor incorrecto")
        );

        // Stock drops back to 0 and PURCHASE_CANCEL movement exists
        let stock: i64 = conn
            .query_row("SELECT quantity FROM v_stock WHERE product_id = ?1", [&prod_id], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(stock, 0);

        let cancel_movs: i64 = conn
            .query_row(
                "SELECT SUM(quantity_delta) FROM stock_movement WHERE reference_id = ?1 AND reason = 'PURCHASE_CANCEL'",
                [&purchase_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(cancel_movs, -10);

        // Cancelled purchase does not trigger duplicate document warning nor sum into period total
        let dups = find_duplicate_purchases_svc(&conn, &sup.id, "r0001-00099").unwrap();
        assert!(dups.is_empty());

        let list = list_purchases_svc(
            &conn,
            PurchaseListFilter {
                status: Some("ALL".to_string()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(list.total_count, 1);
        assert_eq!(list.completed_total_cents, 0);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn cancel_purchase_blocks_on_sale_or_compensating_adjustment() {
        let db = Db::open_in_memory().unwrap();
        let mut conn = db.0.lock().unwrap();
        let (root, paths) = test_paths("cancel_blocked");

        let sup = create_supplier_svc(
            &conn,
            CreateSupplierInput {
                name: "Mayorista Centro".to_string(),
                phone: None,
                notes: None,
            },
        )
        .unwrap();
        let today = db::today_local_iso(&conn).unwrap();

        // Case 1: Partially sold batch blocks cancellation
        let (p1_id, prod1_id, _) = create_sample_purchase(
            &mut conn,
            &paths,
            &sup.id,
            Some("FC-001"),
            &today,
            "779000100002",
            "Jugo Naranja",
            10,
            50_000,
            false,
        );
        let batch1_id: String = conn
            .query_row("SELECT id FROM batch WHERE product_id = ?1", [&prod1_id], |r| {
                r.get(0)
            })
            .unwrap();
        let now = db::now_utc_iso(&conn).unwrap();
        conn.execute(
            "INSERT INTO stock_movement (id, product_id, batch_id, quantity_delta, reason, created_at)
             VALUES (?1, ?2, ?3, -2, 'SALE', ?4)",
            (db::new_id(), &prod1_id, &batch1_id, &now),
        )
        .unwrap();
        conn.execute("UPDATE batch SET quantity = 8 WHERE id = ?1", [&batch1_id])
            .unwrap();

        let chk1 = check_cancel_purchase_svc(&conn, &p1_id).unwrap();
        assert!(!chk1.can_cancel);
        assert_eq!(chk1.blocking_batches.len(), 1);
        assert_eq!(chk1.blocking_batches[0].original_quantity, 10);
        assert_eq!(chk1.blocking_batches[0].current_quantity, 8);

        let err1 = cancel_purchase_svc(&mut conn, &paths, &p1_id, "Error de carga").unwrap_err();
        assert_eq!(err1.code, "PURCHASE_NOT_CANCELLABLE");

        // Case 2: Compensating adjustments (+5 then -5 leaving current_quantity == original_quantity) MUST STILL block!
        let (p2_id, prod2_id, _) = create_sample_purchase(
            &mut conn,
            &paths,
            &sup.id,
            Some("FC-002"),
            &today,
            "779000100003",
            "Agua Mineral",
            10,
            40_000,
            false,
        );
        let batch2_id: String = conn
            .query_row("SELECT id FROM batch WHERE product_id = ?1", [&prod2_id], |r| {
                r.get(0)
            })
            .unwrap();
        conn.execute(
            "INSERT INTO stock_movement (id, product_id, batch_id, quantity_delta, reason, created_at)
             VALUES (?1, ?2, ?3, 5, 'MANUAL_ADJUSTMENT', ?4)",
            (db::new_id(), &prod2_id, &batch2_id, &now),
        )
        .unwrap();
        conn.execute(
            "INSERT INTO stock_movement (id, product_id, batch_id, quantity_delta, reason, created_at)
             VALUES (?1, ?2, ?3, -5, 'MANUAL_ADJUSTMENT', ?4)",
            (db::new_id(), &prod2_id, &batch2_id, &now),
        )
        .unwrap();

        let chk2 = check_cancel_purchase_svc(&conn, &p2_id).unwrap();
        assert!(!chk2.can_cancel);
        assert_eq!(chk2.blocking_batches.len(), 1);
        assert_eq!(chk2.blocking_batches[0].non_purchase_movements_count, 2);

        let err2 = cancel_purchase_svc(&mut conn, &paths, &p2_id, "Error de carga").unwrap_err();
        assert_eq!(err2.code, "PURCHASE_NOT_CANCELLABLE");

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn cost_increase_alert_and_history_filters_work() {
        let db = Db::open_in_memory().unwrap();
        let mut conn = db.0.lock().unwrap();
        let (root, paths) = test_paths("cost_alert_and_filter");

        let stock_inicial = list_suppliers_svc(&conn)
            .unwrap()
            .into_iter()
            .find(|s| s.is_system)
            .unwrap();
        let real_sup = create_supplier_svc(
            &conn,
            CreateSupplierInput {
                name: "Proveedor Real".to_string(),
                phone: None,
                notes: None,
            },
        )
        .unwrap();

        // 1. Initial load via "Stock inicial" at $1000.00 per unit
        let (_, prod_id, box_id) = create_sample_purchase(
            &mut conn,
            &paths,
            &stock_inicial.id,
            Some("INI-001"),
            "2026-01-10",
            "779555000111",
            "Café Molido",
            1,
            100_000,
            true,
        );

        // Lookup shows cost came from system supplier -> alert must NOT trigger on next purchase
        match catalog::lookup_barcode_svc(&conn, &CatalogDb::unavailable(), &paths, "779555000111")
            .unwrap()
        {
            catalog::LookupBarcodeResult::Existing {
                unit_cost_from_system_supplier,
                cost_alert_pct,
                ..
            } => {
                assert!(unit_cost_from_system_supplier);
                assert_eq!(cost_alert_pct, 5.0);
            }
            _ => panic!("expected Existing"),
        }

        let base_pres_id: String = conn
            .query_row(
                "SELECT id FROM product_presentation WHERE product_id = ?1 AND is_base = 1",
                [&prod_id],
                |r| r.get(0),
            )
            .unwrap();

        // 2. First real purchase at $1000.00 per unit (12000.00 per box) -> prev_unit_cost_mcents MUST be NULL
        let d2 = open_draft_svc(&conn, &paths).unwrap();
        update_draft_header_svc(
            &conn,
            &paths,
            &d2.id,
            UpdateDraftHeaderInput {
                supplier_id: Some(real_sup.id.clone()),
                document_number: Some("A 0001-00001020".to_string()),
                purchase_date: Some("2026-02-05".to_string()),
                notes: None,
                default_iva_bps: None,
            },
        )
        .unwrap();
        add_draft_item_svc(
            &conn,
            &paths,
            &d2.id,
            AddDraftItemInput {
                barcode: "779555000111".to_string(),
                product_id: Some(prod_id.clone()),
                presentation_id: Some(base_pres_id.clone()),
                new_product: None,
                new_presentation: None,
                pack_count: 5,
                pack_cost_cents: 100_000,
                expiry_date: None,
                cost_input_mode: None,
                cost_input_cents: None,
                discount_bps: None,
                iva_bps: None,
            },
        )
        .unwrap();
        let c2 = confirm_purchase_svc(&mut conn, &paths, &d2.id, None).unwrap();
        let det2 = get_purchase_svc(&conn, &paths, &c2.purchase_id).unwrap();
        assert!(det2.items[0].prev_unit_cost_mcents.is_none());
        assert!(det2.items[0].cost_increase_pct.is_none());

        // 3. Second real purchase +2% ($1020.00) -> below 5% threshold, prev saved, NO alert
        let d3 = open_draft_svc(&conn, &paths).unwrap();
        update_draft_header_svc(
            &conn,
            &paths,
            &d3.id,
            UpdateDraftHeaderInput {
                supplier_id: Some(real_sup.id.clone()),
                document_number: Some("A 0001-00001021".to_string()),
                purchase_date: Some("2026-02-10".to_string()),
                notes: None,
                default_iva_bps: None,
            },
        )
        .unwrap();
        add_draft_item_svc(
            &conn,
            &paths,
            &d3.id,
            AddDraftItemInput {
                barcode: "779555000111".to_string(),
                product_id: Some(prod_id.clone()),
                presentation_id: Some(base_pres_id),
                new_product: None,
                new_presentation: None,
                pack_count: 2,
                pack_cost_cents: 102_000,
                expiry_date: None,
                cost_input_mode: None,
                cost_input_cents: None,
                discount_bps: None,
                iva_bps: None,
            },
        )
        .unwrap();
        let c3 = confirm_purchase_svc(&mut conn, &paths, &d3.id, None).unwrap();
        let det3 = get_purchase_svc(&conn, &paths, &c3.purchase_id).unwrap();
        assert_eq!(det3.items[0].prev_unit_cost_mcents, Some(100_000_000));
        assert!(det3.items[0].cost_increase_pct.is_none());

        // 4. Third real purchase +12% (~$1142.40 per unit = 114240 cents) -> alert triggers!
        let d4 = open_draft_svc(&conn, &paths).unwrap();
        update_draft_header_svc(
            &conn,
            &paths,
            &d4.id,
            UpdateDraftHeaderInput {
                supplier_id: Some(real_sup.id.clone()),
                document_number: Some("B-0002-00055".to_string()),
                purchase_date: Some("2026-03-15".to_string()),
                notes: None,
                default_iva_bps: None,
            },
        )
        .unwrap();
        add_draft_item_svc(
            &conn,
            &paths,
            &d4.id,
            AddDraftItemInput {
                barcode: "BOX779555000111".to_string(),
                product_id: Some(prod_id),
                presentation_id: Some(box_id),
                new_product: None,
                new_presentation: None,
                pack_count: 1,
                pack_cost_cents: 12 * 114_240,
                expiry_date: None,
                cost_input_mode: None,
                cost_input_cents: None,
                discount_bps: None,
                iva_bps: None,
            },
        )
        .unwrap();
        let c4 = confirm_purchase_svc(&mut conn, &paths, &d4.id, None).unwrap();
        let det4 = get_purchase_svc(&conn, &paths, &c4.purchase_id).unwrap();
        assert_eq!(det4.items[0].prev_unit_cost_mcents, Some(102_000_000));
        assert_eq!(det4.items[0].cost_increase_pct, Some(12));

        // Filter tests: by month (Feb 2026), by partial document number, by box barcode!
        let feb = list_purchases_svc(
            &conn,
            PurchaseListFilter {
                date_from: Some("2026-02-01".to_string()),
                date_to: Some("2026-02-28".to_string()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(feb.total_count, 2);

        let by_doc = list_purchases_svc(
            &conn,
            PurchaseListFilter {
                document_number_query: Some("a0001-00001021".to_string()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(by_doc.total_count, 1);
        assert_eq!(by_doc.items[0].id, c3.purchase_id);

        let by_box_barcode = list_purchases_svc(
            &conn,
            PurchaseListFilter {
                product_query: Some("BOX779555000111".to_string()),
                supplier_id: Some(real_sup.id),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(by_box_barcode.total_count, 3);
        assert!(by_box_barcode.items[0].has_cost_increase);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn cost_alert_preview_rounds_up_suggested_price_flags_below_cost_and_ignores_system_supplier() {
        let db = Db::open_in_memory().unwrap();
        let mut conn = db.0.lock().unwrap();
        let (root, paths) = test_paths("cost_preview");
        let suppliers = list_suppliers_svc(&conn).unwrap();
        let sys_sup = suppliers.into_iter().find(|s| s.is_system).unwrap();
        let real_sup = create_supplier_svc(
            &conn,
            CreateSupplierInput {
                name: "Distribuidora Norte".to_string(),
                phone: None,
                notes: None,
            },
        )
        .unwrap();

        // Product created via "Stock inicial" (system supplier) -> initial sale price 15_100 ($151.00)
        let unit = units::find_unit_by_code_svc(&conn, "UNIT").unwrap();
        let base_id = db::new_id();
        let d_sys = open_draft_svc(&conn, &paths).unwrap();
        update_draft_header_svc(
            &conn,
            &paths,
            &d_sys.id,
            UpdateDraftHeaderInput {
                supplier_id: Some(sys_sup.id),
                document_number: None,
                purchase_date: Some("2026-01-05".to_string()),
                notes: None,
                default_iva_bps: None,
            },
        )
        .unwrap();
        add_draft_item_svc(
            &conn,
            &paths,
            &d_sys.id,
            AddDraftItemInput {
                barcode: "7791000001112".to_string(),
                product_id: None,
                presentation_id: Some(base_id.clone()),
                new_product: Some(NewProductInput {
                    name: "Fideos Tirabuzón".to_string(),
                    brand: None,
                    unit_id: unit.id,
                    is_perishable: false,
                    image_source_path: None,
                    unit_barcode_is_null: false,
                    barcode: None,
                    presentations: vec![NewProductPresentationInput {
                        id: Some(base_id.clone()),
                        name: "Unidad".to_string(),
                        units_per_pack: 1,
                        barcode: None,
                        is_base: true,
                        sale_price_cents: 15_100, // $151.00
                    }],
                }),
                new_presentation: None,
                pack_count: 10,
                pack_cost_cents: 9_000, // $90.00 estimated
                expiry_date: None,
                cost_input_mode: None,
                cost_input_cents: None,
                discount_bps: None,
                iva_bps: None,
            },
        )
        .unwrap();
        confirm_purchase_svc(&mut conn, &paths, &d_sys.id, None).unwrap();
        let prod_id: String = conn
            .query_row(
                "SELECT id FROM product WHERE barcode = '7791000001112'",
                [],
                |r| r.get(0),
            )
            .unwrap();

        // While active cost comes from "Stock inicial", preview ignores cost alert
        let preview_sys = crate::purchases::draft::cost_alert_preview_svc(
            &conn,
            &prod_id,
            &base_id,
            10_000,
            None,
            None,
        )
        .unwrap();
        assert!(preview_sys.from_system_supplier);
        assert!(!preview_sys.has_alert);
        assert_eq!(preview_sys.presentations[0].current_sale_price_cents, Some(15_100));
        assert!(preview_sys.warnings.is_empty());

        // Confirm first real purchase at $100.00 (10_000 cents)
        let d_real1 = open_draft_svc(&conn, &paths).unwrap();
        update_draft_header_svc(
            &conn,
            &paths,
            &d_real1.id,
            UpdateDraftHeaderInput {
                supplier_id: Some(real_sup.id),
                document_number: Some("A-0001".to_string()),
                purchase_date: Some("2026-01-10".to_string()),
                notes: None,
                default_iva_bps: None,
            },
        )
        .unwrap();
        add_draft_item_svc(
            &conn,
            &paths,
            &d_real1.id,
            AddDraftItemInput {
                barcode: "7791000001112".to_string(),
                product_id: Some(prod_id.clone()),
                presentation_id: Some(base_id.clone()),
                new_product: None,
                new_presentation: None,
                pack_count: 10,
                pack_cost_cents: 10_000, // $100.00
                expiry_date: None,
                cost_input_mode: None,
                cost_input_cents: None,
                discount_bps: None,
                iva_bps: None,
            },
        )
        .unwrap();
        confirm_purchase_svc(&mut conn, &paths, &d_real1.id, None).unwrap();

        // +12% ($112.00 = 11_200 cents): suggested price = ceil_peso($151 * 1.12 = $169.12) -> $170.00 (17_000 cents)
        let preview_alert = crate::purchases::draft::cost_alert_preview_svc(
            &conn,
            &prod_id,
            &base_id,
            11_200,
            None,
            None,
        )
        .unwrap();
        assert!(!preview_alert.from_system_supplier);
        assert!(preview_alert.has_alert);
        assert_eq!(preview_alert.increase_pct, Some(12));
        assert_eq!(
            preview_alert.presentations[0].suggested_sale_price_cents,
            Some(17_000)
        );
        assert!(!preview_alert
            .warnings
            .iter()
            .any(|w| w.code == "BELOW_COST"));

        // Below cost check: if cost rises to 16_000 ($160) with current price 15_100 ($151) -> BELOW_COST
        let preview_below_cur = crate::purchases::draft::cost_alert_preview_svc(
            &conn,
            &prod_id,
            &base_id,
            16_000,
            None,
            None,
        )
        .unwrap();
        assert!(preview_below_cur
            .warnings
            .iter()
            .any(|w| w.code == "BELOW_COST"));

        // Passing draft_prices clears BELOW_COST; passing 10_500 triggers BELOW_COST
        let mut override_above = std::collections::HashMap::new();
        override_above.insert(base_id.clone(), 16_500);
        let preview_above = crate::purchases::draft::cost_alert_preview_svc(
            &conn,
            &prod_id,
            &base_id,
            16_000,
            None,
            Some(&override_above),
        )
        .unwrap();
        assert!(!preview_above
            .warnings
            .iter()
            .any(|w| w.code == "BELOW_COST"));

        let mut override_below = std::collections::HashMap::new();
        override_below.insert(base_id.clone(), 10_500);
        let preview_below_new = crate::purchases::draft::cost_alert_preview_svc(
            &conn,
            &prod_id,
            &base_id,
            11_200,
            None,
            Some(&override_below),
        )
        .unwrap();
        assert!(preview_below_new
            .warnings
            .iter()
            .any(|w| w.code == "BELOW_COST"));

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn confirm_updates_sale_price_only_when_changed_and_rejects_sale_price_mismatch() {
        let db = Db::open_in_memory().unwrap();
        let mut conn = db.0.lock().unwrap();
        let (root, paths) = test_paths("confirm_sale_price");
        let sup = create_supplier_svc(
            &conn,
            CreateSupplierInput {
                name: "Mayorista Alfa".to_string(),
                phone: None,
                notes: None,
            },
        )
        .unwrap();
        let unit = units::find_unit_by_code_svc(&conn, "UNIT").unwrap();
        let base_id = db::new_id();

        // Create perishable product via purchase A with sale price $150.00 (15_000)
        let d1 = open_draft_svc(&conn, &paths).unwrap();
        update_draft_header_svc(
            &conn,
            &paths,
            &d1.id,
            UpdateDraftHeaderInput {
                supplier_id: Some(sup.id.clone()),
                document_number: Some("A-1".to_string()),
                purchase_date: Some("2026-01-10".to_string()),
                notes: None,
                default_iva_bps: None,
            },
        )
        .unwrap();
        add_draft_item_svc(
            &conn,
            &paths,
            &d1.id,
            AddDraftItemInput {
                barcode: "7792000001115".to_string(),
                product_id: None,
                presentation_id: Some(base_id.clone()),
                new_product: Some(NewProductInput {
                    name: "Yogur Natural".to_string(),
                    brand: None,
                    unit_id: unit.id,
                    is_perishable: true,
                    image_source_path: None,
                    unit_barcode_is_null: false,
                    barcode: None,
                    presentations: vec![NewProductPresentationInput {
                        id: Some(base_id.clone()),
                        name: "Unidad".to_string(),
                        units_per_pack: 1,
                        barcode: None,
                        is_base: true,
                        sale_price_cents: 15_000,
                    }],
                }),
                new_presentation: None,
                pack_count: 5,
                pack_cost_cents: 10_000,
                expiry_date: Some("2027-06-01".to_string()),
                cost_input_mode: None,
                cost_input_cents: None,
                discount_bps: None,
                iva_bps: None,
            },
        )
        .unwrap();
        confirm_purchase_svc(&mut conn, &paths, &d1.id, None).unwrap();
        let prod_id: String = conn
            .query_row(
                "SELECT id FROM product WHERE barcode = '7792000001115'",
                [],
                |r| r.get(0),
            )
            .unwrap();

        // Purchase B calls draft_set_price EQUAL to current (15_000) -> no new sale_price row!
        let d2 = open_draft_svc(&conn, &paths).unwrap();
        update_draft_header_svc(
            &conn,
            &paths,
            &d2.id,
            UpdateDraftHeaderInput {
                supplier_id: Some(sup.id.clone()),
                document_number: Some("A-2".to_string()),
                purchase_date: Some("2026-01-20".to_string()),
                notes: None,
                default_iva_bps: None,
            },
        )
        .unwrap();
        add_draft_item_svc(
            &conn,
            &paths,
            &d2.id,
            AddDraftItemInput {
                barcode: "7792000001115".to_string(),
                product_id: Some(prod_id.clone()),
                presentation_id: Some(base_id.clone()),
                new_product: None,
                new_presentation: None,
                pack_count: 3,
                pack_cost_cents: 10_000,
                expiry_date: Some("2027-07-01".to_string()),
                cost_input_mode: None,
                cost_input_cents: None,
                discount_bps: None,
                iva_bps: None,
            },
        )
        .unwrap();
        let eq_changes = crate::purchases::draft::draft_set_price_svc(
            &conn,
            &d2.id,
            &base_id,
            Some(15_000),
        )
        .unwrap();
        assert!(eq_changes.is_empty());

        let c2 = confirm_purchase_svc(&mut conn, &paths, &d2.id, None).unwrap();
        let sp_count_after_equal: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sale_price WHERE presentation_id = ?1",
                [&base_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(sp_count_after_equal, 1);
        let det2 = get_purchase_svc(&conn, &paths, &c2.purchase_id).unwrap();
        assert!(det2.price_changes.is_empty());

        // Draft with two expiries sharing one draft_price_change (19_000) -> confirms cleanly & records purchase_price_change
        let d3 = open_draft_svc(&conn, &paths).unwrap();
        update_draft_header_svc(
            &conn,
            &paths,
            &d3.id,
            UpdateDraftHeaderInput {
                supplier_id: Some(sup.id.clone()),
                document_number: Some("A-3".to_string()),
                purchase_date: Some("2026-02-01".to_string()),
                notes: None,
                default_iva_bps: None,
            },
        )
        .unwrap();
        add_draft_item_svc(
            &conn,
            &paths,
            &d3.id,
            AddDraftItemInput {
                barcode: "7792000001115".to_string(),
                product_id: Some(prod_id.clone()),
                presentation_id: Some(base_id.clone()),
                new_product: None,
                new_presentation: None,
                pack_count: 2,
                pack_cost_cents: 12_000,
                expiry_date: Some("2027-08-01".to_string()),
                cost_input_mode: None,
                cost_input_cents: None,
                discount_bps: None,
                iva_bps: None,
            },
        )
        .unwrap();
        add_draft_item_svc(
            &conn,
            &paths,
            &d3.id,
            AddDraftItemInput {
                barcode: "7792000001115".to_string(),
                product_id: Some(prod_id.clone()),
                presentation_id: Some(base_id.clone()),
                new_product: None,
                new_presentation: None,
                pack_count: 4,
                pack_cost_cents: 12_000,
                expiry_date: Some("2027-09-01".to_string()),
                cost_input_mode: None,
                cost_input_cents: None,
                discount_bps: None,
                iva_bps: None,
            },
        )
        .unwrap();
        crate::purchases::draft::draft_set_price_svc(&conn, &d3.id, &base_id, Some(18_000))
            .unwrap();
        crate::purchases::draft::draft_set_price_svc(&conn, &d3.id, &base_id, Some(19_000))
            .unwrap();

        let c3 = confirm_purchase_svc(&mut conn, &paths, &d3.id, None).unwrap();
        let det3 = get_purchase_svc(&conn, &paths, &c3.purchase_id).unwrap();
        assert_eq!(det3.items.len(), 2);
        assert_eq!(det3.price_changes.len(), 1);
        assert_eq!(det3.price_changes[0].presentation_id, base_id);
        assert_eq!(det3.price_changes[0].prev_price_cents, 15_000);
        assert_eq!(det3.price_changes[0].new_price_cents, 19_000);

        let active_sp: (i64, Option<String>) = conn
            .query_row(
                "SELECT price_cents, purchase_id FROM sale_price WHERE presentation_id = ?1 AND end_date IS NULL",
                [&base_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(active_sp.0, 19_000);
        assert_eq!(active_sp.1.as_deref(), Some(c3.purchase_id.as_str()));

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn cancel_purchase_reverts_costs_and_sale_prices_append_only_with_manual_review_and_consecutive_orders() {
        let db = Db::open_in_memory().unwrap();
        let mut conn = db.0.lock().unwrap();
        let (root, paths) = test_paths("cancel_reversions");
        let sup = create_supplier_svc(
            &conn,
            CreateSupplierInput {
                name: "Proveedor Test".to_string(),
                phone: None,
                notes: None,
            },
        )
        .unwrap();

        // Product 1: single purchase -> cancel leaves no current cost and keeps initial sale_price (purchase_id = NULL)
        let (p1_pur, p1_id, p1_base) = create_sample_purchase(
            &mut conn,
            &paths,
            &sup.id,
            Some("C-1"),
            "2026-01-05",
            "779300000001",
            "Arroz Único",
            4,
            100_000,
            false,
        );
        let res1 = cancel_purchase_svc(&mut conn, &paths, &p1_pur, "Carga errónea").unwrap();
        assert_eq!(res1.reverted_costs.len(), 1);
        assert_eq!(res1.reverted_costs[0].to_unit_cost_mcents, None);
        assert!(res1.reverted_sale_prices.is_empty());
        assert!(res1.review.is_empty());
        let p1_active_cost: Option<i64> = conn
            .query_row(
                "SELECT unit_cost_mcents FROM purchase_price WHERE product_id = ?1 AND end_date IS NULL",
                [&p1_id],
                |r| r.get(0),
            )
            .optional()
            .unwrap();
        assert_eq!(p1_active_cost, None);
        let p1_active_sp: i64 = conn
            .query_row(
                "SELECT price_cents FROM sale_price WHERE presentation_id = ?1 AND end_date IS NULL",
                [&p1_base],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(p1_active_sp, 150_000); // initial price kept intact

        // Helper closure-style block for A -> B -> C on two different products to test both C-then-B and B-then-C
        for reverse_order in [true, false] {
            let bc = if reverse_order { "779300000002" } else { "779300000003" };
            let name = if reverse_order { "Aceite Rev" } else { "Aceite Fwd" };
            let (_pur_a, pid, base_pres) = create_sample_purchase(
                &mut conn,
                &paths,
                &sup.id,
                Some(if reverse_order { "A-REV" } else { "A-FWD" }),
                "2026-01-10",
                bc,
                name,
                2,
                100_000,
                false,
            );

            // Purchase B: cost 120_000, sale price 180_000
            let db_draft = open_draft_svc(&conn, &paths).unwrap();
            update_draft_header_svc(
                &conn,
                &paths,
                &db_draft.id,
                UpdateDraftHeaderInput {
                    supplier_id: Some(sup.id.clone()),
                    document_number: Some(if reverse_order { "B-REV" } else { "B-FWD" }.to_string()),
                    purchase_date: Some("2026-01-15".to_string()),
                    notes: None,
                    default_iva_bps: None,
                },
            )
            .unwrap();
            add_draft_item_svc(
                &conn,
                &paths,
                &db_draft.id,
                AddDraftItemInput {
                    barcode: bc.to_string(),
                    product_id: Some(pid.clone()),
                    presentation_id: Some(base_pres.clone()),
                    new_product: None,
                    new_presentation: None,
                    pack_count: 2,
                    pack_cost_cents: 120_000,
                    expiry_date: None,
                    cost_input_mode: None,
                    cost_input_cents: None,
                    discount_bps: None,
                    iva_bps: None,
                },
            )
            .unwrap();
            crate::purchases::draft::draft_set_price_svc(
                &conn,
                &db_draft.id,
                &base_pres,
                Some(180_000),
            )
            .unwrap();
            let pur_b = confirm_purchase_svc(&mut conn, &paths, &db_draft.id, None)
                .unwrap()
                .purchase_id;

            // Purchase C: cost 140_000, sale price 210_000
            let dc_draft = open_draft_svc(&conn, &paths).unwrap();
            update_draft_header_svc(
                &conn,
                &paths,
                &dc_draft.id,
                UpdateDraftHeaderInput {
                    supplier_id: Some(sup.id.clone()),
                    document_number: Some(if reverse_order { "C-REV" } else { "C-FWD" }.to_string()),
                    purchase_date: Some("2026-01-20".to_string()),
                    notes: None,
                    default_iva_bps: None,
                },
            )
            .unwrap();
            add_draft_item_svc(
                &conn,
                &paths,
                &dc_draft.id,
                AddDraftItemInput {
                    barcode: bc.to_string(),
                    product_id: Some(pid.clone()),
                    presentation_id: Some(base_pres.clone()),
                    new_product: None,
                    new_presentation: None,
                    pack_count: 2,
                    pack_cost_cents: 140_000,
                    expiry_date: None,
                    cost_input_mode: None,
                    cost_input_cents: None,
                    discount_bps: None,
                    iva_bps: None,
                },
            )
            .unwrap();
            crate::purchases::draft::draft_set_price_svc(
                &conn,
                &dc_draft.id,
                &base_pres,
                Some(210_000),
            )
            .unwrap();
            let pur_c = confirm_purchase_svc(&mut conn, &paths, &dc_draft.id, None)
                .unwrap()
                .purchase_id;

            if reverse_order {
                // Cancel C -> restores B (120_000 / 180_000)
                let rc = cancel_purchase_svc(&mut conn, &paths, &pur_c, "Anular C primero").unwrap();
                assert_eq!(rc.reverted_costs[0].to_unit_cost_mcents, Some(120_000_000));
                assert_eq!(rc.reverted_sale_prices[0].to_price_cents, Some(180_000));
                // Cancel B -> restores A (100_000 / 150_000)
                let rb = cancel_purchase_svc(&mut conn, &paths, &pur_b, "Anular B luego").unwrap();
                assert_eq!(rb.reverted_costs[0].to_unit_cost_mcents, Some(100_000_000));
                assert_eq!(rb.reverted_sale_prices[0].to_price_cents, Some(150_000));
            } else {
                // Cancel B first -> C is newer so neither cost nor sale price reverts yet!
                let rb = cancel_purchase_svc(&mut conn, &paths, &pur_b, "Anular B primero").unwrap();
                assert!(rb.reverted_costs.is_empty());
                assert!(rb.reverted_sale_prices.is_empty());
                // Cancel C next -> skips CANCELLED B and restores A (100_000 / 150_000)!
                let rc = cancel_purchase_svc(&mut conn, &paths, &pur_c, "Anular C luego").unwrap();
                assert_eq!(rc.reverted_costs[0].to_unit_cost_mcents, Some(100_000_000));
                assert_eq!(rc.reverted_sale_prices[0].to_price_cents, Some(150_000));
            }

            // Append-only: all historical purchase_price & sale_price rows remain in DB
            let pp_rows: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM purchase_price WHERE product_id = ?1",
                    [&pid],
                    |r| r.get(0),
                )
                .unwrap();
            assert!(pp_rows >= 3);
            let active_final: (i64, i64) = conn
                .query_row(
                    "SELECT pp.unit_cost_mcents, sp.price_cents
                     FROM purchase_price pp
                     JOIN sale_price sp ON sp.presentation_id = ?2 AND sp.end_date IS NULL
                     WHERE pp.product_id = ?1 AND pp.end_date IS NULL",
                    (&pid, &base_pres),
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .unwrap();
            assert_eq!(active_final, (100_000_000, 150_000));
        }

        // Manual override in Productos: purchase D raises cost & sale price, user edits sale price manually,
        // then cancel D -> cost reverts, manual sale price is KEPT intact, and product appears in `review`!
        let (_pur_m0, pm_id, pm_base) = create_sample_purchase(
            &mut conn,
            &paths,
            &sup.id,
            Some("M-0"),
            "2026-02-01",
            "779300000004",
            "Yerba Manual",
            2,
            100_000,
            false,
        );
        let dm = open_draft_svc(&conn, &paths).unwrap();
        update_draft_header_svc(
            &conn,
            &paths,
            &dm.id,
            UpdateDraftHeaderInput {
                supplier_id: Some(sup.id),
                document_number: Some("M-1".to_string()),
                purchase_date: Some("2026-02-10".to_string()),
                notes: None,
                default_iva_bps: None,
            },
        )
        .unwrap();
        add_draft_item_svc(
            &conn,
            &paths,
            &dm.id,
            AddDraftItemInput {
                barcode: "779300000004".to_string(),
                product_id: Some(pm_id.clone()),
                presentation_id: Some(pm_base.clone()),
                new_product: None,
                new_presentation: None,
                pack_count: 2,
                pack_cost_cents: 125_000,
                expiry_date: None,
                cost_input_mode: None,
                cost_input_cents: None,
                discount_bps: None,
                iva_bps: None,
            },
        )
        .unwrap();
        crate::purchases::draft::draft_set_price_svc(&conn, &dm.id, &pm_base, Some(190_000))
            .unwrap();
        let pur_m1 = confirm_purchase_svc(&mut conn, &paths, &dm.id, None)
            .unwrap()
            .purchase_id;

        // Manual edit from Productos to 205_000 -> creates sale_price with purchase_id = NULL
        crate::presentations::update_presentation_svc(
            &mut conn,
            &pm_base,
            crate::presentations::UpdatePresentationInput {
                name: "Unidad".to_string(),
                units_per_pack: 1,
                barcode: None,
                sale_price_cents: 205_000,
            },
        )
        .unwrap();

        let rm = cancel_purchase_svc(&mut conn, &paths, &pur_m1, "Anular M1").unwrap();
        assert_eq!(rm.reverted_costs.len(), 1);
        assert_eq!(rm.reverted_costs[0].to_unit_cost_mcents, Some(100_000_000));
        assert!(rm.reverted_sale_prices.is_empty());
        assert_eq!(rm.review.len(), 1);
        assert_eq!(rm.review[0].product_id, pm_id);
        assert_eq!(rm.review[0].current_base_sale_price_cents, Some(205_000));

        // Verify product_get_svc sale_price_history origin labels (newest first): MANUAL -> PURCHASE -> INITIAL!
        let detail = crate::products::get_product_svc(&conn, &paths, &pm_id, true).unwrap();
        let hist = &detail.presentations[0].sale_price_history;
        assert_eq!(hist.len(), 3);
        assert_eq!(hist[0].origin_kind, "MANUAL");
        assert_eq!(hist[0].price_cents, 205_000);
        assert!(hist[0].end_date.is_none());
        assert_eq!(hist[1].origin_kind, "PURCHASE");
        assert_eq!(hist[1].price_cents, 190_000);
        assert_eq!(hist[1].document_number.as_deref(), Some("M-1"));
        assert_eq!(hist[2].origin_kind, "INITIAL");
        assert_eq!(hist[2].price_cents, 150_000);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn test_confirm_and_cancel_multiple_presentation_price_changes_and_orphan_price_change_rejection() {
        let db = Db::open_in_memory().unwrap();
        let mut conn = db.0.lock().unwrap();
        let (root, paths) = test_paths("multi_pres_price_change");
        let unit = units::find_unit_by_code_svc(&conn, "UNIT").unwrap();
        let sup = create_supplier_svc(
            &conn,
            CreateSupplierInput {
                name: "Distribuidora Dual".to_string(),
                phone: None,
                notes: None,
            },
        )
        .unwrap();

        let base_id = db::new_id();
        let box_id = db::new_id();
        let other_prod_id = db::new_id();
        let other_pres_id = db::new_id();
        let now = db::now_utc_iso(&conn).unwrap();
        conn.execute(
            "INSERT INTO product (id, name, barcode, unit_id, is_perishable, min_stock, is_deleted, created_at, updated_at)
             VALUES (?1, 'Otro Producto Sin Linea', '779000999111', ?2, 0, 0, 0, ?3, ?3)",
            (&other_prod_id, &unit.id, &now),
        )
        .unwrap();
        conn.execute(
            "INSERT INTO product_presentation (id, product_id, name, units_per_pack, barcode, is_base, is_deleted, created_at)
             VALUES (?1, ?2, 'Unidad', 1, NULL, 1, 0, ?3)",
            (&other_pres_id, &other_prod_id, &now),
        )
        .unwrap();

        // Create Bombón with Unidad ($2.000) and Caja x24 ($40.000)
        let d1 = open_draft_svc(&conn, &paths).unwrap();
        update_draft_header_svc(
            &conn,
            &paths,
            &d1.id,
            UpdateDraftHeaderInput {
                supplier_id: Some(sup.id.clone()),
                document_number: Some("B-1".to_string()),
                purchase_date: Some("2026-01-10".to_string()),
                notes: None,
                default_iva_bps: None,
            },
        )
        .unwrap();
        add_draft_item_svc(
            &conn,
            &paths,
            &d1.id,
            AddDraftItemInput {
                barcode: "7798000999001".to_string(),
                product_id: None,
                presentation_id: Some(base_id.clone()),
                new_product: Some(NewProductInput {
                    name: "Bombón Dual".to_string(),
                    brand: None,
                    unit_id: unit.id,
                    is_perishable: false,
                    image_source_path: None,
                    unit_barcode_is_null: false,
                    barcode: None,
                    presentations: vec![
                        NewProductPresentationInput {
                            id: Some(base_id.clone()),
                            name: "Unidad".to_string(),
                            units_per_pack: 1,
                            barcode: None,
                            is_base: true,
                            sale_price_cents: 200_000,
                        },
                        NewProductPresentationInput {
                            id: Some(box_id.clone()),
                            name: "Caja x24".to_string(),
                            units_per_pack: 24,
                            barcode: Some("7798000999024".to_string()),
                            is_base: false,
                            sale_price_cents: 4_000_000,
                        },
                    ],
                }),
                new_presentation: None,
                pack_count: 10,
                pack_cost_cents: 100_000,
                expiry_date: None,
                cost_input_mode: None,
                cost_input_cents: None,
                discount_bps: None,
                iva_bps: None,
            },
        )
        .unwrap();
        confirm_purchase_svc(&mut conn, &paths, &d1.id, None).unwrap();
        let prod_id: String = conn
            .query_row(
                "SELECT id FROM product WHERE barcode = '7798000999001'",
                [],
                |r| r.get(0),
            )
            .unwrap();

        // Purchase 2: buys only Caja x24, updates BOTH Unidad (230_000) and Caja x24 (4_400_000)
        let d2 = open_draft_svc(&conn, &paths).unwrap();
        update_draft_header_svc(
            &conn,
            &paths,
            &d2.id,
            UpdateDraftHeaderInput {
                supplier_id: Some(sup.id),
                document_number: Some("B-2".to_string()),
                purchase_date: Some("2026-01-15".to_string()),
                notes: None,
                default_iva_bps: None,
            },
        )
        .unwrap();
        add_draft_item_svc(
            &conn,
            &paths,
            &d2.id,
            AddDraftItemInput {
                barcode: "7798000999024".to_string(),
                product_id: Some(prod_id),
                presentation_id: Some(box_id.clone()),
                new_product: None,
                new_presentation: None,
                pack_count: 1,
                pack_cost_cents: 2_880_000,
                expiry_date: None,
                cost_input_mode: None,
                cost_input_cents: None,
                discount_bps: None,
                iva_bps: None,
            },
        )
        .unwrap();
        crate::purchases::draft::draft_set_price_svc(&conn, &d2.id, &base_id, Some(230_000))
            .unwrap();
        crate::purchases::draft::draft_set_price_svc(&conn, &d2.id, &box_id, Some(4_400_000))
            .unwrap();

        // Injecting a draft_price_change row for a product NOT in the draft must fail confirm with PRICE_CHANGE_INVALID
        conn.execute(
            "INSERT INTO draft_price_change (draft_id, presentation_id, new_price_cents)
             VALUES (?1, ?2, 50_000)",
            (&d2.id, &other_pres_id),
        )
        .unwrap();
        let err_orphan = confirm_purchase_svc(&mut conn, &paths, &d2.id, None).unwrap_err();
        assert_eq!(err_orphan.code, "PRICE_CHANGE_INVALID");

        // Remove orphan row and confirm cleanly
        conn.execute(
            "DELETE FROM draft_price_change WHERE draft_id = ?1 AND presentation_id = ?2",
            (&d2.id, &other_pres_id),
        )
        .unwrap();
        let pur2 = confirm_purchase_svc(&mut conn, &paths, &d2.id, None)
            .unwrap()
            .purchase_id;

        // purchase_get returns both price changes ordered by product & presentation
        let det2 = get_purchase_svc(&conn, &paths, &pur2).unwrap();
        assert_eq!(det2.price_changes.len(), 2);
        assert_eq!(det2.price_changes[0].presentation_id, base_id);
        assert_eq!(det2.price_changes[0].prev_price_cents, 200_000);
        assert_eq!(det2.price_changes[0].new_price_cents, 230_000);
        assert_eq!(det2.price_changes[1].presentation_id, box_id);
        assert_eq!(det2.price_changes[1].prev_price_cents, 4_000_000);
        assert_eq!(det2.price_changes[1].new_price_cents, 4_400_000);

        // Cancelling pur2 reverts BOTH Unidad and Caja x24 back to 200_000 and 4_000_000 separately!
        let cancel2 = cancel_purchase_svc(&mut conn, &paths, &pur2, "Precio equivocado").unwrap();
        assert_eq!(cancel2.reverted_sale_prices.len(), 2);
        let unit_after: i64 = conn
            .query_row(
                "SELECT price_cents FROM sale_price WHERE presentation_id = ?1 AND end_date IS NULL",
                [&base_id],
                |r| r.get(0),
            )
            .unwrap();
        let box_after: i64 = conn
            .query_row(
                "SELECT price_cents FROM sale_price WHERE presentation_id = ?1 AND end_date IS NULL",
                [&box_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(unit_after, 200_000);
        assert_eq!(box_after, 4_000_000);

        let _ = std::fs::remove_dir_all(&root);
    }
}
