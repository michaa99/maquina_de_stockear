use std::collections::{HashMap, HashSet};

use rusqlite::{Connection, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::admin::AdminState;
use crate::db::{self, Db};
use crate::error::{AppError, AppResult};
use crate::products::{
    compute_margin_pct, compute_presentation_cost_cents, list_products_svc, margin_status,
    ProductListFilter, MAX_SALE_PRICE_CENTS,
};
use crate::util;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PriceUpdateResultDto {
    pub presentation_id: String,
    pub product_id: String,
    pub price_cents: i64,
    pub previous_price_cents: Option<i64>,
    pub changed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost_cents: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub margin_pct: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub margin_status: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub below_cost_warning: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BulkScopeInput {
    /// `"FILTER"` | `"SELECTED"`
    pub mode: String,
    pub filter: Option<ProductListFilter>,
    pub product_ids: Option<Vec<String>>,
    /// `"ALL"` | `"BASE_ONLY"` | `"BOXES_ONLY"`
    pub presentation_filter: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoundingInput {
    /// `0` (no rounding), `100` ($1), `1000` ($10), `5000` ($50), `10000` ($100)
    pub step_cents: i64,
    /// `"NEAREST"` | `"UP"`
    pub direction: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PriceWarningDto {
    pub code: &'static str,
    pub presentation_id: String,
    pub presentation_name: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PriceCheckResultDto {
    pub warnings: Vec<PriceWarningDto>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PriceAdjustPreviewRowDto {
    pub product_id: String,
    pub product_name: String,
    pub brand: Option<String>,
    pub presentation_id: String,
    pub presentation_name: String,
    pub is_base: bool,
    pub units_per_pack: i64,
    pub current_price_cents: i64,
    pub new_price_cents: i64,
    pub diff_cents: i64,
    pub unchanged: bool,
    pub cost_cents: Option<i64>,
    pub below_cost: bool,
    pub box_pricier: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PriceAdjustOmittedDto {
    pub product_id: String,
    pub product_name: String,
    pub presentation_id: String,
    pub presentation_name: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PriceAdjustPreviewDto {
    pub description: String,
    pub rounding_code: String,
    pub scope_summary: String,
    pub rows: Vec<PriceAdjustPreviewRowDto>,
    pub omitted: Vec<PriceAdjustOmittedDto>,
    pub total_evaluated: usize,
    pub affected_count: usize,
    pub unchanged_count: usize,
    pub below_cost_count: usize,
    pub box_pricier_count: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PriceAdjustmentSummaryDto {
    pub id: String,
    pub created_at: String,
    pub description: String,
    pub percent: f64,
    pub rounding: String,
    pub scope_summary: Option<String>,
    pub affected_count: usize,
    pub undone_at: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PriceAdjustUndoResultDto {
    pub adjustment: PriceAdjustmentSummaryDto,
    pub reverted_count: usize,
    pub skipped_count: usize,
}

pub fn compute_adjusted_price_cents(
    current_cents: i64,
    percent: f64,
    step_cents: i64,
    direction: &str,
) -> AppResult<i64> {
    if !percent.is_finite() || !(-50.0..=200.0).contains(&percent) {
        return Err(AppError::validation(
            "El porcentaje de ajuste debe estar entre -50% y +200%.",
        ));
    }
    if !matches!(step_cents, 0 | 100 | 1_000 | 5_000 | 10_000) {
        return Err(AppError::validation("El múltiplo de redondeo no es válido."));
    }
    if !matches!(direction, "NEAREST" | "UP") {
        return Err(AppError::validation(
            "La dirección de redondeo debe ser NEAREST o UP.",
        ));
    }
    if current_cents < 0 {
        return Err(AppError::invalid_price("El precio actual no es válido."));
    }

    // Represent percentage with 1e-4 precision in exact integer arithmetic (bp * 100 -> 1_000_000 scale).
    let pct_scaled = (percent * 10_000.0).round() as i128;
    let factor = 1_000_000_i128 + pct_scaled;
    let num = (current_cents as i128) * factor;
    let den = 1_000_000_i128;

    let result: i128 = if step_cents == 0 {
        (num + den / 2) / den
    } else {
        let step = step_cents as i128;
        let denom = den * step;
        if direction == "NEAREST" {
            ((num + denom / 2) / denom) * step
        } else {
            ((num + denom - 1) / denom) * step
        }
    };

    if result < 0 || result >= MAX_SALE_PRICE_CENTS as i128 {
        return Err(AppError::invalid_price(
            "Uno de los precios resultantes queda fuera del rango permitido ($0 a $100.000.000).",
        ));
    }
    Ok(result as i64)
}

fn format_adjustment_description(percent: f64, rounding: &RoundingInput) -> (String, String) {
    let pct_clean = (percent * 100.0).round() / 100.0;
    let sign = if pct_clean >= 0.0 { "+" } else { "" };
    let pct_str = if (pct_clean.fract()).abs() < 1e-9 {
        format!("{sign}{:.0}%", pct_clean)
    } else {
        format!("{sign}{pct_clean}%")
    };

    let (round_label, rounding_code) = match rounding.step_cents {
        0 => ("sin redondeo".to_string(), "NONE".to_string()),
        s @ (100 | 1_000 | 5_000 | 10_000) => {
            let pesos = s / 100;
            let dir_suffix = if rounding.direction == "UP" {
                " hacia arriba"
            } else {
                ""
            };
            (
                format!("redondeo ${pesos}{dir_suffix}"),
                format!("${pesos}_{}", rounding.direction),
            )
        }
        _ => ("sin redondeo".to_string(), "NONE".to_string()),
    };

    (format!("{pct_str}, {round_label}"), rounding_code)
}

pub fn price_update_svc(
    conn: &mut Connection,
    presentation_id: &str,
    price_cents: i64,
    admin_unlocked: bool,
) -> AppResult<PriceUpdateResultDto> {
    if !(0..MAX_SALE_PRICE_CENTS).contains(&price_cents) {
        return Err(AppError::invalid_price(
            "El precio de venta debe ser mayor o igual a $0 y menor a $100.000.000.",
        ));
    }

    let now = db::now_utc_iso(conn).map_err(|e| AppError::db("Error al obtener fecha UTC", e))?;
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|e| AppError::db("Error al iniciar transacción de precio", e))?;

    let info: Option<(String, i64, i64)> = tx
        .query_row(
            "SELECT pp.product_id, pp.units_per_pack, u.scale
             FROM product_presentation pp
             JOIN product p ON p.id = pp.product_id
             JOIN unit u ON u.id = p.unit_id
             WHERE pp.id = ?1 AND pp.is_deleted = 0 AND p.is_deleted = 0",
            [presentation_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()
        .map_err(|e| AppError::db("Error al consultar presentación", e))?;

    let (product_id, units_per_pack, unit_scale) =
        info.ok_or_else(|| AppError::validation("La presentación indicada no existe."))?;

    let current: Option<(String, i64)> = tx
        .query_row(
            "SELECT id, price_cents
             FROM sale_price
             WHERE presentation_id = ?1 AND end_date IS NULL",
            [presentation_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(|e| AppError::db("Error al consultar precio vigente", e))?;

    let (previous_price_cents, changed) = match current {
        Some((_, cur_cents)) if cur_cents == price_cents => (Some(cur_cents), false),
        Some((cur_id, cur_cents)) => {
            tx.execute(
                "UPDATE sale_price SET end_date = ?1 WHERE id = ?2",
                (&now, &cur_id),
            )
            .map_err(|e| AppError::db("Error al cerrar precio anterior", e))?;
            tx.execute(
                "INSERT INTO sale_price (id, presentation_id, source, purchase_id, adjustment_id, price_cents, start_date, end_date)
                 VALUES (?1, ?2, 'MANUAL', NULL, NULL, ?3, ?4, NULL)",
                (db::new_id(), presentation_id, price_cents, &now),
            )
            .map_err(|e| AppError::db("Error al guardar nuevo precio", e))?;
            (Some(cur_cents), true)
        }
        None => {
            tx.execute(
                "INSERT INTO sale_price (id, presentation_id, source, purchase_id, adjustment_id, price_cents, start_date, end_date)
                 VALUES (?1, ?2, 'MANUAL', NULL, NULL, ?3, ?4, NULL)",
                (db::new_id(), presentation_id, price_cents, &now),
            )
            .map_err(|e| AppError::db("Error al guardar precio vigente", e))?;
            (None, true)
        }
    };

    let (cost_cents, margin_pct, margin_status_val, below_cost_warning) = if admin_unlocked {
        let low_margin_pct = crate::products::get_low_margin_pct(&tx);
        let unit_cost_mcents: Option<i64> = tx
            .query_row(
                "SELECT unit_cost_mcents FROM purchase_price WHERE product_id = ?1 AND end_date IS NULL",
                [&product_id],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| AppError::db("Error al consultar costo vigente", e))?;

        if let Some(mcents) = unit_cost_mcents {
            let cc = compute_presentation_cost_cents(mcents, unit_scale, units_per_pack);
            let mp = compute_margin_pct(price_cents, cc);
            let ms = mp.map(|m| margin_status(m, low_margin_pct));
            let bc = if price_cents < cc { Some(true) } else { None };
            (Some(cc), mp, ms, bc)
        } else {
            (None, None, None, None)
        }
    } else {
        (None, None, None, None)
    };

    tx.commit()
        .map_err(|e| AppError::db("Error al confirmar actualización de precio", e))?;

    Ok(PriceUpdateResultDto {
        presentation_id: presentation_id.to_string(),
        product_id,
        price_cents,
        previous_price_cents,
        changed,
        cost_cents,
        margin_pct,
        margin_status: margin_status_val,
        below_cost_warning,
    })
}

pub fn price_check_svc(
    conn: &Connection,
    product_id: &str,
    prices: &HashMap<String, i64>,
    context: &str,
    admin_unlocked: bool,
    override_unit_cost_mcents: Option<i64>,
) -> AppResult<PriceCheckResultDto> {
    if !matches!(context, "INGRESO" | "PRODUCTOS") {
        return Err(AppError::validation(
            "El contexto de price_check debe ser INGRESO o PRODUCTOS.",
        ));
    }
    for &p in prices.values() {
        if !(0..MAX_SALE_PRICE_CENTS).contains(&p) {
            return Err(AppError::invalid_price(
                "El precio de venta debe ser mayor o igual a $0 y menor a $100.000.000.",
            ));
        }
    }

    let unit_scale: i64 = conn
        .query_row(
            "SELECT u.scale
             FROM product p
             JOIN unit u ON u.id = p.unit_id
             WHERE p.id = ?1 AND p.is_deleted = 0",
            [product_id],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| AppError::db("Error al consultar producto para price_check", e))?
        .ok_or_else(|| AppError::validation("El producto indicado no existe."))?;

    let mut stmt = conn
        .prepare(
            "SELECT pp.id, pp.name, pp.units_per_pack, pp.is_base, sp.price_cents
             FROM product_presentation pp
             LEFT JOIN sale_price sp ON sp.presentation_id = pp.id AND sp.end_date IS NULL
             WHERE pp.product_id = ?1 AND pp.is_deleted = 0
             ORDER BY pp.is_base DESC, pp.units_per_pack ASC, pp.name ASC",
        )
        .map_err(|e| AppError::db("Error al preparar consulta de presentaciones", e))?;

    let pres_rows: Vec<(String, String, i64, bool, Option<i64>)> = stmt
        .query_map([product_id], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get::<_, i64>(3)? == 1,
                r.get(4)?,
            ))
        })
        .map_err(|e| AppError::db("Error al consultar presentaciones para price_check", e))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| AppError::db("Error al mapear presentaciones para price_check", e))?;

    let effective: Vec<(String, String, i64, bool, Option<i64>)> = pres_rows
        .into_iter()
        .map(|(id, name, upp, is_base, db_price)| {
            let eff_price = prices.get(&id).copied().or(db_price);
            (id, name, upp, is_base, eff_price)
        })
        .collect();

    let base_price = effective
        .iter()
        .find(|(_, _, _, is_base, _)| *is_base)
        .and_then(|(_, _, _, _, p)| *p);

    let mut warnings = Vec::new();

    if let Some(bp) = base_price {
        for (id, name, upp, is_base, eff_price) in &effective {
            if !*is_base && *upp > 1 {
                if let Some(box_price) = eff_price {
                    if (*box_price as i128) > (bp as i128) * (*upp as i128) {
                        warnings.push(PriceWarningDto {
                            code: "BOX_PRICIER",
                            presentation_id: id.clone(),
                            presentation_name: name.clone(),
                            message: "La caja sale más cara que comprar las unidades sueltas."
                                .to_string(),
                        });
                    }
                }
            }
        }
    }

    let include_cost_warnings = context == "INGRESO" || admin_unlocked;
    if include_cost_warnings {
        let unit_cost_mcents = match override_unit_cost_mcents {
            Some(c) => Some(c),
            None => conn
                .query_row(
                    "SELECT unit_cost_mcents FROM purchase_price WHERE product_id = ?1 AND end_date IS NULL",
                    [product_id],
                    |r| r.get::<_, i64>(0),
                )
                .optional()
                .map_err(|e| AppError::db("Error al consultar costo vigente para price_check", e))?,
        };

        if let Some(mcents) = unit_cost_mcents {
            for (id, name, upp, _, eff_price) in &effective {
                if let Some(price) = eff_price {
                    let pres_cost = compute_presentation_cost_cents(mcents, unit_scale, *upp);
                    if *price < pres_cost {
                        warnings.push(PriceWarningDto {
                            code: "BELOW_COST",
                            presentation_id: id.clone(),
                            presentation_name: name.clone(),
                            message: "El precio queda por debajo del costo.".to_string(),
                        });
                    }
                }
            }
        }
    }

    Ok(PriceCheckResultDto { warnings })
}

fn build_preview_internal(
    conn: &Connection,
    scope: &BulkScopeInput,
    percent: f64,
    rounding: &RoundingInput,
) -> AppResult<PriceAdjustPreviewDto> {
    if !matches!(scope.mode.as_str(), "FILTER" | "SELECTED") {
        return Err(AppError::validation("Modo de alcance de ajuste inválido."));
    }
    if !matches!(
        scope.presentation_filter.as_str(),
        "ALL" | "BASE_ONLY" | "BOXES_ONLY"
    ) {
        return Err(AppError::validation(
            "Filtro de presentaciones inválido (ALL, BASE_ONLY o BOXES_ONLY).",
        ));
    }
    if !percent.is_finite() || !(-50.0..=200.0).contains(&percent) {
        return Err(AppError::validation(
            "El porcentaje debe estar entre -50% y +200%.",
        ));
    }
    if !matches!(rounding.step_cents, 0 | 100 | 1_000 | 5_000 | 10_000) {
        return Err(AppError::validation("Múltiplo de redondeo inválido."));
    }
    if !matches!(rounding.direction.as_str(), "NEAREST" | "UP") {
        return Err(AppError::validation("Dirección de redondeo inválida."));
    }

    let (description, rounding_code) = format_adjustment_description(percent, rounding);

    // Resolve all matching products (admin_unlocked = true since this command is admin-only).
    let (target_products, scope_summary) = if scope.mode == "SELECTED" {
        let ids: Vec<String> = scope
            .product_ids
            .as_ref()
            .map(|v| {
                let mut seen = HashSet::new();
                v.iter()
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty() && seen.insert(s.clone()))
                    .collect()
            })
            .unwrap_or_default();
        if ids.is_empty() {
            return Err(AppError::validation(
                "Seleccioná al menos un producto para el ajuste masivo.",
            ));
        }
        let id_set: HashSet<String> = ids.iter().cloned().collect();
        let all = list_products_svc(
            conn,
            &crate::db::AppPaths::from_app_data_dir(std::path::PathBuf::new()),
            ProductListFilter {
                page: Some(1),
                page_size: Some(100_000),
                ..Default::default()
            },
            true,
        )?;
        let filtered: Vec<_> = all
            .items
            .into_iter()
            .filter(|p| id_set.contains(&p.id))
            .collect();
        let summary = format!("{} productos seleccionados", filtered.len());
        (filtered, summary)
    } else {
        let mut f = scope.filter.clone().unwrap_or_default();
        f.page = Some(1);
        f.page_size = Some(100_000);
        let res = list_products_svc(
            conn,
            &crate::db::AppPaths::from_app_data_dir(std::path::PathBuf::new()),
            f.clone(),
            true,
        )?;
        let mut parts = Vec::new();
        if let Some(ref q) = f.query {
            let qt = q.trim();
            if !qt.is_empty() {
                parts.push(format!("búsqueda «{qt}»"));
            }
        }
        if let Some(ref sf) = f.stock_filter {
            match sf.as_str() {
                "LOW_STOCK" => parts.push("stock bajo".to_string()),
                "OUT_OF_STOCK" => parts.push("sin stock".to_string()),
                "PERISHABLE" => parts.push("perecederos".to_string()),
                "EXPIRING_SOON" => parts.push("vencimiento próximo".to_string()),
                _ => {}
            }
        }
        if parts.is_empty() {
            parts.push(format!("todos los productos ({})", res.total_count));
        }
        (res.items, parts.join(", "))
    };

    let pres_label = match scope.presentation_filter.as_str() {
        "BASE_ONLY" => "solo presentación base",
        "BOXES_ONLY" => "solo cajas",
        _ => "todas las presentaciones",
    };
    let full_scope_summary = format!("{scope_summary} · {pres_label}");

    let mut rows = Vec::new();
    let mut omitted = Vec::new();
    let mut affected_count = 0usize;
    let mut unchanged_count = 0usize;
    let mut below_cost_count = 0usize;
    let mut box_pricier_count = 0usize;

    for prod in target_products {
        let base_effective: Option<i64> = prod
            .presentations
            .iter()
            .find(|p| p.is_base)
            .and_then(|bp| bp.sale_price_cents)
            .and_then(|cur_bp| {
                if scope.presentation_filter == "BOXES_ONLY" {
                    Some(cur_bp)
                } else {
                    compute_adjusted_price_cents(
                        cur_bp,
                        percent,
                        rounding.step_cents,
                        &rounding.direction,
                    )
                    .ok()
                }
            });

        for pres in prod.presentations {
            let include = match scope.presentation_filter.as_str() {
                "BASE_ONLY" => pres.is_base,
                "BOXES_ONLY" => !pres.is_base,
                _ => true,
            };
            if !include {
                continue;
            }
            let Some(cur_price) = pres.sale_price_cents else {
                omitted.push(PriceAdjustOmittedDto {
                    product_id: prod.id.clone(),
                    product_name: prod.name.clone(),
                    presentation_id: pres.id,
                    presentation_name: pres.name,
                    reason: "Sin precio de venta vigente".to_string(),
                });
                continue;
            };
            let new_price = compute_adjusted_price_cents(
                cur_price,
                percent,
                rounding.step_cents,
                &rounding.direction,
            )?;
            let diff_cents = new_price - cur_price;
            let unchanged = diff_cents == 0;
            if unchanged {
                unchanged_count += 1;
            } else {
                affected_count += 1;
            }
            let below_cost = pres.cost_cents.is_some_and(|c| new_price < c);
            if below_cost && !unchanged {
                below_cost_count += 1;
            }
            let box_pricier = !pres.is_base
                && pres.units_per_pack > 1
                && base_effective
                    .is_some_and(|bp| (new_price as i128) > (bp as i128) * (pres.units_per_pack as i128));
            if box_pricier {
                box_pricier_count += 1;
            }
            rows.push(PriceAdjustPreviewRowDto {
                product_id: prod.id.clone(),
                product_name: prod.name.clone(),
                brand: prod.brand.clone(),
                presentation_id: pres.id,
                presentation_name: pres.name,
                is_base: pres.is_base,
                units_per_pack: pres.units_per_pack,
                current_price_cents: cur_price,
                new_price_cents: new_price,
                diff_cents,
                unchanged,
                cost_cents: pres.cost_cents,
                below_cost,
                box_pricier,
            });
        }
    }

    let total_evaluated = rows.len();
    Ok(PriceAdjustPreviewDto {
        description,
        rounding_code,
        scope_summary: full_scope_summary,
        rows,
        omitted,
        total_evaluated,
        affected_count,
        unchanged_count,
        below_cost_count,
        box_pricier_count,
    })
}

pub fn price_adjust_preview_svc(
    conn: &Connection,
    scope: BulkScopeInput,
    percent: f64,
    rounding: RoundingInput,
) -> AppResult<PriceAdjustPreviewDto> {
    build_preview_internal(conn, &scope, percent, &rounding)
}

pub fn price_adjust_apply_svc(
    conn: &mut Connection,
    scope: BulkScopeInput,
    percent: f64,
    rounding: RoundingInput,
) -> AppResult<PriceAdjustmentSummaryDto> {
    let now = db::now_utc_iso(conn).map_err(|e| AppError::db("Error al obtener fecha UTC", e))?;
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|e| AppError::db("Error al iniciar transacción de ajuste masivo", e))?;

    // Recalculate preview from authoritative DB state inside the write transaction.
    let preview = build_preview_internal(&tx, &scope, percent, &rounding)?;
    let changed_rows: Vec<_> = preview.rows.into_iter().filter(|r| !r.unchanged).collect();
    if changed_rows.is_empty() {
        return Err(AppError::adjustment_empty());
    }

    let adj_id = db::new_id();
    let affected_count = changed_rows.len();

    tx.execute(
        "INSERT INTO price_adjustment (
            id, created_at, description, percent, rounding, scope_summary, affected_count, undone_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, NULL)",
        (
            &adj_id,
            &now,
            &preview.description,
            percent,
            &preview.rounding_code,
            &preview.scope_summary,
            affected_count as i64,
        ),
    )
    .map_err(|e| AppError::db("Error al registrar ajuste masivo", e))?;

    for row in changed_rows {
        let cur_id: String = tx
            .query_row(
                "SELECT id FROM sale_price WHERE presentation_id = ?1 AND end_date IS NULL",
                [&row.presentation_id],
                |r| r.get(0),
            )
            .map_err(|e| AppError::db("Error al consultar precio vigente para ajuste", e))?;

        tx.execute(
            "UPDATE sale_price SET end_date = ?1 WHERE id = ?2",
            (&now, &cur_id),
        )
        .map_err(|e| AppError::db("Error al cerrar precio vigente en ajuste masivo", e))?;

        tx.execute(
            "INSERT INTO sale_price (
                id, presentation_id, source, purchase_id, adjustment_id, price_cents, start_date, end_date
             ) VALUES (?1, ?2, 'BULK', NULL, ?3, ?4, ?5, NULL)",
            (db::new_id(), &row.presentation_id, &adj_id, row.new_price_cents, &now),
        )
        .map_err(|e| AppError::db("Error al guardar precio ajustado", e))?;
    }

    tx.commit()
        .map_err(|e| AppError::db("Error al confirmar ajuste masivo", e))?;

    Ok(PriceAdjustmentSummaryDto {
        id: adj_id,
        created_at: now,
        description: preview.description,
        percent,
        rounding: preview.rounding_code,
        scope_summary: Some(preview.scope_summary),
        affected_count,
        undone_at: None,
    })
}

pub fn price_adjust_list_svc(conn: &Connection) -> AppResult<Vec<PriceAdjustmentSummaryDto>> {
    let mut stmt = conn
        .prepare(
            "SELECT id, created_at, description, percent, rounding, scope_summary, affected_count, undone_at
             FROM price_adjustment
             ORDER BY created_at DESC, rowid DESC",
        )
        .map_err(|e| AppError::db("Error al consultar ajustes masivos", e))?;

    let rows = stmt
        .query_map([], |r| {
            Ok(PriceAdjustmentSummaryDto {
                id: r.get(0)?,
                created_at: r.get(1)?,
                description: r.get(2)?,
                percent: r.get(3)?,
                rounding: r.get(4)?,
                scope_summary: r.get(5)?,
                affected_count: r.get::<_, i64>(6)?.max(0) as usize,
                undone_at: r.get(7)?,
            })
        })
        .map_err(|e| AppError::db("Error al leer ajustes masivos", e))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| AppError::db("Error al mapear ajustes masivos", e))?;

    Ok(rows)
}

pub fn price_adjust_undo_svc(
    conn: &mut Connection,
    adjustment_id: &str,
) -> AppResult<PriceAdjustUndoResultDto> {
    let now = db::now_utc_iso(conn).map_err(|e| AppError::db("Error al obtener fecha UTC", e))?;
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|e| AppError::db("Error al iniciar transacción para deshacer ajuste", e))?;

    let adj: Option<PriceAdjustmentSummaryDto> = tx
        .query_row(
            "SELECT id, created_at, description, percent, rounding, scope_summary, affected_count, undone_at
             FROM price_adjustment
             WHERE id = ?1",
            [adjustment_id],
            |r| {
                Ok(PriceAdjustmentSummaryDto {
                    id: r.get(0)?,
                    created_at: r.get(1)?,
                    description: r.get(2)?,
                    percent: r.get(3)?,
                    rounding: r.get(4)?,
                    scope_summary: r.get(5)?,
                    affected_count: r.get::<_, i64>(6)?.max(0) as usize,
                    undone_at: r.get(7)?,
                })
            },
        )
        .optional()
        .map_err(|e| AppError::db("Error al consultar ajuste masivo", e))?;

    let mut adj = adj.ok_or_else(|| AppError::validation("El ajuste indicado no existe."))?;
    if adj.undone_at.is_some() {
        return Err(AppError::validation(
            "Este ajuste masivo ya fue deshecho previamente.",
        ));
    }

    let adj_rows: Vec<(String, String, Option<String>)> = {
        let mut stmt = tx
            .prepare(
                "SELECT id, presentation_id, end_date
                 FROM sale_price
                 WHERE adjustment_id = ?1 AND source = 'BULK'",
            )
            .map_err(|e| AppError::db("Error al consultar precios del ajuste", e))?;
        let collected = stmt
            .query_map([adjustment_id], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, Option<String>>(2)?,
                ))
            })
            .map_err(|e| AppError::db("Error al leer precios del ajuste", e))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| AppError::db("Error al mapear precios del ajuste", e))?;
        collected
    };

    let mut reverted_count = 0usize;
    let mut skipped_count = 0usize;

    for (sp_id, pres_id, end_date) in adj_rows {
        if end_date.is_some() {
            skipped_count += 1;
            continue;
        }

        let prev: Option<(i64, String, Option<String>, Option<String>)> = tx
            .query_row(
                "SELECT price_cents, source, purchase_id, adjustment_id
                 FROM sale_price
                 WHERE presentation_id = ?1 AND id <> ?2
                 ORDER BY start_date DESC, rowid DESC
                 LIMIT 1",
                (&pres_id, &sp_id),
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()
            .map_err(|e| AppError::db("Error al buscar precio previo al ajuste", e))?;

        let Some((prev_cents, prev_source, prev_pur_id, prev_adj_id)) = prev else {
            skipped_count += 1;
            continue;
        };

        tx.execute(
            "UPDATE sale_price SET end_date = ?1 WHERE id = ?2",
            (&now, &sp_id),
        )
        .map_err(|e| AppError::db("Error al cerrar precio del ajuste", e))?;

        tx.execute(
            "INSERT INTO sale_price (
                id, presentation_id, source, purchase_id, adjustment_id, price_cents, start_date, end_date
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, NULL)",
            (
                db::new_id(),
                &pres_id,
                &prev_source,
                &prev_pur_id,
                &prev_adj_id,
                prev_cents,
                &now,
            ),
        )
        .map_err(|e| AppError::db("Error al restaurar precio anterior", e))?;

        reverted_count += 1;
    }

    tx.execute(
        "UPDATE price_adjustment SET undone_at = ?1 WHERE id = ?2",
        (&now, adjustment_id),
    )
    .map_err(|e| AppError::db("Error al marcar ajuste como deshecho", e))?;

    tx.commit()
        .map_err(|e| AppError::db("Error al confirmar reversión del ajuste", e))?;

    adj.undone_at = Some(now);
    Ok(PriceAdjustUndoResultDto {
        adjustment: adj,
        reverted_count,
        skipped_count,
    })
}

#[tauri::command]
pub fn price_check(
    db: State<'_, Db>,
    admin: State<'_, AdminState>,
    product_id: String,
    prices: HashMap<String, i64>,
    context: String,
) -> AppResult<PriceCheckResultDto> {
    let conn = db
        .0
        .lock()
        .map_err(|_| AppError::new("DB_ERROR", "No se pudo bloquear la base de datos."))?;
    let unlocked = admin.is_unlocked();
    let res = price_check_svc(&conn, &product_id, &prices, &context, unlocked, None)?;
    if unlocked {
        admin.touch_on_success(&conn);
    }
    Ok(res)
}

#[tauri::command]
pub fn price_update(
    db: State<'_, Db>,
    admin: State<'_, AdminState>,
    presentation_id: String,
    price_cents: i64,
) -> AppResult<PriceUpdateResultDto> {
    let mut conn = db
        .0
        .lock()
        .map_err(|_| AppError::new("DB_ERROR", "No se pudo bloquear la base de datos."))?;
    let unlocked = admin.is_unlocked();
    let res = price_update_svc(&mut conn, &presentation_id, price_cents, unlocked)?;
    if unlocked {
        admin.touch_on_success(&conn);
    }
    Ok(res)
}

#[tauri::command]
pub fn price_adjust_preview(
    db: State<'_, Db>,
    admin: State<'_, AdminState>,
    scope: BulkScopeInput,
    percent: f64,
    rounding: RoundingInput,
) -> AppResult<PriceAdjustPreviewDto> {
    admin.require_unlocked()?;
    let conn = db
        .0
        .lock()
        .map_err(|_| AppError::new("DB_ERROR", "No se pudo bloquear la base de datos."))?;
    let res = price_adjust_preview_svc(&conn, scope, percent, rounding)?;
    admin.touch_on_success(&conn);
    Ok(res)
}

#[tauri::command]
pub fn price_adjust_apply(
    db: State<'_, Db>,
    admin: State<'_, AdminState>,
    scope: BulkScopeInput,
    percent: f64,
    rounding: RoundingInput,
) -> AppResult<PriceAdjustmentSummaryDto> {
    admin.require_unlocked()?;
    let mut conn = db
        .0
        .lock()
        .map_err(|_| AppError::new("DB_ERROR", "No se pudo bloquear la base de datos."))?;
    let res = price_adjust_apply_svc(&mut conn, scope, percent, rounding)?;
    admin.touch_on_success(&conn);
    Ok(res)
}

#[tauri::command]
pub fn price_adjust_list(
    db: State<'_, Db>,
    admin: State<'_, AdminState>,
) -> AppResult<Vec<PriceAdjustmentSummaryDto>> {
    admin.require_unlocked()?;
    let conn = db
        .0
        .lock()
        .map_err(|_| AppError::new("DB_ERROR", "No se pudo bloquear la base de datos."))?;
    let res = price_adjust_list_svc(&conn)?;
    admin.touch_on_success(&conn);
    Ok(res)
}

#[tauri::command]
pub fn price_adjust_undo(
    db: State<'_, Db>,
    admin: State<'_, AdminState>,
    adjustment_id: String,
) -> AppResult<PriceAdjustUndoResultDto> {
    admin.require_unlocked()?;
    let mut conn = db
        .0
        .lock()
        .map_err(|_| AppError::new("DB_ERROR", "No se pudo bloquear la base de datos."))?;
    let res = price_adjust_undo_svc(&mut conn, &adjustment_id)?;
    admin.touch_on_success(&conn);
    Ok(res)
}

// Keep `util` imported cleanly even if only referenced via crate::util in submodules.
#[allow(dead_code)]
fn _use_util_ref() -> String {
    util::normalize_barcode("")
}
