use std::collections::{BTreeMap, HashMap, HashSet};

use rusqlite::{params_from_iter, types::Value, Connection};
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::admin::AdminState;
use crate::carts;
use crate::db::Db;
use crate::error::{AppError, AppResult};
use crate::products;
use crate::util;

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct FinanceFilter {
    pub date_from: Option<String>,
    pub date_to: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FinancePnlDto {
    pub sales_count: usize,
    pub cancelled_sales_count: usize,
    pub returns_count: usize,
    pub average_ticket_cents: i64,
    pub gross_sales_cents: i64,
    pub refunds_cents: i64,
    pub net_sales_cents: i64,
    pub gross_cogs_cents: i64,
    pub restocked_returns_cost_cents: i64,
    pub net_cogs_cents: i64,
    pub gross_profit_cents: i64,
    pub gross_margin_pct: Option<f64>,
    pub waste_expired_cents: i64,
    pub waste_damaged_cents: i64,
    pub total_waste_cents: i64,
    pub return_discard_cost_cents: i64,
    pub adjustments_net_cents: i64,
    pub operating_result_cents: i64,
    pub purchases_count: usize,
    pub purchases_total_cents: i64,
    pub current_inventory_valuation_cents: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FinanceDailyPointDto {
    pub date: String,
    pub sales_count: usize,
    pub net_sales_cents: i64,
    pub net_cogs_cents: i64,
    pub gross_profit_cents: i64,
    pub waste_cents: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FinanceProductRankDto {
    pub product_id: String,
    pub product_name: String,
    pub product_brand: Option<String>,
    pub unit_symbol: String,
    pub unit_scale: i64,
    pub quantity_sold: i64,
    pub revenue_cents: i64,
    pub cogs_cents: i64,
    pub profit_cents: i64,
    pub margin_pct: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FinanceWasteItemDto {
    pub product_id: String,
    pub product_name: String,
    pub unit_symbol: String,
    pub unit_scale: i64,
    pub expired_qty: i64,
    pub expired_cost_cents: i64,
    pub damaged_qty: i64,
    pub damaged_cost_cents: i64,
    pub total_waste_cost_cents: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FinanceSupplierSpendDto {
    pub supplier_id: String,
    pub supplier_name: String,
    pub purchases_count: usize,
    pub total_cents: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FinanceOverviewDto {
    pub pnl: FinancePnlDto,
    pub daily_series: Vec<FinanceDailyPointDto>,
    pub product_profitability: Vec<FinanceProductRankDto>,
    pub waste_by_product: Vec<FinanceWasteItemDto>,
    pub purchases_by_supplier: Vec<FinanceSupplierSpendDto>,
}

fn build_utc_bounds(
    conn: &Connection,
    date_from: Option<&str>,
    date_to: Option<&str>,
) -> AppResult<(Option<String>, Option<String>)> {
    let start_utc = match date_from.map(str::trim).filter(|s| !s.is_empty()) {
        Some(df) => {
            util::validate_iso_date_format(df)?;
            let s: String = conn
                .query_row(
                    "SELECT strftime('%Y-%m-%dT%H:%M:%SZ', ?1 || ' 00:00:00', 'utc')",
                    [df],
                    |r| r.get(0),
                )
                .map_err(|e| AppError::db("Error al convertir fecha desde", e))?;
            Some(s)
        }
        None => None,
    };

    let end_utc = match date_to.map(str::trim).filter(|s| !s.is_empty()) {
        Some(dt) => {
            util::validate_iso_date_format(dt)?;
            let s: String = conn
                .query_row(
                    "SELECT strftime('%Y-%m-%dT%H:%M:%SZ', date(?1, '+1 day') || ' 00:00:00', 'utc')",
                    [dt],
                    |r| r.get(0),
                )
                .map_err(|e| AppError::db("Error al convertir fecha hasta", e))?;
            Some(s)
        }
        None => None,
    };

    Ok((start_utc, end_utc))
}

fn push_ts_range(col: &str, start_utc: &Option<String>, end_utc: &Option<String>, clauses: &mut Vec<String>, params: &mut Vec<Value>) {
    if let Some(s) = start_utc {
        clauses.push(format!("{col} >= ?"));
        params.push(Value::Text(s.clone()));
    }
    if let Some(e) = end_utc {
        clauses.push(format!("{col} < ?"));
        params.push(Value::Text(e.clone()));
    }
}

#[derive(Default)]
struct DailyAcc {
    sales_count: usize,
    net_sales_cents: i64,
    net_cogs_cents: i64,
    waste_cents: i64,
}

pub fn finance_overview_svc(
    conn: &Connection,
    filter: FinanceFilter,
    admin_unlocked: bool,
) -> AppResult<FinanceOverviewDto> {
    if !admin_unlocked {
        return Err(AppError::admin_required());
    }

    let clean_from = filter
        .date_from
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let clean_to = filter
        .date_to
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    let (start_utc, end_utc) = build_utc_bounds(conn, clean_from.as_deref(), clean_to.as_deref())?;

    let mut daily: BTreeMap<String, DailyAcc> = BTreeMap::new();

    // 1. Sales in period
    let mut sales_count: usize = 0;
    let mut cancelled_sales_count: usize = 0;
    let mut gross_sales_cents: i64 = 0;
    {
        let mut clauses = Vec::new();
        let mut params = Vec::new();
        push_ts_range("s.created_at", &start_utc, &end_utc, &mut clauses, &mut params);
        let where_sql = if clauses.is_empty() {
            String::new()
        } else {
            format!("WHERE {}", clauses.join(" AND "))
        };
        let sql = format!(
            "SELECT s.status, s.total_cents, date(s.created_at, 'localtime')
             FROM sale s
             {where_sql}"
        );
        let mut stmt = conn
            .prepare(&sql)
            .map_err(|e| AppError::db("Error al consultar ventas de finanzas", e))?;
        let rows = stmt
            .query_map(params_from_iter(params.iter()), |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, String>(2)?,
                ))
            })
            .map_err(|e| AppError::db("Error al leer ventas de finanzas", e))?;
        for row in rows {
            let (status, total, local_day) =
                row.map_err(|e| AppError::db("Error al mapear venta de finanzas", e))?;
            if status == "CANCELLED" {
                cancelled_sales_count += 1;
            } else {
                sales_count += 1;
                gross_sales_cents = gross_sales_cents.saturating_add(total);
                let d = daily.entry(local_day).or_default();
                d.sales_count += 1;
                d.net_sales_cents = d.net_sales_cents.saturating_add(total);
            }
        }
    }

    // 2. Sale items & exact FEFO COGS for COMPLETED sales in period
    let mut gross_cogs_cents: i64 = 0;
    struct ProdAcc {
        product_name: String,
        product_brand: Option<String>,
        unit_symbol: String,
        unit_scale: i64,
        quantity_sold: i64,
        revenue_cents: i64,
        cogs_cents: i64,
    }
    let mut prod_map: HashMap<String, ProdAcc> = HashMap::new();
    {
        let mut clauses = vec!["s.status = 'COMPLETED'".to_string()];
        let mut params = Vec::new();
        push_ts_range("s.created_at", &start_utc, &end_utc, &mut clauses, &mut params);
        let where_sql = format!("WHERE {}", clauses.join(" AND "));

        let sql_items = format!(
            "SELECT si.product_id,
                    p.name,
                    p.brand,
                    u.symbol,
                    u.scale,
                    si.pack_count,
                    si.quantity,
                    si.charged_price_cents
             FROM sale_item si
             JOIN sale s ON s.id = si.sale_id
             JOIN product p ON p.id = si.product_id
             JOIN unit u ON u.id = p.unit_id
             {where_sql}"
        );
        let mut stmt = conn
            .prepare(&sql_items)
            .map_err(|e| AppError::db("Error al consultar ítems vendidos", e))?;
        let rows = stmt
            .query_map(params_from_iter(params.iter()), |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, Option<String>>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, i64>(4)?,
                    r.get::<_, i64>(5)?,
                    r.get::<_, i64>(6)?,
                    r.get::<_, i64>(7)?,
                ))
            })
            .map_err(|e| AppError::db("Error al leer ítems vendidos", e))?;
        for row in rows {
            let (pid, pname, pbrand, usym, uscale, pack_count, qty, charged) =
                row.map_err(|e| AppError::db("Error al mapear ítem vendido", e))?;
            let rev = carts::compute_sale_line_total_cents(pack_count, qty, charged, uscale);
            let entry = prod_map.entry(pid).or_insert(ProdAcc {
                product_name: pname,
                product_brand: pbrand,
                unit_symbol: usym,
                unit_scale: uscale,
                quantity_sold: 0,
                revenue_cents: 0,
                cogs_cents: 0,
            });
            entry.quantity_sold = entry.quantity_sold.saturating_add(qty);
            entry.revenue_cents = entry.revenue_cents.saturating_add(rev);
        }

        let sql_cogs = format!(
            "SELECT si.product_id,
                    sib.quantity,
                    sib.unit_cost_mcents,
                    date(s.created_at, 'localtime')
             FROM sale_item_batch sib
             JOIN sale_item si ON si.id = sib.sale_item_id
             JOIN sale s ON s.id = si.sale_id
             {where_sql}"
        );
        let mut cstmt = conn
            .prepare(&sql_cogs)
            .map_err(|e| AppError::db("Error al consultar costo FEFO de ventas", e))?;
        let crows = cstmt
            .query_map(params_from_iter(params.iter()), |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, String>(3)?,
                ))
            })
            .map_err(|e| AppError::db("Error al leer costo FEFO de ventas", e))?;
        for row in crows {
            let (pid, qty, mcents, local_day) =
                row.map_err(|e| AppError::db("Error al mapear costo FEFO", e))?;
            let slice = util::compute_slice_cost_cents(qty, mcents);
            gross_cogs_cents = gross_cogs_cents.saturating_add(slice);
            let d = daily.entry(local_day).or_default();
            d.net_cogs_cents = d.net_cogs_cents.saturating_add(slice);
            if let Some(entry) = prod_map.get_mut(&pid) {
                entry.cogs_cents = entry.cogs_cents.saturating_add(slice);
            }
        }
    }

    // 3. Returns in period (for COMPLETED sales)
    let mut return_ids: HashSet<String> = HashSet::new();
    let mut refunds_cents: i64 = 0;
    let mut restocked_returns_cost_cents: i64 = 0;
    let mut return_discard_cost_cents: i64 = 0;
    {
        let mut clauses = vec!["s.status = 'COMPLETED'".to_string()];
        let mut params = Vec::new();
        push_ts_range("sr.created_at", &start_utc, &end_utc, &mut clauses, &mut params);
        let where_sql = format!("WHERE {}", clauses.join(" AND "));

        let sql = format!(
            "SELECT sr.id,
                    sri.quantity,
                    sri.destination,
                    sri.refund_cents,
                    COALESCE(b.unit_cost_mcents, 0),
                    date(sr.created_at, 'localtime')
             FROM sale_return sr
             JOIN sale s ON s.id = sr.sale_id
             JOIN sale_return_item sri ON sri.return_id = sr.id
             LEFT JOIN batch b ON b.id = sri.batch_id
             {where_sql}"
        );
        let mut stmt = conn
            .prepare(&sql)
            .map_err(|e| AppError::db("Error al consultar devoluciones de finanzas", e))?;
        let rows = stmt
            .query_map(params_from_iter(params.iter()), |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, i64>(3)?,
                    r.get::<_, i64>(4)?,
                    r.get::<_, String>(5)?,
                ))
            })
            .map_err(|e| AppError::db("Error al leer devoluciones de finanzas", e))?;
        for row in rows {
            let (rid, qty, dest, refund, mcents, local_day) =
                row.map_err(|e| AppError::db("Error al mapear devolución", e))?;
            return_ids.insert(rid);
            refunds_cents = refunds_cents.saturating_add(refund);
            let slice_cost = util::compute_slice_cost_cents(qty, mcents);
            let d = daily.entry(local_day).or_default();
            d.net_sales_cents = d.net_sales_cents.saturating_sub(refund);
            if dest == "RESTOCK" {
                restocked_returns_cost_cents =
                    restocked_returns_cost_cents.saturating_add(slice_cost);
                d.net_cogs_cents = d.net_cogs_cents.saturating_sub(slice_cost);
            } else {
                return_discard_cost_cents = return_discard_cost_cents.saturating_add(slice_cost);
            }
        }
    }
    let returns_count = return_ids.len();

    // 4. Waste & Adjustments in period
    let mut waste_expired_cents: i64 = 0;
    let mut waste_damaged_cents: i64 = 0;
    let mut adjustments_net_cents: i64 = 0;
    struct WasteAcc {
        product_name: String,
        unit_symbol: String,
        unit_scale: i64,
        expired_qty: i64,
        expired_cost_cents: i64,
        damaged_qty: i64,
        damaged_cost_cents: i64,
    }
    let mut waste_map: HashMap<String, WasteAcc> = HashMap::new();
    {
        let mut clauses = vec![
            "sm.reason IN ('WASTE_EXPIRED', 'WASTE_DAMAGED', 'MANUAL_ADJUSTMENT', 'COUNT_ADJUSTMENT')".to_string(),
        ];
        let mut params = Vec::new();
        push_ts_range("sm.created_at", &start_utc, &end_utc, &mut clauses, &mut params);
        let where_sql = format!("WHERE {}", clauses.join(" AND "));

        let sql = format!(
            "SELECT sm.product_id,
                    p.name,
                    u.symbol,
                    u.scale,
                    sm.quantity_delta,
                    sm.reason,
                    b.unit_cost_mcents,
                    date(sm.created_at, 'localtime')
             FROM stock_movement sm
             JOIN batch b ON b.id = sm.batch_id
             JOIN product p ON p.id = sm.product_id
             JOIN unit u ON u.id = p.unit_id
             {where_sql}"
        );
        let mut stmt = conn
            .prepare(&sql)
            .map_err(|e| AppError::db("Error al consultar mermas y ajustes", e))?;
        let rows = stmt
            .query_map(params_from_iter(params.iter()), |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, i64>(3)?,
                    r.get::<_, i64>(4)?,
                    r.get::<_, String>(5)?,
                    r.get::<_, i64>(6)?,
                    r.get::<_, String>(7)?,
                ))
            })
            .map_err(|e| AppError::db("Error al leer mermas y ajustes", e))?;
        for row in rows {
            let (pid, pname, usym, uscale, delta, reason, mcents, local_day) =
                row.map_err(|e| AppError::db("Error al mapear merma/ajuste", e))?;
            let abs_qty = delta.saturating_abs();
            let slice_cost = util::compute_slice_cost_cents(abs_qty, mcents);
            match reason.as_str() {
                "WASTE_EXPIRED" => {
                    waste_expired_cents = waste_expired_cents.saturating_add(slice_cost);
                    daily.entry(local_day).or_default().waste_cents += slice_cost;
                    let w = waste_map.entry(pid).or_insert(WasteAcc {
                        product_name: pname,
                        unit_symbol: usym,
                        unit_scale: uscale,
                        expired_qty: 0,
                        expired_cost_cents: 0,
                        damaged_qty: 0,
                        damaged_cost_cents: 0,
                    });
                    w.expired_qty = w.expired_qty.saturating_add(abs_qty);
                    w.expired_cost_cents = w.expired_cost_cents.saturating_add(slice_cost);
                }
                "WASTE_DAMAGED" => {
                    waste_damaged_cents = waste_damaged_cents.saturating_add(slice_cost);
                    daily.entry(local_day).or_default().waste_cents += slice_cost;
                    let w = waste_map.entry(pid).or_insert(WasteAcc {
                        product_name: pname,
                        unit_symbol: usym,
                        unit_scale: uscale,
                        expired_qty: 0,
                        expired_cost_cents: 0,
                        damaged_qty: 0,
                        damaged_cost_cents: 0,
                    });
                    w.damaged_qty = w.damaged_qty.saturating_add(abs_qty);
                    w.damaged_cost_cents = w.damaged_cost_cents.saturating_add(slice_cost);
                }
                "MANUAL_ADJUSTMENT" | "COUNT_ADJUSTMENT" => {
                    let signed = if delta >= 0 { slice_cost } else { -slice_cost };
                    adjustments_net_cents = adjustments_net_cents.saturating_add(signed);
                }
                _ => {}
            }
        }
    }

    // 5. Purchases in period (purchase_date is local YYYY-MM-DD)
    let mut purchases_count: usize = 0;
    let mut purchases_total_cents: i64 = 0;
    let mut sup_map: HashMap<String, (String, usize, i64)> = HashMap::new();
    {
        let mut clauses = vec!["pu.status = 'COMPLETED'".to_string()];
        let mut params = Vec::new();
        if let Some(ref df) = clean_from {
            clauses.push("pu.purchase_date >= ?".to_string());
            params.push(Value::Text(df.clone()));
        }
        if let Some(ref dt) = clean_to {
            clauses.push("pu.purchase_date <= ?".to_string());
            params.push(Value::Text(dt.clone()));
        }
        let where_sql = format!("WHERE {}", clauses.join(" AND "));
        let sql = format!(
            "SELECT pu.supplier_id, sup.name, pu.total_cents
             FROM purchase pu
             JOIN supplier sup ON sup.id = pu.supplier_id
             {where_sql}"
        );
        let mut stmt = conn
            .prepare(&sql)
            .map_err(|e| AppError::db("Error al consultar compras de finanzas", e))?;
        let rows = stmt
            .query_map(params_from_iter(params.iter()), |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)?,
                ))
            })
            .map_err(|e| AppError::db("Error al leer compras de finanzas", e))?;
        for row in rows {
            let (sid, sname, total) =
                row.map_err(|e| AppError::db("Error al mapear compra de finanzas", e))?;
            purchases_count += 1;
            purchases_total_cents = purchases_total_cents.saturating_add(total);
            let entry = sup_map.entry(sid).or_insert((sname, 0, 0));
            entry.1 += 1;
            entry.2 = entry.2.saturating_add(total);
        }
    }

    // 6. Current live inventory valuation
    let current_inventory_valuation_cents: i64 = {
        let mut stmt = conn
            .prepare(
                "SELECT b.quantity, b.unit_cost_mcents
                 FROM batch b
                 JOIN product p ON p.id = b.product_id
                 WHERE b.quantity > 0 AND p.is_deleted = 0",
            )
            .map_err(|e| AppError::db("Error al consultar valorización de inventario", e))?;
        let rows = stmt
            .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))
            .map_err(|e| AppError::db("Error al leer valorización de inventario", e))?;
        let mut acc = 0i64;
        for row in rows {
            let (q, mc) =
                row.map_err(|e| AppError::db("Error al mapear valorización", e))?;
            acc = acc.saturating_add(util::compute_slice_cost_cents(q, mc));
        }
        acc
    };

    let net_sales_cents = gross_sales_cents - refunds_cents;
    let net_cogs_cents = (gross_cogs_cents - restocked_returns_cost_cents).max(0);
    let gross_profit_cents = net_sales_cents - net_cogs_cents;
    let gross_margin_pct = products::compute_margin_pct(net_sales_cents, net_cogs_cents);
    let total_waste_cents = waste_expired_cents.saturating_add(waste_damaged_cents);
    let operating_result_cents = gross_profit_cents - total_waste_cents + adjustments_net_cents;
    let average_ticket_cents = if sales_count > 0 {
        ((gross_sales_cents as i128 + (sales_count as i128) / 2) / (sales_count as i128)) as i64
    } else {
        0
    };

    let daily_series: Vec<FinanceDailyPointDto> = daily
        .into_iter()
        .map(|(date, acc)| {
            let cogs = acc.net_cogs_cents.max(0);
            FinanceDailyPointDto {
                date,
                sales_count: acc.sales_count,
                net_sales_cents: acc.net_sales_cents,
                net_cogs_cents: cogs,
                gross_profit_cents: acc.net_sales_cents - cogs,
                waste_cents: acc.waste_cents,
            }
        })
        .collect();

    let mut product_profitability: Vec<FinanceProductRankDto> = prod_map
        .into_iter()
        .map(|(product_id, acc)| {
            let profit_cents = acc.revenue_cents - acc.cogs_cents;
            let margin_pct = products::compute_margin_pct(acc.revenue_cents, acc.cogs_cents);
            FinanceProductRankDto {
                product_id,
                product_name: acc.product_name,
                product_brand: acc.product_brand,
                unit_symbol: acc.unit_symbol,
                unit_scale: acc.unit_scale,
                quantity_sold: acc.quantity_sold,
                revenue_cents: acc.revenue_cents,
                cogs_cents: acc.cogs_cents,
                profit_cents,
                margin_pct,
            }
        })
        .collect();
    product_profitability.sort_by(|a, b| b.revenue_cents.cmp(&a.revenue_cents));
    product_profitability.truncate(50);

    let mut waste_by_product: Vec<FinanceWasteItemDto> = waste_map
        .into_iter()
        .map(|(product_id, w)| {
            let total_waste_cost_cents = w
                .expired_cost_cents
                .saturating_add(w.damaged_cost_cents);
            FinanceWasteItemDto {
                product_id,
                product_name: w.product_name,
                unit_symbol: w.unit_symbol,
                unit_scale: w.unit_scale,
                expired_qty: w.expired_qty,
                expired_cost_cents: w.expired_cost_cents,
                damaged_qty: w.damaged_qty,
                damaged_cost_cents: w.damaged_cost_cents,
                total_waste_cost_cents,
            }
        })
        .collect();
    waste_by_product.sort_by(|a, b| b.total_waste_cost_cents.cmp(&a.total_waste_cost_cents));

    let mut purchases_by_supplier: Vec<FinanceSupplierSpendDto> = sup_map
        .into_iter()
        .map(|(supplier_id, (supplier_name, count, total_cents))| FinanceSupplierSpendDto {
            supplier_id,
            supplier_name,
            purchases_count: count,
            total_cents,
        })
        .collect();
    purchases_by_supplier.sort_by(|a, b| b.total_cents.cmp(&a.total_cents));

    Ok(FinanceOverviewDto {
        pnl: FinancePnlDto {
            sales_count,
            cancelled_sales_count,
            returns_count,
            average_ticket_cents,
            gross_sales_cents,
            refunds_cents,
            net_sales_cents,
            gross_cogs_cents,
            restocked_returns_cost_cents,
            net_cogs_cents,
            gross_profit_cents,
            gross_margin_pct,
            waste_expired_cents,
            waste_damaged_cents,
            total_waste_cents,
            return_discard_cost_cents,
            adjustments_net_cents,
            operating_result_cents,
            purchases_count,
            purchases_total_cents,
            current_inventory_valuation_cents,
        },
        daily_series,
        product_profitability,
        waste_by_product,
        purchases_by_supplier,
    })
}

#[tauri::command]
pub fn finance_overview(
    db: State<'_, Db>,
    admin: State<'_, AdminState>,
    filter: FinanceFilter,
) -> AppResult<FinanceOverviewDto> {
    admin.require_unlocked()?;
    let conn = db
        .0
        .lock()
        .map_err(|_| AppError::new("DB_ERROR", "No se pudo bloquear la base de datos."))?;
    let res = finance_overview_svc(&conn, filter, true)?;
    admin.touch_on_success(&conn);
    Ok(res)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;

    fn seed_finance(conn: &Connection) -> String {
        let today = db::today_local_iso(conn).unwrap();
        let now = db::now_utc_iso(conn).unwrap();
        let uid: String = conn
            .query_row("SELECT id FROM unit WHERE code = 'UNIT'", [], |r| r.get(0))
            .unwrap();

        conn.execute(
            "INSERT INTO scanner (id, name, code, created_at) VALUES ('sc1', 'Caja', 'C1', ?1)",
            [&now],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO supplier (id, name, created_at) VALUES ('sup1', 'Distri Sur', ?1)",
            [&now],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO product (id, name, unit_id, is_perishable, min_stock, created_at, updated_at)
             VALUES ('p1', 'Leche', ?1, 1, 0, ?2, ?2)",
            (&uid, &now),
        )
        .unwrap();
        conn.execute(
            "INSERT INTO product_presentation (id, product_id, name, units_per_pack, is_base, created_at)
             VALUES ('pr1', 'p1', 'Unidad', 1, 1, ?1)",
            [&now],
        )
        .unwrap();
        // Live batch: 10 units @ $1 (100 cents = 100_000 mcents) => valuation = 1000 cents
        conn.execute(
            "INSERT INTO batch (id, product_id, expiry_date, quantity, unit_cost_mcents, received_at)
             VALUES ('b1', 'p1', '2027-05-01', 10, 100_000, ?1)",
            [&now],
        )
        .unwrap();

        // Completed purchase: $50 (5000 cents) today
        conn.execute(
            "INSERT INTO purchase (id, supplier_id, purchase_date, total_cents, status, created_at)
             VALUES ('pu1', 'sup1', ?1, 5000, 'COMPLETED', ?2)",
            (&today, &now),
        )
        .unwrap();
        // Cancelled purchase (excluded)
        conn.execute(
            "INSERT INTO purchase (id, supplier_id, purchase_date, total_cents, status, created_at)
             VALUES ('pu2', 'sup1', ?1, 9999, 'CANCELLED', ?2)",
            (&today, &now),
        )
        .unwrap();

        // Completed sale: 5 units @ $3 (300 cents) = 1500 revenue, cost = 500
        conn.execute(
            "INSERT INTO sale (id, scanner_id, total_cents, status, created_at)
             VALUES ('s1', 'sc1', 1500, 'COMPLETED', ?1)",
            [&now],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO sale_item (id, sale_id, product_id, presentation_id, pack_count, quantity, list_price_cents, charged_price_cents)
             VALUES ('si1', 's1', 'p1', 'pr1', 5, 5, 300, 300)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO sale_item_batch (sale_item_id, batch_id, quantity, unit_cost_mcents)
             VALUES ('si1', 'b1', 5, 100_000)",
            [],
        )
        .unwrap();

        // Cancelled sale (excluded)
        conn.execute(
            "INSERT INTO sale (id, scanner_id, total_cents, status, created_at, cancelled_at)
             VALUES ('s2', 'sc1', 900, 'CANCELLED', ?1, ?1)",
            [&now],
        )
        .unwrap();

        // Return: 1 RESTOCK (refund 300, restores 100 COGS) + 1 DISCARD (refund 300, info cost 100)
        conn.execute(
            "INSERT INTO sale_return (id, sale_id, scanner_id, note, created_at)
             VALUES ('ret1', 's1', 'sc1', 'Mix', ?1)",
            [&now],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO sale_return_item (id, return_id, sale_item_id, batch_id, quantity, reason, destination, refund_cents)
             VALUES ('ri1', 'ret1', 'si1', 'b1', 1, 'EXCHANGE', 'RESTOCK', 300),
                    ('ri2', 'ret1', 'si1', 'b1', 1, 'DAMAGED', 'DISCARD', 300)",
            [],
        )
        .unwrap();

        // Waste expired (-2 => 200 loss), waste damaged (-1 => 100 loss), manual adjustment (+3 => +300), count adj (-1 => -100)
        conn.execute(
            "INSERT INTO stock_movement (id, product_id, batch_id, quantity_delta, reason, created_at)
             VALUES ('m1', 'p1', 'b1', -2, 'WASTE_EXPIRED', ?1),
                    ('m2', 'p1', 'b1', -1, 'WASTE_DAMAGED', ?1),
                    ('m3', 'p1', 'b1', 3, 'MANUAL_ADJUSTMENT', ?1),
                    ('m4', 'p1', 'b1', -1, 'COUNT_ADJUSTMENT', ?1)",
            [&now],
        )
        .unwrap();

        today
    }

    #[test]
    fn finance_overview_requires_admin() {
        let db = Db::open_in_memory().unwrap();
        let conn = db.0.lock().unwrap();
        let err = finance_overview_svc(&conn, FinanceFilter::default(), false).unwrap_err();
        assert_eq!(err.code, "ADMIN_REQUIRED");
    }

    #[test]
    fn finance_overview_computes_exact_pnl_and_breakdowns() {
        let db = Db::open_in_memory().unwrap();
        let conn = db.0.lock().unwrap();
        let today = seed_finance(&conn);

        let ov = finance_overview_svc(
            &conn,
            FinanceFilter {
                date_from: Some(today.clone()),
                date_to: Some(today),
            },
            true,
        )
        .unwrap();

        let p = &ov.pnl;
        assert_eq!(p.sales_count, 1);
        assert_eq!(p.cancelled_sales_count, 1);
        assert_eq!(p.returns_count, 1);
        assert_eq!(p.gross_sales_cents, 1500);
        assert_eq!(p.refunds_cents, 600);
        assert_eq!(p.net_sales_cents, 900);
        assert_eq!(p.gross_cogs_cents, 500);
        assert_eq!(p.restocked_returns_cost_cents, 100);
        assert_eq!(p.net_cogs_cents, 400);
        assert_eq!(p.gross_profit_cents, 500); // 900 - 400
        assert_eq!(p.return_discard_cost_cents, 100); // informational only
        assert_eq!(p.waste_expired_cents, 200);
        assert_eq!(p.waste_damaged_cents, 100);
        assert_eq!(p.total_waste_cents, 300);
        assert_eq!(p.adjustments_net_cents, 200); // +300 - 100
        assert_eq!(p.operating_result_cents, 400); // 500 - 300 + 200
        assert_eq!(p.purchases_count, 1);
        assert_eq!(p.purchases_total_cents, 5000);
        assert_eq!(p.current_inventory_valuation_cents, 1000);

        assert_eq!(ov.daily_series.len(), 1);
        assert_eq!(ov.daily_series[0].net_sales_cents, 900);
        assert_eq!(ov.daily_series[0].net_cogs_cents, 400);
        assert_eq!(ov.daily_series[0].gross_profit_cents, 500);
        assert_eq!(ov.daily_series[0].waste_cents, 300);

        assert_eq!(ov.product_profitability.len(), 1);
        assert_eq!(ov.product_profitability[0].revenue_cents, 1500);
        assert_eq!(ov.waste_by_product.len(), 1);
        assert_eq!(ov.waste_by_product[0].total_waste_cost_cents, 300);
        assert_eq!(ov.purchases_by_supplier.len(), 1);
        assert_eq!(ov.purchases_by_supplier[0].supplier_name, "Distri Sur");

        // Out-of-range date yields zeroes for period but keeps live valuation
        let empty = finance_overview_svc(
            &conn,
            FinanceFilter {
                date_from: Some("2020-01-01".into()),
                date_to: Some("2020-01-31".into()),
            },
            true,
        )
        .unwrap();
        assert_eq!(empty.pnl.sales_count, 0);
        assert_eq!(empty.pnl.purchases_count, 0);
        assert_eq!(empty.pnl.current_inventory_valuation_cents, 1000);
    }
}
