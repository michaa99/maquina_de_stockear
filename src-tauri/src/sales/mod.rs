use std::collections::HashMap;

use rusqlite::{params_from_iter, types::Value, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::admin::AdminState;
use crate::carts;
use crate::db::Db;
use crate::error::{AppError, AppResult};
use crate::products;
use crate::util;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SalesScannerOptionDto {
    pub id: String,
    pub name: String,
    pub code: String,
    pub is_deleted: bool,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SalesListFilter {
    pub query: Option<String>,
    pub scanner_id: Option<String>,
    /// `"ALL"` | `"COMPLETED"` | `"WITH_RETURNS"` | `"CANCELLED"`
    pub status: Option<String>,
    pub date_from: Option<String>,
    pub date_to: Option<String>,
    pub page: Option<u32>,
    pub page_size: Option<u32>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SaleListItemSummaryDto {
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
pub struct SaleListItemDto {
    pub id: String,
    pub scanner_id: String,
    pub scanner_name: String,
    pub total_cents: i64,
    pub refunded_cents: i64,
    pub net_total_cents: i64,
    pub status: String,
    pub created_at: String,
    pub cancelled_at: Option<String>,
    pub item_count: usize,
    pub has_returns: bool,
    pub is_replacement_sale: bool,
    pub items_summary: Vec<SaleListItemSummaryDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost_cents: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profit_cents: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub margin_pct: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SalesPeriodSummaryDto {
    pub total_sales_count: usize,
    pub completed_count: usize,
    pub cancelled_count: usize,
    pub with_returns_count: usize,
    pub gross_sales_cents: i64,
    pub total_refunded_cents: i64,
    pub net_sales_cents: i64,
    pub average_ticket_cents: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total_cost_cents: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gross_profit_cents: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gross_margin_pct: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SalesListResultDto {
    pub items: Vec<SaleListItemDto>,
    pub summary: SalesPeriodSummaryDto,
    pub total_count: usize,
    pub page: u32,
    pub page_size: u32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SaleItemBatchSliceDto {
    pub batch_id: String,
    pub expiry_date: Option<String>,
    pub quantity: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unit_cost_cents: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slice_cost_cents: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SaleFullDetailItemDto {
    pub id: String,
    pub product_id: String,
    pub product_name: String,
    pub product_brand: Option<String>,
    pub product_barcode: Option<String>,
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
    pub has_price_override: bool,
    pub batches: Vec<SaleItemBatchSliceDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost_cents: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profit_cents: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub margin_pct: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SaleFullReturnItemDto {
    pub id: String,
    pub sale_item_id: String,
    pub product_name: String,
    pub unit_symbol: String,
    pub unit_scale: i64,
    pub batch_expiry_date: Option<String>,
    pub quantity: i64,
    pub reason: String,
    pub destination: String,
    pub refund_cents: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SaleFullReturnDto {
    pub id: String,
    pub replacement_sale_id: Option<String>,
    pub scanner_name: String,
    pub note: Option<String>,
    pub created_at: String,
    pub total_refund_cents: i64,
    pub items: Vec<SaleFullReturnItemDto>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SaleFullDetailDto {
    pub id: String,
    pub scanner_id: String,
    pub scanner_name: String,
    pub total_cents: i64,
    pub refunded_cents: i64,
    pub net_total_cents: i64,
    pub status: String,
    pub created_at: String,
    pub cancelled_at: Option<String>,
    pub replaced_from_sale_id: Option<String>,
    pub has_returns: bool,
    pub items: Vec<SaleFullDetailItemDto>,
    pub returns: Vec<SaleFullReturnDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total_cost_cents: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profit_cents: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub margin_pct: Option<f64>,
}

pub fn sales_list_scanners_svc(conn: &Connection) -> AppResult<Vec<SalesScannerOptionDto>> {
    let mut stmt = conn
        .prepare(
            "SELECT sc.id, sc.name, sc.code, sc.is_deleted
             FROM scanner sc
             WHERE sc.is_deleted = 0
                OR EXISTS(SELECT 1 FROM sale s WHERE s.scanner_id = sc.id)
             ORDER BY sc.is_deleted ASC, sc.name ASC",
        )
        .map_err(|e| AppError::db("Error al consultar scanners de ventas", e))?;

    let rows = stmt
        .query_map([], |r| {
            Ok(SalesScannerOptionDto {
                id: r.get(0)?,
                name: r.get(1)?,
                code: r.get(2)?,
                is_deleted: r.get::<_, i64>(3)? == 1,
            })
        })
        .map_err(|e| AppError::db("Error al leer scanners de ventas", e))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| AppError::db("Error al mapear scanners de ventas", e))?;

    Ok(rows)
}

pub fn sales_list_svc(
    conn: &Connection,
    filter: SalesListFilter,
    admin_unlocked: bool,
) -> AppResult<SalesListResultDto> {
    let mut clauses: Vec<String> = Vec::new();
    let mut params: Vec<Value> = Vec::new();

    if let Some(sid) = filter
        .scanner_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "ALL")
    {
        clauses.push("s.scanner_id = ?".to_string());
        params.push(Value::Text(sid.to_string()));
    }

    if let Some(status_raw) = filter
        .status
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        match status_raw.to_ascii_uppercase().as_str() {
            "ALL" => {}
            "COMPLETED" => clauses.push("s.status = 'COMPLETED'".to_string()),
            "CANCELLED" => clauses.push("s.status = 'CANCELLED'".to_string()),
            "WITH_RETURNS" => clauses.push(
                "s.status = 'COMPLETED' AND EXISTS(SELECT 1 FROM sale_return sr WHERE sr.sale_id = s.id)"
                    .to_string(),
            ),
            _ => {
                return Err(AppError::validation(
                    "Filtro de estado de venta inválido.",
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
        clauses.push("s.created_at >= ?".to_string());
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
        clauses.push("s.created_at < ?".to_string());
        params.push(Value::Text(end_utc));
    }

    let where_sql = if clauses.is_empty() {
        String::new()
    } else {
        format!("WHERE {}", clauses.join(" AND "))
    };

    let sql = format!(
        "SELECT s.id,
                s.scanner_id,
                sc.name,
                s.total_cents,
                COALESCE((
                    SELECT SUM(sri.refund_cents)
                    FROM sale_return sr
                    JOIN sale_return_item sri ON sri.return_id = sr.id
                    WHERE sr.sale_id = s.id
                ), 0) AS refunded_cents,
                s.status,
                s.created_at,
                s.cancelled_at,
                EXISTS(SELECT 1 FROM sale_return sr WHERE sr.sale_id = s.id) AS has_returns,
                EXISTS(SELECT 1 FROM sale_return sr WHERE sr.replacement_sale_id = s.id) AS is_replacement_sale
         FROM sale s
         JOIN scanner sc ON sc.id = s.scanner_id
         {where_sql}
         ORDER BY s.created_at DESC, s.id DESC"
    );

    struct RawSaleHeader {
        id: String,
        scanner_id: String,
        scanner_name: String,
        total_cents: i64,
        refunded_cents: i64,
        status: String,
        created_at: String,
        cancelled_at: Option<String>,
        has_returns: bool,
        is_replacement_sale: bool,
    }

    let headers: Vec<RawSaleHeader> = {
        let mut stmt = conn
            .prepare(&sql)
            .map_err(|e| AppError::db("Error al consultar historial de ventas", e))?;
        stmt.query_map(params_from_iter(params.iter()), |r| {
            Ok(RawSaleHeader {
                id: r.get(0)?,
                scanner_id: r.get(1)?,
                scanner_name: r.get(2)?,
                total_cents: r.get(3)?,
                refunded_cents: r.get(4)?,
                status: r.get(5)?,
                created_at: r.get(6)?,
                cancelled_at: r.get(7)?,
                has_returns: r.get::<_, i64>(8)? == 1,
                is_replacement_sale: r.get::<_, i64>(9)? == 1,
            })
        })
        .map_err(|e| AppError::db("Error al leer historial de ventas", e))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| AppError::db("Error al mapear historial de ventas", e))?
    };

    struct RawSaleItem {
        sale_id: String,
        product_name: String,
        product_brand: Option<String>,
        product_barcode: Option<String>,
        pres_barcode: Option<String>,
        presentation_name: String,
        units_per_pack: i64,
        pack_count: i64,
        quantity: i64,
        unit_symbol: String,
        unit_scale: i64,
        charged_price_cents: i64,
    }

    let mut items_by_sale: HashMap<String, Vec<RawSaleItem>> = HashMap::new();
    {
        let mut item_stmt = conn
            .prepare(
                "SELECT si.sale_id,
                        p.name,
                        p.brand,
                        p.barcode,
                        pp.barcode,
                        pp.name,
                        pp.units_per_pack,
                        si.pack_count,
                        si.quantity,
                        u.symbol,
                        u.scale,
                        si.charged_price_cents
                 FROM sale_item si
                 JOIN product p ON p.id = si.product_id
                 JOIN product_presentation pp ON pp.id = si.presentation_id
                 JOIN unit u ON u.id = p.unit_id
                 ORDER BY si.rowid ASC",
            )
            .map_err(|e| AppError::db("Error al consultar ítems de ventas", e))?;
        let item_rows = item_stmt
            .query_map([], |r| {
                Ok(RawSaleItem {
                    sale_id: r.get(0)?,
                    product_name: r.get(1)?,
                    product_brand: r.get(2)?,
                    product_barcode: r.get(3)?,
                    pres_barcode: r.get(4)?,
                    presentation_name: r.get(5)?,
                    units_per_pack: r.get(6)?,
                    pack_count: r.get(7)?,
                    quantity: r.get(8)?,
                    unit_symbol: r.get(9)?,
                    unit_scale: r.get(10)?,
                    charged_price_cents: r.get(11)?,
                })
            })
            .map_err(|e| AppError::db("Error al leer ítems de ventas", e))?;
        for row in item_rows {
            let it = row.map_err(|e| AppError::db("Error al mapear ítem de venta", e))?;
            items_by_sale
                .entry(it.sale_id.clone())
                .or_default()
                .push(it);
        }
    }

    let mut cost_by_sale: HashMap<String, i64> = HashMap::new();
    if admin_unlocked {
        let mut cost_stmt = conn
            .prepare(
                "SELECT si.sale_id, sib.quantity, sib.unit_cost_mcents
                 FROM sale_item_batch sib
                 JOIN sale_item si ON si.id = sib.sale_item_id",
            )
            .map_err(|e| AppError::db("Error al consultar costos de ventas", e))?;
        let cost_rows = cost_stmt
            .query_map([], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?))
            })
            .map_err(|e| AppError::db("Error al leer costos de ventas", e))?;
        for row in cost_rows {
            let (sale_id, qty, mcents) =
                row.map_err(|e| AppError::db("Error al mapear costo de venta", e))?;
            let slice = util::compute_slice_cost_cents(qty, mcents);
            *cost_by_sale.entry(sale_id).or_insert(0) += slice;
        }
    }

    let raw_query = filter.query.unwrap_or_default();
    let norm_query = util::normalize_search_text(&raw_query);
    let norm_bc = util::normalize_barcode(&raw_query);
    let has_query = !norm_query.is_empty();
    let has_bc = !norm_bc.is_empty();

    let mut matched: Vec<SaleListItemDto> = Vec::new();
    let mut completed_count: usize = 0;
    let mut cancelled_count: usize = 0;
    let mut with_returns_count: usize = 0;
    let mut gross_sales_cents: i64 = 0;
    let mut total_refunded_cents: i64 = 0;
    let mut total_cost_cents_acc: i64 = 0;

    for h in headers {
        let raw_items = items_by_sale.remove(&h.id).unwrap_or_default();

        if has_query {
            let id_match = h.id.to_lowercase().contains(&norm_query);
            let item_match = raw_items.iter().any(|it| {
                let name_ok = util::normalize_search_text(&it.product_name).contains(&norm_query);
                let brand_ok = it
                    .product_brand
                    .as_deref()
                    .is_some_and(|b| util::normalize_search_text(b).contains(&norm_query));
                let prod_bc_ok = it.product_barcode.as_deref().is_some_and(|bc| {
                    bc.to_lowercase().contains(&norm_query)
                        || (has_bc && util::normalize_barcode(bc) == norm_bc)
                });
                let pres_bc_ok = it.pres_barcode.as_deref().is_some_and(|bc| {
                    bc.to_lowercase().contains(&norm_query)
                        || (has_bc && util::normalize_barcode(bc) == norm_bc)
                });
                name_ok || brand_ok || prod_bc_ok || pres_bc_ok
            });
            if !id_match && !item_match {
                continue;
            }
        }

        let net_total_cents = (h.total_cents - h.refunded_cents).max(0);
        let sale_cost_opt = if admin_unlocked {
            Some(*cost_by_sale.get(&h.id).unwrap_or(&0))
        } else {
            None
        };
        let profit_opt = sale_cost_opt.map(|c| h.total_cents - c);
        let margin_opt =
            sale_cost_opt.and_then(|c| products::compute_margin_pct(h.total_cents, c));

        if h.status == "CANCELLED" {
            cancelled_count += 1;
        } else {
            completed_count += 1;
            if h.has_returns {
                with_returns_count += 1;
            }
            gross_sales_cents = gross_sales_cents.saturating_add(h.total_cents);
            total_refunded_cents = total_refunded_cents.saturating_add(h.refunded_cents);
            if let Some(c) = sale_cost_opt {
                total_cost_cents_acc = total_cost_cents_acc.saturating_add(c);
            }
        }

        let item_count = raw_items.len();
        let items_summary = raw_items
            .into_iter()
            .map(|it| SaleListItemSummaryDto {
                product_name: it.product_name,
                presentation_name: it.presentation_name,
                units_per_pack: it.units_per_pack,
                pack_count: it.pack_count,
                quantity: it.quantity,
                unit_symbol: it.unit_symbol,
                unit_scale: it.unit_scale,
                charged_price_cents: it.charged_price_cents,
            })
            .collect();

        matched.push(SaleListItemDto {
            id: h.id,
            scanner_id: h.scanner_id,
            scanner_name: h.scanner_name,
            total_cents: h.total_cents,
            refunded_cents: h.refunded_cents,
            net_total_cents,
            status: h.status,
            created_at: h.created_at,
            cancelled_at: h.cancelled_at,
            item_count,
            has_returns: h.has_returns,
            is_replacement_sale: h.is_replacement_sale,
            items_summary,
            cost_cents: sale_cost_opt,
            profit_cents: profit_opt,
            margin_pct: margin_opt,
        });
    }

    let total_count = matched.len();
    let net_sales_cents = (gross_sales_cents - total_refunded_cents).max(0);
    let average_ticket_cents = if completed_count > 0 {
        ((gross_sales_cents as i128 + (completed_count as i128) / 2) / (completed_count as i128))
            as i64
    } else {
        0
    };

    let summary = SalesPeriodSummaryDto {
        total_sales_count: total_count,
        completed_count,
        cancelled_count,
        with_returns_count,
        gross_sales_cents,
        total_refunded_cents,
        net_sales_cents,
        average_ticket_cents,
        total_cost_cents: if admin_unlocked {
            Some(total_cost_cents_acc)
        } else {
            None
        },
        gross_profit_cents: if admin_unlocked {
            Some(gross_sales_cents - total_cost_cents_acc)
        } else {
            None
        },
        gross_margin_pct: if admin_unlocked {
            products::compute_margin_pct(gross_sales_cents, total_cost_cents_acc)
        } else {
            None
        },
    };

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

    Ok(SalesListResultDto {
        items,
        summary,
        total_count,
        page,
        page_size,
    })
}

pub fn sales_get_detail_svc(
    conn: &Connection,
    sale_id: &str,
    admin_unlocked: bool,
) -> AppResult<SaleFullDetailDto> {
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
        .map_err(|e| AppError::db("Error al consultar detalle de venta", e))?;

    let (id, scanner_id, scanner_name, total_cents, status, created_at, cancelled_at) =
        header.ok_or_else(|| AppError::validation("La venta indicada no existe."))?;

    let replaced_from_sale_id: Option<String> = conn
        .query_row(
            "SELECT sale_id FROM sale_return WHERE replacement_sale_id = ?1 LIMIT 1",
            [sale_id],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| AppError::db("Error al consultar origen de cambio", e))?;

    // Load FEFO batch slices per sale_item
    let mut slices_by_item: HashMap<String, Vec<(SaleItemBatchSliceDto, i64)>> = HashMap::new();
    {
        let mut slice_stmt = conn
            .prepare(
                "SELECT sib.sale_item_id,
                        sib.batch_id,
                        b.expiry_date,
                        sib.quantity,
                        sib.unit_cost_mcents,
                        u.scale
                 FROM sale_item_batch sib
                 JOIN sale_item si ON si.id = sib.sale_item_id
                 JOIN batch b ON b.id = sib.batch_id
                 JOIN product p ON p.id = si.product_id
                 JOIN unit u ON u.id = p.unit_id
                 WHERE si.sale_id = ?1
                 ORDER BY b.expiry_date IS NULL ASC, b.expiry_date ASC, b.received_at ASC",
            )
            .map_err(|e| AppError::db("Error al consultar lotes de la venta", e))?;
        let slice_rows = slice_stmt
            .query_map([sale_id], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, Option<String>>(2)?,
                    r.get::<_, i64>(3)?,
                    r.get::<_, i64>(4)?,
                    r.get::<_, i64>(5)?,
                ))
            })
            .map_err(|e| AppError::db("Error al leer lotes de la venta", e))?;
        for row in slice_rows {
            let (item_id, batch_id, expiry_date, qty, unit_cost_mcents, unit_scale) =
                row.map_err(|e| AppError::db("Error al mapear lote de venta", e))?;
            let slice_cost = util::compute_slice_cost_cents(qty, unit_cost_mcents);
            slices_by_item.entry(item_id).or_default().push((
                SaleItemBatchSliceDto {
                    batch_id,
                    expiry_date,
                    quantity: qty,
                    unit_cost_cents: if admin_unlocked {
                        Some(util::unit_cost_mcents_to_sale_unit_cents(
                            unit_cost_mcents,
                            unit_scale,
                        ))
                    } else {
                        None
                    },
                    slice_cost_cents: if admin_unlocked {
                        Some(slice_cost)
                    } else {
                        None
                    },
                },
                slice_cost,
            ));
        }
    }

    let mut total_cost_acc: i64 = 0;
    let items: Vec<SaleFullDetailItemDto> = {
        let mut item_stmt = conn
            .prepare(
                "SELECT si.id,
                        si.product_id,
                        p.name,
                        p.brand,
                        p.barcode,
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
            .map_err(|e| AppError::db("Error al consultar ítems de la venta", e))?;

        let raw_items = item_stmt
            .query_map([sale_id], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, Option<String>>(3)?,
                    r.get::<_, Option<String>>(4)?,
                    r.get::<_, String>(5)?,
                    r.get::<_, String>(6)?,
                    r.get::<_, i64>(7)?,
                    r.get::<_, i64>(8)?,
                    r.get::<_, String>(9)?,
                    r.get::<_, String>(10)?,
                    r.get::<_, i64>(11)?,
                    r.get::<_, i64>(12)?,
                    r.get::<_, i64>(13)?,
                    r.get::<_, i64>(14)?,
                    r.get::<_, i64>(15)?,
                ))
            })
            .map_err(|e| AppError::db("Error al leer ítems de la venta", e))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| AppError::db("Error al mapear ítems de la venta", e))?;

        raw_items
            .into_iter()
            .map(
                |(
                    item_id,
                    product_id,
                    product_name,
                    product_brand,
                    product_barcode,
                    presentation_id,
                    presentation_name,
                    units_per_pack,
                    pack_count,
                    unit_code,
                    unit_symbol,
                    unit_scale,
                    quantity,
                    returned_quantity,
                    list_price_cents,
                    charged_price_cents,
                )| {
                    let subtotal_cents = carts::compute_sale_line_total_cents(
                        pack_count,
                        quantity,
                        charged_price_cents,
                        unit_scale,
                    );
                    let raw_slices = slices_by_item.remove(&item_id).unwrap_or_default();
                    let item_cost: i64 = raw_slices.iter().map(|(_, c)| *c).sum();
                    if admin_unlocked {
                        total_cost_acc = total_cost_acc.saturating_add(item_cost);
                    }
                    let batches = raw_slices.into_iter().map(|(dto, _)| dto).collect();

                    SaleFullDetailItemDto {
                        id: item_id,
                        product_id,
                        product_name,
                        product_brand,
                        product_barcode,
                        presentation_id,
                        presentation_name,
                        units_per_pack,
                        pack_count,
                        unit_code,
                        unit_symbol,
                        unit_scale,
                        quantity,
                        returned_quantity,
                        list_price_cents,
                        charged_price_cents,
                        subtotal_cents,
                        has_price_override: charged_price_cents != list_price_cents,
                        batches,
                        cost_cents: if admin_unlocked {
                            Some(item_cost)
                        } else {
                            None
                        },
                        profit_cents: if admin_unlocked {
                            Some(subtotal_cents - item_cost)
                        } else {
                            None
                        },
                        margin_pct: if admin_unlocked {
                            products::compute_margin_pct(subtotal_cents, item_cost)
                        } else {
                            None
                        },
                    }
                },
            )
            .collect()
    };

    // Load returns and their items
    let mut ret_items_by_ret: HashMap<String, Vec<SaleFullReturnItemDto>> = HashMap::new();
    {
        let mut ri_stmt = conn
            .prepare(
                "SELECT sri.id,
                        sri.return_id,
                        sri.sale_item_id,
                        p.name,
                        u.symbol,
                        u.scale,
                        b.expiry_date,
                        sri.quantity,
                        sri.reason,
                        sri.destination,
                        sri.refund_cents
                 FROM sale_return_item sri
                 JOIN sale_return sr ON sr.id = sri.return_id
                 JOIN sale_item si ON si.id = sri.sale_item_id
                 JOIN product p ON p.id = si.product_id
                 JOIN unit u ON u.id = p.unit_id
                 LEFT JOIN batch b ON b.id = sri.batch_id
                 WHERE sr.sale_id = ?1
                 ORDER BY sri.rowid ASC",
            )
            .map_err(|e| AppError::db("Error al consultar ítems devueltos", e))?;
        let ri_rows = ri_stmt
            .query_map([sale_id], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, i64>(5)?,
                    r.get::<_, Option<String>>(6)?,
                    r.get::<_, i64>(7)?,
                    r.get::<_, String>(8)?,
                    r.get::<_, String>(9)?,
                    r.get::<_, i64>(10)?,
                ))
            })
            .map_err(|e| AppError::db("Error al leer ítems devueltos", e))?;
        for row in ri_rows {
            let (
                rid,
                return_id,
                sale_item_id,
                product_name,
                unit_symbol,
                unit_scale,
                batch_expiry_date,
                quantity,
                reason,
                destination,
                refund_cents,
            ) = row.map_err(|e| AppError::db("Error al mapear ítem devuelto", e))?;
            ret_items_by_ret
                .entry(return_id)
                .or_default()
                .push(SaleFullReturnItemDto {
                    id: rid,
                    sale_item_id,
                    product_name,
                    unit_symbol,
                    unit_scale,
                    batch_expiry_date,
                    quantity,
                    reason,
                    destination,
                    refund_cents,
                });
        }
    }

    let returns: Vec<SaleFullReturnDto> = {
        let mut ret_stmt = conn
            .prepare(
                "SELECT sr.id, sr.replacement_sale_id, sc.name, sr.note, sr.created_at
                 FROM sale_return sr
                 JOIN scanner sc ON sc.id = sr.scanner_id
                 WHERE sr.sale_id = ?1
                 ORDER BY sr.created_at DESC, sr.id DESC",
            )
            .map_err(|e| AppError::db("Error al consultar devoluciones de la venta", e))?;
        let raw_rets = ret_stmt
            .query_map([sale_id], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, Option<String>>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, Option<String>>(3)?,
                    r.get::<_, String>(4)?,
                ))
            })
            .map_err(|e| AppError::db("Error al leer devoluciones de la venta", e))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| AppError::db("Error al mapear devoluciones de la venta", e))?;

        raw_rets
            .into_iter()
            .map(|(rid, replacement_sale_id, sc_name, note, ret_created_at)| {
                let r_items = ret_items_by_ret.remove(&rid).unwrap_or_default();
                let total_refund_cents: i64 = r_items.iter().map(|i| i.refund_cents).sum();
                SaleFullReturnDto {
                    id: rid,
                    replacement_sale_id,
                    scanner_name: sc_name,
                    note,
                    created_at: ret_created_at,
                    total_refund_cents,
                    items: r_items,
                }
            })
            .collect()
    };

    let refunded_cents: i64 = returns.iter().map(|r| r.total_refund_cents).sum();
    let net_total_cents = (total_cents - refunded_cents).max(0);
    let has_returns = !returns.is_empty();

    Ok(SaleFullDetailDto {
        id,
        scanner_id,
        scanner_name,
        total_cents,
        refunded_cents,
        net_total_cents,
        status,
        created_at,
        cancelled_at,
        replaced_from_sale_id,
        has_returns,
        items,
        returns,
        total_cost_cents: if admin_unlocked {
            Some(total_cost_acc)
        } else {
            None
        },
        profit_cents: if admin_unlocked {
            Some(total_cents - total_cost_acc)
        } else {
            None
        },
        margin_pct: if admin_unlocked {
            products::compute_margin_pct(total_cents, total_cost_acc)
        } else {
            None
        },
    })
}

#[tauri::command]
pub fn sales_list_scanners(db: State<'_, Db>) -> AppResult<Vec<SalesScannerOptionDto>> {
    let conn = db
        .0
        .lock()
        .map_err(|_| AppError::new("DB_ERROR", "No se pudo bloquear la base de datos."))?;
    sales_list_scanners_svc(&conn)
}

#[tauri::command]
pub fn sales_list(
    db: State<'_, Db>,
    admin: State<'_, AdminState>,
    filter: SalesListFilter,
) -> AppResult<SalesListResultDto> {
    let conn = db
        .0
        .lock()
        .map_err(|_| AppError::new("DB_ERROR", "No se pudo bloquear la base de datos."))?;
    let unlocked = admin.is_unlocked();
    let res = sales_list_svc(&conn, filter, unlocked)?;
    if unlocked {
        admin.touch_on_success(&conn);
    }
    Ok(res)
}

#[tauri::command]
pub fn sales_get_detail(
    db: State<'_, Db>,
    admin: State<'_, AdminState>,
    sale_id: String,
) -> AppResult<SaleFullDetailDto> {
    let conn = db
        .0
        .lock()
        .map_err(|_| AppError::new("DB_ERROR", "No se pudo bloquear la base de datos."))?;
    let unlocked = admin.is_unlocked();
    let res = sales_get_detail_svc(&conn, &sale_id, unlocked)?;
    if unlocked {
        admin.touch_on_success(&conn);
    }
    Ok(res)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;

    fn seed_sales(conn: &Connection) -> String {
        let today = db::today_local_iso(conn).unwrap();
        let now = db::now_utc_iso(conn).unwrap();
        let uid: String = conn
            .query_row("SELECT id FROM unit WHERE code = 'UNIT'", [], |r| r.get(0))
            .unwrap();

        // Scanners: sc1 active, sc2 deleted WITH sale, sc3 deleted WITHOUT sale
        conn.execute(
            "INSERT INTO scanner (id, name, code, is_deleted, created_at) VALUES ('sc1', 'Caja 1', 'C1', 0, ?1)",
            [&now],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO scanner (id, name, code, is_deleted, created_at) VALUES ('sc2', 'Viejo', 'C2', 1, ?1)",
            [&now],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO scanner (id, name, code, is_deleted, created_at) VALUES ('sc3', 'SinUso', 'C3', 1, ?1)",
            [&now],
        )
        .unwrap();

        // Products
        conn.execute(
            "INSERT INTO product (id, name, brand, barcode, unit_id, is_perishable, min_stock, created_at, updated_at)
             VALUES ('p1', 'Coca Cola 2L', 'Coca-Cola', '007790895', ?1, 1, 0, ?2, ?2)",
            (&uid, &now),
        )
        .unwrap();
        conn.execute(
            "INSERT INTO product_presentation (id, product_id, name, units_per_pack, is_base, created_at)
             VALUES ('pr1', 'p1', 'Unidad', 1, 1, ?1)",
            [&now],
        )
        .unwrap();

        // Two batches for FEFO split
        conn.execute(
            "INSERT INTO batch (id, product_id, expiry_date, quantity, unit_cost_mcents, received_at)
             VALUES ('b1', 'p1', '2027-01-10', 10, 100_000, '2026-01-01T00:00:00Z')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO batch (id, product_id, expiry_date, quantity, unit_cost_mcents, received_at)
             VALUES ('b2', 'p1', '2027-03-10', 10, 120_000, '2026-01-02T00:00:00Z')",
            [],
        )
        .unwrap();

        // Sale 1 (completed, with price override and return + replacement sale 3)
        conn.execute(
            "INSERT INTO sale (id, scanner_id, total_cents, status, created_at)
             VALUES ('sale-0001', 'sc1', 3600, 'COMPLETED', ?1)",
            [&now],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO sale_item (id, sale_id, product_id, presentation_id, pack_count, quantity, list_price_cents, charged_price_cents)
             VALUES ('si1', 'sale-0001', 'p1', 'pr1', 2, 2, 2000, 1800)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO sale_item_batch (sale_item_id, batch_id, quantity, unit_cost_mcents)
             VALUES ('si1', 'b1', 1, 100_000), ('si1', 'b2', 1, 120_000)",
            [],
        )
        .unwrap();

        // Sale 2 (cancelled, on deleted scanner sc2)
        conn.execute(
            "INSERT INTO sale (id, scanner_id, total_cents, status, created_at, cancelled_at)
             VALUES ('sale-0002', 'sc2', 2000, 'CANCELLED', ?1, ?1)",
            [&now],
        )
        .unwrap();

        // Sale 3 (replacement sale from return on sale-0001)
        conn.execute(
            "INSERT INTO sale (id, scanner_id, total_cents, status, created_at)
             VALUES ('sale-0003', 'sc1', 2000, 'COMPLETED', ?1)",
            [&now],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO sale_item (id, sale_id, product_id, presentation_id, pack_count, quantity, list_price_cents, charged_price_cents)
             VALUES ('si3', 'sale-0003', 'p1', 'pr1', 1, 1, 2000, 2000)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO sale_item_batch (sale_item_id, batch_id, quantity, unit_cost_mcents)
             VALUES ('si3', 'b2', 1, 120_000)",
            [],
        )
        .unwrap();

        // Return on sale-0001 referencing replacement sale-0003
        conn.execute(
            "INSERT INTO sale_return (id, sale_id, replacement_sale_id, scanner_id, note, created_at)
             VALUES ('ret-1', 'sale-0001', 'sale-0003', 'sc1', 'Cambio por sabor', ?1)",
            [&now],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO sale_return_item (id, return_id, sale_item_id, batch_id, quantity, reason, destination, refund_cents)
             VALUES ('ri-1', 'ret-1', 'si1', 'b1', 1, 'EXCHANGE', 'RESTOCK', 1800)",
            [],
        )
        .unwrap();

        today
    }

    #[test]
    fn scanners_list_includes_archived_with_sales_only() {
        let db = Db::open_in_memory().unwrap();
        let conn = db.0.lock().unwrap();
        seed_sales(&conn);

        let scanners = sales_list_scanners_svc(&conn).unwrap();
        let ids: Vec<&str> = scanners.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, vec!["sc1", "sc2"]);
        assert!(!scanners[0].is_deleted);
        assert!(scanners[1].is_deleted);
    }

    #[test]
    fn sales_list_filters_summarizes_and_gates_costs_on_admin() {
        let db = Db::open_in_memory().unwrap();
        let conn = db.0.lock().unwrap();
        let today = seed_sales(&conn);

        // All sales locked -> costs omitted
        let locked = sales_list_svc(
            &conn,
            SalesListFilter {
                date_from: Some(today.clone()),
                date_to: Some(today.clone()),
                ..Default::default()
            },
            false,
        )
        .unwrap();
        assert_eq!(locked.total_count, 3);
        assert_eq!(locked.summary.completed_count, 2);
        assert_eq!(locked.summary.cancelled_count, 1);
        assert_eq!(locked.summary.with_returns_count, 1);
        assert_eq!(locked.summary.gross_sales_cents, 5600);
        assert_eq!(locked.summary.total_refunded_cents, 1800);
        assert_eq!(locked.summary.net_sales_cents, 3800);
        assert_eq!(locked.summary.average_ticket_cents, 2800);
        assert_eq!(locked.summary.total_cost_cents, None);
        assert_eq!(locked.summary.gross_margin_pct, None);
        assert!(locked.items.iter().all(|i| i.cost_cents.is_none()));

        // Unlocked: costs = (100+120) + 120 = 340 cents
        let unlocked = sales_list_svc(
            &conn,
            SalesListFilter {
                status: Some("COMPLETED".into()),
                query: Some("7790895".into()),
                ..Default::default()
            },
            true,
        )
        .unwrap();
        assert_eq!(unlocked.total_count, 2);
        assert_eq!(unlocked.summary.total_cost_cents, Some(340));
        assert_eq!(unlocked.summary.gross_profit_cents, Some(5260));
        assert!(unlocked.summary.gross_margin_pct.is_some());

        // WITH_RETURNS filter
        let with_ret = sales_list_svc(
            &conn,
            SalesListFilter {
                status: Some("WITH_RETURNS".into()),
                ..Default::default()
            },
            false,
        )
        .unwrap();
        assert_eq!(with_ret.total_count, 1);
        assert_eq!(with_ret.items[0].id, "sale-0001");

        // CANCELLED on deleted scanner
        let cancelled = sales_list_svc(
            &conn,
            SalesListFilter {
                status: Some("CANCELLED".into()),
                scanner_id: Some("sc2".into()),
                ..Default::default()
            },
            false,
        )
        .unwrap();
        assert_eq!(cancelled.total_count, 1);
        assert_eq!(cancelled.items[0].scanner_name, "Viejo");
    }

    #[test]
    fn sale_detail_returns_fefo_batches_override_replacement_and_gates_cost() {
        let db = Db::open_in_memory().unwrap();
        let conn = db.0.lock().unwrap();
        seed_sales(&conn);

        let locked = sales_get_detail_svc(&conn, "sale-0001", false).unwrap();
        assert_eq!(locked.items.len(), 1);
        assert!(locked.items[0].has_price_override);
        assert_eq!(locked.items[0].batches.len(), 2);
        assert_eq!(
            locked.items[0].batches[0].expiry_date.as_deref(),
            Some("2027-01-10")
        );
        assert_eq!(locked.items[0].batches[0].slice_cost_cents, None);
        assert_eq!(locked.returns.len(), 1);
        assert_eq!(
            locked.returns[0].replacement_sale_id.as_deref(),
            Some("sale-0003")
        );
        assert_eq!(locked.total_cost_cents, None);

        let unlocked = sales_get_detail_svc(&conn, "sale-0001", true).unwrap();
        assert_eq!(unlocked.total_cost_cents, Some(220));
        assert_eq!(unlocked.profit_cents, Some(3380));
        assert_eq!(unlocked.items[0].batches[0].slice_cost_cents, Some(100));
        assert_eq!(unlocked.items[0].batches[1].slice_cost_cents, Some(120));

        // Replacement sale points back to original
        let repl = sales_get_detail_svc(&conn, "sale-0003", false).unwrap();
        assert_eq!(repl.replaced_from_sale_id.as_deref(), Some("sale-0001"));
    }
}
