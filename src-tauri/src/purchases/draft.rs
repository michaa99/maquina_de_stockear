use std::collections::{HashMap, HashSet};

use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::db::{self, AppPaths, Db};
use crate::error::{AppError, AppResult};
use crate::presentations;
use crate::products::{self, pricing::PriceWarningDto};
use crate::units;
use crate::util;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewProductPresentationInput {
    pub id: Option<String>,
    pub name: String,
    pub units_per_pack: i64,
    pub barcode: Option<String>,
    pub is_base: bool,
    pub sale_price_cents: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewProductInput {
    pub name: String,
    #[serde(default)]
    pub brand: Option<String>,
    #[serde(default)]
    pub barcode: Option<String>,
    pub unit_id: String,
    pub is_perishable: bool,
    pub image_source_path: Option<String>,
    #[serde(default)]
    pub unit_barcode_is_null: bool,
    pub presentations: Vec<NewProductPresentationInput>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewPresentationInput {
    pub id: Option<String>,
    pub name: String,
    pub units_per_pack: i64,
    pub barcode: Option<String>,
    pub sale_price_cents: i64,
    #[serde(default)]
    pub product_barcode: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DraftPurchaseItemDto {
    pub id: String,
    pub draft_id: String,
    pub barcode: String,
    pub product_id: Option<String>,
    pub presentation_id: Option<String>,
    pub new_product: Option<NewProductInput>,
    pub new_presentation: Option<NewPresentationInput>,
    pub is_new_product: bool,
    pub is_new_presentation: bool,
    pub product_name: String,
    pub presentation_name: String,
    pub units_per_pack: i64,
    pub is_base_presentation: bool,
    pub sale_price_cents: i64,
    pub unit_id: String,
    pub unit_code: String,
    pub unit_symbol: String,
    pub unit_scale: i64,
    pub is_perishable: bool,
    pub image_preview_path: Option<String>,
    pub pack_count: i64,
    pub pack_cost_cents: i64,
    pub cost_input_mode: String,
    pub cost_input_cents: i64,
    pub discount_bps: i64,
    pub iva_bps: i64,
    pub quantity_base: i64,
    pub line_total_cents: i64,
    pub unit_cost_mcents: i64,
    pub current_unit_cost_mcents: Option<i64>,
    pub current_cost_from_system: bool,
    pub cost_alert_pct: f64,
    pub expiry_date: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DraftPriceChangeDto {
    pub draft_id: String,
    pub product_id: String,
    pub presentation_id: String,
    pub new_price_cents: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DraftPurchaseDto {
    pub id: String,
    pub status: String,
    pub supplier_id: Option<String>,
    pub supplier_name: Option<String>,
    pub document_number: Option<String>,
    pub purchase_date: Option<String>,
    pub default_iva_bps: i64,
    pub notes: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    pub items: Vec<DraftPurchaseItemDto>,
    pub price_changes: Vec<DraftPriceChangeDto>,
    pub total_cents: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateDraftHeaderInput {
    pub supplier_id: Option<String>,
    pub document_number: Option<String>,
    pub purchase_date: Option<String>,
    pub notes: Option<String>,
    #[serde(default)]
    pub default_iva_bps: Option<i64>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddDraftItemInput {
    pub barcode: String,
    pub product_id: Option<String>,
    pub presentation_id: Option<String>,
    pub new_product: Option<NewProductInput>,
    pub new_presentation: Option<NewPresentationInput>,
    pub pack_count: i64,
    pub pack_cost_cents: i64,
    #[serde(default)]
    pub cost_input_mode: Option<String>,
    #[serde(default)]
    pub cost_input_cents: Option<i64>,
    #[serde(default)]
    pub discount_bps: Option<i64>,
    #[serde(default)]
    pub iva_bps: Option<i64>,
    pub expiry_date: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateDraftItemInput {
    pub presentation_id: Option<String>,
    pub new_product: Option<NewProductInput>,
    pub new_presentation: Option<NewPresentationInput>,
    pub pack_count: i64,
    pub pack_cost_cents: i64,
    #[serde(default)]
    pub cost_input_mode: Option<String>,
    #[serde(default)]
    pub cost_input_cents: Option<i64>,
    #[serde(default)]
    pub discount_bps: Option<i64>,
    #[serde(default)]
    pub iva_bps: Option<i64>,
    pub expiry_date: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CostAlertPresentationPreviewDto {
    pub presentation_id: String,
    pub name: String,
    pub units_per_pack: i64,
    pub is_base: bool,
    pub current_sale_price_cents: Option<i64>,
    pub current_sale_price_since: Option<String>,
    pub draft_new_price_cents: Option<i64>,
    pub prev_cost_cents: Option<i64>,
    pub new_cost_cents: i64,
    pub suggested_sale_price_cents: Option<i64>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CostAlertPreviewDto {
    pub has_alert: bool,
    pub prev_unit_cost_cents: Option<i64>,
    pub new_unit_cost_cents: i64,
    pub unit_symbol: String,
    pub prev_pack_cost_cents: Option<i64>,
    pub new_pack_cost_cents: i64,
    pub increase_pct: Option<i64>,
    pub cost_alert_pct: f64,
    pub from_system_supplier: bool,
    pub presentations: Vec<CostAlertPresentationPreviewDto>,
    pub warnings: Vec<PriceWarningDto>,
}

pub(crate) struct RawDraftItemRow {
    pub id: String,
    pub draft_id: String,
    pub barcode: String,
    pub product_id: Option<String>,
    pub presentation_id: Option<String>,
    pub new_product_json: Option<String>,
    pub new_presentation_json: Option<String>,
    pub pack_count: i64,
    pub pack_cost_cents: i64,
    pub cost_input_mode: String,
    pub cost_input_cents: Option<i64>,
    pub discount_bps: i64,
    pub iva_bps: i64,
    pub line_total_cents: Option<i64>,
    pub expiry_date: Option<String>,
    pub created_at: String,
}

pub(crate) fn product_key_for_draft_item(product_id: Option<&str>, barcode: &str) -> String {
    if let Some(pid) = product_id {
        format!("P:{pid}")
    } else {
        let norm = util::normalize_barcode(barcode);
        if norm.is_empty() {
            format!("N_RAW:{}", barcode.trim())
        } else {
            format!("N:{norm}")
        }
    }
}

pub(crate) fn presentation_key_for_draft_item(row: &RawDraftItemRow) -> String {
    if let Some(ref pres_id) = row.presentation_id {
        return format!("PRES:{pres_id}");
    }
    if let Some(ref json_str) = row.new_presentation_json {
        if let Ok(parsed) = serde_json::from_str::<NewPresentationInput>(json_str) {
            if let Some(id) = parsed.id {
                return format!("NEW_PRES:{id}");
            }
        }
    }
    format!("ITEM:{}", row.id)
}

fn check_draft_barcode_conflicts(
    conn: &Connection,
    draft_id: &str,
    exclude_item_id: Option<&str>,
    candidate_barcodes: &[String],
    allow_same_new_product_key: Option<&str>,
    allow_same_new_presentation_id: Option<&str>,
) -> AppResult<()> {
    let rows = load_raw_draft_items(conn, draft_id)?;

    for raw_bc in candidate_barcodes {
        let trimmed = raw_bc.trim();
        if trimmed.is_empty() {
            continue;
        }
        let norm = util::normalize_barcode(trimmed);

        for row in &rows {
            if exclude_item_id == Some(row.id.as_str()) {
                continue;
            }
            if row.product_id.is_none() {
                if let Some(allowed_key) = allow_same_new_product_key {
                    if product_key_for_draft_item(None, &row.barcode) == allowed_key {
                        continue;
                    }
                }
                if let Some(ref json) = row.new_product_json {
                    if let Ok(np) = serde_json::from_str::<NewProductInput>(json) {
                        if let Some(ubc) = resolve_new_product_unit_barcode(&np, &row.barcode) {
                            let row_norm = util::normalize_barcode(&ubc);
                            if ubc.trim() == trimmed
                                || (!norm.is_empty() && row_norm == norm)
                            {
                                return Err(AppError::barcode_duplicate(&np.name, trimmed));
                            }
                        }
                        for pres in np.presentations {
                            if let Some(ref pbc) = pres.barcode {
                                let pnorm = util::normalize_barcode(pbc);
                                if pbc.trim() == trimmed || (!norm.is_empty() && pnorm == norm) {
                                    return Err(AppError::barcode_duplicate(&np.name, trimmed));
                                }
                            }
                        }
                        continue;
                    }
                }
                let row_norm = util::normalize_barcode(&row.barcode);
                if row.barcode.trim() == trimmed || (!norm.is_empty() && row_norm == norm) {
                    return Err(AppError::barcode_duplicate(
                        "Otro producto nuevo del borrador",
                        trimmed,
                    ));
                }
            }
            if let Some(ref json) = row.new_presentation_json {
                if let Ok(npres) = serde_json::from_str::<NewPresentationInput>(json) {
                    if let Some(allowed_pres_id) = allow_same_new_presentation_id {
                        if npres.id.as_deref() == Some(allowed_pres_id) {
                            continue;
                        }
                    }
                    if let Some(ref pbc) = npres.barcode {
                        let pnorm = util::normalize_barcode(pbc);
                        if pbc.trim() == trimmed || (!norm.is_empty() && pnorm == norm) {
                            return Err(AppError::barcode_duplicate(&npres.name, trimmed));
                        }
                    }
                    if let Some(ref upbc) = npres.product_barcode {
                        let upnorm = util::normalize_barcode(upbc);
                        if upbc.trim() == trimmed || (!norm.is_empty() && upnorm == norm) {
                            return Err(AppError::barcode_duplicate(&npres.name, trimmed));
                        }
                    }
                }
            }
        }
    }

    Ok(())
}

fn hydrate_draft_item(
    conn: &Connection,
    app_paths: &AppPaths,
    row: RawDraftItemRow,
) -> AppResult<DraftPurchaseItemDto> {
    if let Some(ref pid) = row.product_id {
        let prod = conn
            .query_row(
                "SELECT p.name, p.unit_id, u.code, u.symbol, u.scale, p.is_perishable, p.image_path
                 FROM product p
                 JOIN unit u ON u.id = p.unit_id
                 WHERE p.id = ?1",
                [pid],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, i64>(4)?,
                        r.get::<_, i64>(5)? == 1,
                        r.get::<_, Option<String>>(6)?,
                    ))
                },
            )
            .optional()
            .map_err(|e| AppError::db("Error al hidratar producto de línea", e))?
            .ok_or_else(|| AppError::validation("El producto de la línea ya no existe."))?;

        let (product_name, unit_id, unit_code, unit_symbol, unit_scale, is_perishable, rel_img) =
            prod;
        let image_preview_path = app_paths.resolve_product_image(rel_img.as_deref());
        let cost_alert_pct = util::get_cost_alert_pct(conn);
        let current_cost_info: Option<(i64, i64)> = conn
            .query_row(
                "SELECT pp.unit_cost_mcents, COALESCE(sup.is_system, 0)
                 FROM purchase_price pp
                 LEFT JOIN purchase pur ON pur.id = pp.purchase_id
                 LEFT JOIN supplier sup ON sup.id = pur.supplier_id
                 WHERE pp.product_id = ?1 AND pp.end_date IS NULL",
                [pid],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(|e| AppError::db("Error al consultar costo vigente en borrador", e))?;
        let current_unit_cost_mcents = current_cost_info.map(|(c, _)| c);
        let current_cost_from_system = current_cost_info.map(|(_, s)| s == 1).unwrap_or(false);

        if let Some(ref pres_id) = row.presentation_id {
            let pres = conn
                .query_row(
                    "SELECT pp.name, pp.units_per_pack, pp.is_base, COALESCE(sp.price_cents, 0)
                     FROM product_presentation pp
                     LEFT JOIN sale_price sp ON sp.presentation_id = pp.id AND sp.end_date IS NULL
                     WHERE pp.id = ?1",
                    [pres_id],
                    |r| {
                        Ok((
                            r.get::<_, String>(0)?,
                            r.get::<_, i64>(1)?,
                            r.get::<_, i64>(2)? == 1,
                            r.get::<_, i64>(3)?,
                        ))
                    },
                )
                .optional()
                .map_err(|e| AppError::db("Error al hidratar presentación de línea", e))?
                .ok_or_else(|| {
                    AppError::validation("La presentación de la línea ya no existe.")
                })?;

            let (presentation_name, units_per_pack, is_base_presentation, sale_price_cents) = pres;
            let quantity_base = row.pack_count * units_per_pack;
            let raw_cost_cents = row.cost_input_cents.unwrap_or(row.pack_cost_cents);
            let line_total_cents = row.line_total_cents.unwrap_or_else(|| {
                util::compute_purchase_line_cost(
                    row.pack_count,
                    units_per_pack,
                    unit_scale,
                    &row.cost_input_mode,
                    raw_cost_cents,
                    row.discount_bps,
                    row.iva_bps,
                )
                .line_total_cents
            });
            let unit_cost_mcents =
                util::compute_unit_cost_mcents(line_total_cents, quantity_base);

            Ok(DraftPurchaseItemDto {
                id: row.id,
                draft_id: row.draft_id,
                barcode: row.barcode,
                product_id: row.product_id,
                presentation_id: row.presentation_id,
                new_product: None,
                new_presentation: None,
                is_new_product: false,
                is_new_presentation: false,
                product_name,
                presentation_name,
                units_per_pack,
                is_base_presentation,
                sale_price_cents,
                unit_id,
                unit_code,
                unit_symbol,
                unit_scale,
                is_perishable,
                image_preview_path,
                pack_count: row.pack_count,
                pack_cost_cents: row.pack_cost_cents,
                cost_input_mode: row.cost_input_mode,
                cost_input_cents: raw_cost_cents,
                discount_bps: row.discount_bps,
                iva_bps: row.iva_bps,
                quantity_base,
                line_total_cents,
                unit_cost_mcents,
                current_unit_cost_mcents,
                current_cost_from_system,
                cost_alert_pct,
                expiry_date: row.expiry_date,
                created_at: row.created_at,
            })
        } else {
            let json_str = row
                .new_presentation_json
                .as_deref()
                .ok_or_else(|| AppError::validation("Falta definición de presentación nueva."))?;
            let new_pres: NewPresentationInput = serde_json::from_str(json_str)
                .map_err(|e| AppError::db("Error al leer JSON de presentación nueva", e))?;
            let quantity_base = row.pack_count * new_pres.units_per_pack;
            let raw_cost_cents = row.cost_input_cents.unwrap_or(row.pack_cost_cents);
            let line_total_cents = row.line_total_cents.unwrap_or_else(|| {
                util::compute_purchase_line_cost(
                    row.pack_count,
                    new_pres.units_per_pack,
                    unit_scale,
                    &row.cost_input_mode,
                    raw_cost_cents,
                    row.discount_bps,
                    row.iva_bps,
                )
                .line_total_cents
            });
            let unit_cost_mcents =
                util::compute_unit_cost_mcents(line_total_cents, quantity_base);

            Ok(DraftPurchaseItemDto {
                id: row.id,
                draft_id: row.draft_id,
                barcode: row.barcode,
                product_id: row.product_id,
                presentation_id: None,
                new_product: None,
                is_new_product: false,
                is_new_presentation: true,
                product_name,
                presentation_name: new_pres.name.clone(),
                units_per_pack: new_pres.units_per_pack,
                is_base_presentation: false,
                sale_price_cents: new_pres.sale_price_cents,
                new_presentation: Some(new_pres),
                unit_id,
                unit_code,
                unit_symbol,
                unit_scale,
                is_perishable,
                image_preview_path,
                pack_count: row.pack_count,
                pack_cost_cents: row.pack_cost_cents,
                cost_input_mode: row.cost_input_mode,
                cost_input_cents: raw_cost_cents,
                discount_bps: row.discount_bps,
                iva_bps: row.iva_bps,
                quantity_base,
                line_total_cents,
                unit_cost_mcents,
                current_unit_cost_mcents,
                current_cost_from_system,
                cost_alert_pct,
                expiry_date: row.expiry_date,
                created_at: row.created_at,
            })
        }
    } else {
        let json_str = row
            .new_product_json
            .as_deref()
            .ok_or_else(|| AppError::validation("Falta definición de producto nuevo."))?;
        let new_prod: NewProductInput = serde_json::from_str(json_str)
            .map_err(|e| AppError::db("Error al leer JSON de producto nuevo", e))?;
        let unit = units::find_unit_by_id_svc(conn, &new_prod.unit_id)?;
        let selected_pres = row
            .presentation_id
            .as_deref()
            .and_then(|pid| {
                new_prod
                    .presentations
                    .iter()
                    .find(|p| p.id.as_deref() == Some(pid))
            })
            .or_else(|| new_prod.presentations.iter().find(|p| p.is_base))
            .ok_or_else(|| {
                AppError::validation("Falta la presentación seleccionada en el producto nuevo.")
            })?
            .clone();

        let quantity_base = row.pack_count * selected_pres.units_per_pack;
        let raw_cost_cents = row.cost_input_cents.unwrap_or(row.pack_cost_cents);
        let line_total_cents = row.line_total_cents.unwrap_or_else(|| {
            util::compute_purchase_line_cost(
                row.pack_count,
                selected_pres.units_per_pack,
                unit.scale,
                &row.cost_input_mode,
                raw_cost_cents,
                row.discount_bps,
                row.iva_bps,
            )
            .line_total_cents
        });
        let unit_cost_mcents = util::compute_unit_cost_mcents(line_total_cents, quantity_base);
        let image_preview_path = new_prod
            .image_source_path
            .as_deref()
            .filter(|p| std::path::Path::new(p).is_file())
            .map(|p| {
                util::clean_abs_path(std::path::Path::new(p))
                    .to_string_lossy()
                    .to_string()
            });

        Ok(DraftPurchaseItemDto {
            id: row.id,
            draft_id: row.draft_id,
            barcode: row.barcode,
            product_id: None,
            presentation_id: selected_pres.id.clone(),
            new_presentation: None,
            is_new_product: true,
            is_new_presentation: !selected_pres.is_base,
            product_name: new_prod.name.clone(),
            presentation_name: selected_pres.name,
            units_per_pack: selected_pres.units_per_pack,
            is_base_presentation: selected_pres.is_base,
            sale_price_cents: selected_pres.sale_price_cents,
            unit_id: unit.id,
            unit_code: unit.code,
            unit_symbol: unit.symbol,
            unit_scale: unit.scale,
            is_perishable: new_prod.is_perishable,
            image_preview_path,
            new_product: Some(new_prod),
            pack_count: row.pack_count,
            pack_cost_cents: row.pack_cost_cents,
            cost_input_mode: row.cost_input_mode,
            cost_input_cents: raw_cost_cents,
            discount_bps: row.discount_bps,
            iva_bps: row.iva_bps,
            quantity_base,
            line_total_cents,
            unit_cost_mcents,
            current_unit_cost_mcents: None,
            current_cost_from_system: false,
            cost_alert_pct: 5.0,
            expiry_date: row.expiry_date,
            created_at: row.created_at,
        })
    }
}

pub(crate) fn load_raw_draft_items(
    conn: &Connection,
    draft_id: &str,
) -> AppResult<Vec<RawDraftItemRow>> {
    let mut stmt = conn
        .prepare(
            "SELECT id, draft_id, barcode, product_id, presentation_id,
                    new_product_json, new_presentation_json,
                    pack_count, pack_cost_cents,
                    cost_input_mode, cost_input_cents, discount_bps, iva_bps, line_total_cents,
                    expiry_date, created_at
             FROM draft_purchase_item
             WHERE draft_id = ?1
             ORDER BY rowid ASC",
        )
        .map_err(|e| AppError::db("Error al consultar líneas del borrador", e))?;

    let rows = stmt
        .query_map([draft_id], |r| {
            Ok(RawDraftItemRow {
                id: r.get(0)?,
                draft_id: r.get(1)?,
                barcode: r.get(2)?,
                product_id: r.get(3)?,
                presentation_id: r.get(4)?,
                new_product_json: r.get(5)?,
                new_presentation_json: r.get(6)?,
                pack_count: r.get(7)?,
                pack_cost_cents: r.get(8)?,
                cost_input_mode: r.get(9)?,
                cost_input_cents: r.get(10)?,
                discount_bps: r.get(11)?,
                iva_bps: r.get(12)?,
                line_total_cents: r.get(13)?,
                expiry_date: r.get(14)?,
                created_at: r.get(15)?,
            })
        })
        .map_err(|e| AppError::db("Error al leer líneas del borrador", e))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| AppError::db("Error al mapear líneas del borrador", e))?;

    Ok(rows)
}

pub fn load_draft_price_changes(
    conn: &Connection,
    draft_id: &str,
) -> AppResult<Vec<DraftPriceChangeDto>> {
    let mut stmt = conn
        .prepare(
            "SELECT dpc.draft_id, pp.product_id, dpc.presentation_id, dpc.new_price_cents
             FROM draft_price_change dpc
             JOIN product_presentation pp ON pp.id = dpc.presentation_id
             WHERE dpc.draft_id = ?1
             ORDER BY dpc.rowid ASC",
        )
        .map_err(|e| AppError::db("Error al preparar consulta de precios del borrador", e))?;

    let rows = stmt
        .query_map([draft_id], |r| {
            Ok(DraftPriceChangeDto {
                draft_id: r.get(0)?,
                product_id: r.get(1)?,
                presentation_id: r.get(2)?,
                new_price_cents: r.get(3)?,
            })
        })
        .map_err(|e| AppError::db("Error al consultar precios del borrador", e))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| AppError::db("Error al mapear precios del borrador", e))?;

    Ok(rows)
}

pub fn load_draft_by_id(
    conn: &Connection,
    app_paths: &AppPaths,
    draft_id: &str,
) -> AppResult<DraftPurchaseDto> {
    let header = conn
        .query_row(
            "SELECT d.id, d.status, d.supplier_id, s.name,
                    d.document_number, d.purchase_date, d.default_iva_bps,
                    d.notes, d.created_at, d.updated_at
             FROM draft_purchase d
             LEFT JOIN supplier s ON s.id = d.supplier_id
             WHERE d.id = ?1",
            [draft_id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, Option<String>>(2)?,
                    r.get::<_, Option<String>>(3)?,
                    r.get::<_, Option<String>>(4)?,
                    r.get::<_, Option<String>>(5)?,
                    r.get::<_, i64>(6)?,
                    r.get::<_, Option<String>>(7)?,
                    r.get::<_, String>(8)?,
                    r.get::<_, String>(9)?,
                ))
            },
        )
        .optional()
        .map_err(|e| AppError::db("Error al consultar borrador", e))?
        .ok_or_else(AppError::draft_not_found)?;

    let raw_items = load_raw_draft_items(conn, &header.0)?;
    let mut items = Vec::with_capacity(raw_items.len());
    let mut total_cents = 0i64;

    for raw in raw_items {
        let hydrated = hydrate_draft_item(conn, app_paths, raw)?;
        total_cents += hydrated.line_total_cents;
        items.push(hydrated);
    }

    let price_changes = load_draft_price_changes(conn, &header.0)?;

    Ok(DraftPurchaseDto {
        id: header.0,
        status: header.1,
        supplier_id: header.2,
        supplier_name: header.3,
        document_number: header.4,
        purchase_date: header.5,
        default_iva_bps: header.6,
        notes: header.7,
        created_at: header.8,
        updated_at: header.9,
        items,
        price_changes,
        total_cents,
    })
}

pub fn peek_open_draft_svc(
    conn: &Connection,
    app_paths: &AppPaths,
) -> AppResult<Option<DraftPurchaseDto>> {
    let open_id: Option<String> = conn
        .query_row(
            "SELECT id FROM draft_purchase WHERE status = 'OPEN' LIMIT 1",
            [],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| AppError::db("Error al buscar borrador abierto", e))?;

    match open_id {
        Some(id) => Ok(Some(load_draft_by_id(conn, app_paths, &id)?)),
        None => Ok(None),
    }
}

pub fn open_draft_svc(
    conn: &Connection,
    app_paths: &AppPaths,
) -> AppResult<DraftPurchaseDto> {
    if let Some(existing) = peek_open_draft_svc(conn, app_paths)? {
        return Ok(existing);
    }

    let id = db::new_id();
    let now = db::now_utc_iso(conn).map_err(|e| AppError::db("Error al obtener fecha UTC", e))?;
    let today =
        db::today_local_iso(conn).map_err(|e| AppError::db("Error al obtener fecha local", e))?;

    conn.execute(
        "INSERT INTO draft_purchase (
            id, status, supplier_id, document_number,
            purchase_date, notes, created_at, updated_at
         ) VALUES (?1, 'OPEN', NULL, NULL, ?2, NULL, ?3, ?3)",
        (&id, &today, &now),
    )
    .map_err(|e| AppError::db("Error al crear borrador de ingreso", e))?;

    load_draft_by_id(conn, app_paths, &id)
}

fn ensure_draft_open(conn: &Connection, draft_id: &str) -> AppResult<()> {
    let status: Option<String> = conn
        .query_row(
            "SELECT status FROM draft_purchase WHERE id = ?1",
            [draft_id],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| AppError::db("Error al verificar borrador", e))?;

    match status.as_deref() {
        None => Err(AppError::draft_not_found()),
        Some("OPEN") => Ok(()),
        Some(_) => Err(AppError::draft_not_open()),
    }
}

pub fn update_draft_header_svc(
    conn: &Connection,
    app_paths: &AppPaths,
    draft_id: &str,
    input: UpdateDraftHeaderInput,
) -> AppResult<DraftPurchaseDto> {
    ensure_draft_open(conn, draft_id)?;

    let supplier_id = input
        .supplier_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    if let Some(ref sid) = supplier_id {
        let exists: bool = conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM supplier WHERE id = ?1 AND is_deleted = 0)",
                [sid],
                |r| r.get(0),
            )
            .map_err(|e| AppError::db("Error al validar proveedor", e))?;
        if !exists {
            return Err(AppError::supplier_not_found());
        }
    }

    let purchase_date = input
        .purchase_date
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    if let Some(ref pd) = purchase_date {
        util::validate_iso_date_format(pd)?;
    }

    let document_number = input
        .document_number
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let notes = input
        .notes
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    let default_iva_bps = match input.default_iva_bps {
        Some(v) => Some(util::validate_iva_bps(v)?),
        None => None,
    };

    let now = db::now_utc_iso(conn).map_err(|e| AppError::db("Error al obtener fecha UTC", e))?;
    conn.execute(
        "UPDATE draft_purchase
         SET supplier_id = ?1,
             document_number = ?2,
             purchase_date = ?3,
             notes = ?4,
             default_iva_bps = COALESCE(?5, default_iva_bps),
             updated_at = ?6
         WHERE id = ?7",
        (
            &supplier_id,
            &document_number,
            &purchase_date,
            &notes,
            &default_iva_bps,
            &now,
            draft_id,
        ),
    )
    .map_err(|e| AppError::db("Error al actualizar encabezado del borrador", e))?;

    load_draft_by_id(conn, app_paths, draft_id)
}

fn normalize_and_validate_expiry(
    is_perishable: bool,
    product_name: &str,
    raw_expiry: Option<&str>,
    today_iso: &str,
) -> AppResult<Option<String>> {
    let cleaned = raw_expiry.map(str::trim).filter(|s| !s.is_empty());

    if is_perishable {
        let raw = cleaned.ok_or_else(|| AppError::expiry_required(product_name))?;
        Ok(Some(util::validate_expiry_date(raw, today_iso)?))
    } else if cleaned.is_some() {
        Err(AppError::validation(
            "Un producto no perecedero no debe tener fecha de vencimiento.",
        ))
    } else {
        Ok(None)
    }
}

pub(crate) fn resolve_new_product_unit_barcode(
    np: &NewProductInput,
    scanned_barcode: &str,
) -> Option<String> {
    if let Some(explicit) = np
        .barcode
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return Some(explicit.to_string());
    }
    if np.unit_barcode_is_null {
        return None;
    }
    let trimmed = scanned_barcode.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

pub(crate) fn validate_and_prepare_new_product(
    conn: &Connection,
    np: &NewProductInput,
    product_barcode: &str,
) -> AppResult<(NewProductInput, i64, String)> {
    let name = np.name.trim().to_string();
    if name.is_empty() {
        return Err(AppError::validation(
            "El nombre del producto nuevo es obligatorio.",
        ));
    }
    let brand = np
        .brand
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    let unit = units::find_unit_by_id_svc(conn, &np.unit_id)?;
    let image_source_path = np
        .image_source_path
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    if np.presentations.is_empty() {
        return Err(AppError::validation(
            "El producto nuevo debe incluir al menos su presentación base.",
        ));
    }

    let base_count = np.presentations.iter().filter(|p| p.is_base).count();
    if base_count != 1 {
        return Err(AppError::validation(
            "El producto nuevo debe tener exactamente una presentación base.",
        ));
    }

    let clean_unit_barcode = resolve_new_product_unit_barcode(np, product_barcode);
    let prod_bc_norm = util::normalize_barcode(product_barcode);
    let mut seen_barcodes: HashSet<String> = HashSet::new();

    if let Some(ref ubc) = clean_unit_barcode {
        let ubc_norm = util::normalize_barcode(ubc);
        if np.unit_barcode_is_null
            && (ubc == product_barcode.trim() || (!ubc_norm.is_empty() && ubc_norm == prod_bc_norm))
        {
            return Err(AppError::barcode_duplicate(&name, ubc));
        }
        let dedup_key = if ubc_norm.is_empty() {
            ubc.clone()
        } else {
            ubc_norm
        };
        seen_barcodes.insert(dedup_key);
        presentations::check_barcode_available_across_tables(conn, ubc)?;
    }

    let mut cleaned_presentations = Vec::with_capacity(np.presentations.len());
    let mut base_id = String::new();

    for pres in &np.presentations {
        let pname = pres.name.trim().to_string();
        if pname.is_empty() {
            return Err(AppError::validation(
                "Todas las presentaciones deben tener nombre.",
            ));
        }
        if pres.sale_price_cents < 0 {
            return Err(AppError::invalid_price(
                "El precio de venta de cada presentación no puede ser negativo.",
            ));
        }

        let pbarcode = presentations::normalize_optional_barcode(pres.barcode.as_deref());
        presentations::validate_presentation_for_unit_scale(
            unit.scale,
            pres.is_base,
            pres.units_per_pack,
            pbarcode.as_deref(),
        )?;

        if let Some(ref bc) = pbarcode {
            let bnorm = util::normalize_barcode(bc);
            if !np.unit_barcode_is_null
                && (bc == product_barcode.trim() || (!bnorm.is_empty() && bnorm == prod_bc_norm))
            {
                return Err(AppError::barcode_duplicate(&name, bc));
            }
            let dedup_key = if bnorm.is_empty() {
                bc.clone()
            } else {
                bnorm
            };
            if !seen_barcodes.insert(dedup_key) {
                return Err(AppError::barcode_duplicate(&name, bc));
            }
            presentations::check_barcode_available_across_tables(conn, bc)?;
        }

        let pid = pres
            .id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(db::new_id);

        if pres.is_base {
            base_id = pid.clone();
        }

        cleaned_presentations.push(NewProductPresentationInput {
            id: Some(pid),
            name: pname,
            units_per_pack: pres.units_per_pack,
            barcode: pbarcode,
            is_base: pres.is_base,
            sale_price_cents: pres.sale_price_cents,
        });
    }

    if np.unit_barcode_is_null
        && !cleaned_presentations
            .iter()
            .any(|p| !p.is_base && p.barcode.is_some())
    {
        return Err(AppError::validation(
            "Asigná el código escaneado a una presentación en caja.",
        ));
    }

    Ok((
        NewProductInput {
            name,
            brand,
            barcode: clean_unit_barcode,
            unit_id: unit.id,
            is_perishable: np.is_perishable,
            image_source_path,
            unit_barcode_is_null: np.unit_barcode_is_null,
            presentations: cleaned_presentations,
        },
        unit.scale,
        base_id,
    ))
}

fn validate_and_prepare_new_presentation(
    conn: &Connection,
    unit_scale: i64,
    existing_product_barcode: Option<&str>,
    npres: &NewPresentationInput,
) -> AppResult<NewPresentationInput> {
    let name = npres.name.trim().to_string();
    if name.is_empty() {
        return Err(AppError::validation(
            "El nombre de la presentación es obligatorio.",
        ));
    }
    if npres.sale_price_cents < 0 {
        return Err(AppError::invalid_price(
            "El precio de venta de la presentación no puede ser negativo.",
        ));
    }
    let barcode = presentations::normalize_optional_barcode(npres.barcode.as_deref());
    presentations::validate_presentation_for_unit_scale(
        unit_scale,
        false,
        npres.units_per_pack,
        barcode.as_deref(),
    )?;

    if let Some(ref bc) = barcode {
        presentations::check_barcode_available_across_tables(conn, bc)?;
    }

    let product_barcode =
        presentations::normalize_optional_barcode(npres.product_barcode.as_deref());
    if let Some(ref pbc) = product_barcode {
        if existing_product_barcode
            .map(str::trim)
            .is_some_and(|s| !s.is_empty())
        {
            return Err(AppError::product_barcode_exists());
        }
        if let Some(ref box_bc) = barcode {
            let pnorm = util::normalize_barcode(pbc);
            let bnorm = util::normalize_barcode(box_bc);
            if pbc.trim() == box_bc.trim() || (!pnorm.is_empty() && pnorm == bnorm) {
                return Err(AppError::barcode_duplicate(&name, pbc));
            }
        }
        presentations::check_barcode_available_across_tables(conn, pbc)?;
    }

    let id = npres
        .id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(db::new_id);

    Ok(NewPresentationInput {
        id: Some(id),
        name,
        units_per_pack: npres.units_per_pack,
        barcode,
        sale_price_cents: npres.sale_price_cents,
        product_barcode,
    })
}

pub fn draft_set_price_svc(
    conn: &Connection,
    draft_id: &str,
    presentation_id: &str,
    price_cents: Option<i64>,
) -> AppResult<Vec<DraftPriceChangeDto>> {
    ensure_draft_open(conn, draft_id)?;

    let product_id: String = conn
        .query_row(
            "SELECT pp.product_id
             FROM product_presentation pp
             JOIN product p ON p.id = pp.product_id
             WHERE pp.id = ?1 AND pp.is_deleted = 0 AND p.is_deleted = 0",
            [presentation_id],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| AppError::db("Error al consultar presentación", e))?
        .ok_or_else(|| {
            AppError::price_change_invalid("La presentación indicada no existe o fue archivada.")
        })?;

    let has_line_in_draft: bool = conn
        .query_row(
            "SELECT EXISTS(
                SELECT 1 FROM draft_purchase_item
                WHERE draft_id = ?1 AND product_id = ?2
             )",
            (draft_id, &product_id),
            |r| r.get(0),
        )
        .map_err(|e| AppError::db("Error al verificar líneas del producto en el borrador", e))?;

    if !has_line_in_draft {
        return Err(AppError::price_change_invalid(
            "El producto no tiene líneas cargadas en el borrador actual.",
        ));
    }

    match price_cents {
        None => {
            conn.execute(
                "DELETE FROM draft_price_change WHERE draft_id = ?1 AND presentation_id = ?2",
                (draft_id, presentation_id),
            )
            .map_err(|e| AppError::db("Error al quitar cambio de precio del borrador", e))?;
        }
        Some(cents) => {
            if !(0..products::MAX_SALE_PRICE_CENTS).contains(&cents) {
                return Err(AppError::invalid_price(
                    "El precio de venta nuevo debe ser mayor o igual a $0 y menor a $100.000.000.",
                ));
            }
            let current_price: Option<i64> = conn
                .query_row(
                    "SELECT price_cents FROM sale_price WHERE presentation_id = ?1 AND end_date IS NULL",
                    [presentation_id],
                    |r| r.get(0),
                )
                .optional()
                .map_err(|e| AppError::db("Error al consultar precio de venta vigente", e))?;

            if current_price == Some(cents) {
                conn.execute(
                    "DELETE FROM draft_price_change WHERE draft_id = ?1 AND presentation_id = ?2",
                    (draft_id, presentation_id),
                )
                .map_err(|e| AppError::db("Error al limpiar cambio de precio sin modificación", e))?;
            } else {
                conn.execute(
                    "INSERT INTO draft_price_change (draft_id, presentation_id, new_price_cents)
                     VALUES (?1, ?2, ?3)
                     ON CONFLICT(draft_id, presentation_id) DO UPDATE SET new_price_cents = excluded.new_price_cents",
                    (draft_id, presentation_id, cents),
                )
                .map_err(|e| AppError::db("Error al guardar cambio de precio en el borrador", e))?;
            }
        }
    }

    let now = db::now_utc_iso(conn).map_err(|e| AppError::db("Error al obtener fecha UTC", e))?;
    conn.execute(
        "UPDATE draft_purchase SET updated_at = ?1 WHERE id = ?2",
        (&now, draft_id),
    )
    .map_err(|e| AppError::db("Error al actualizar borrador", e))?;

    load_draft_price_changes(conn, draft_id)
}

pub fn cost_alert_preview_svc(
    conn: &Connection,
    product_id: &str,
    presentation_id: &str,
    pack_cost_cents: i64,
    draft_id: Option<&str>,
    draft_prices: Option<&HashMap<String, i64>>,
) -> AppResult<CostAlertPreviewDto> {
    if pack_cost_cents < 0 {
        return Err(AppError::invalid_price("El costo no puede ser negativo."));
    }
    if let Some(prices) = draft_prices {
        for &p in prices.values() {
            if !(0..products::MAX_SALE_PRICE_CENTS).contains(&p) {
                return Err(AppError::invalid_price(
                    "El precio de venta no puede ser negativo.",
                ));
            }
        }
    }

    let (unit_scale, unit_symbol, units_per_pack): (i64, String, i64) = conn
        .query_row(
            "SELECT u.scale, u.symbol, pp.units_per_pack
             FROM product p
             JOIN unit u ON u.id = p.unit_id
             JOIN product_presentation pp ON pp.product_id = p.id
             WHERE p.id = ?1 AND p.is_deleted = 0
               AND pp.id = ?2 AND pp.is_deleted = 0",
            (product_id, presentation_id),
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()
        .map_err(|e| AppError::db("Error al consultar presentación para alerta de costo", e))?
        .ok_or_else(|| AppError::validation("El producto o presentación indicado no existe."))?;

    let prev_info: Option<(i64, bool)> = conn
        .query_row(
            "SELECT pp.unit_cost_mcents, COALESCE(sup.is_system, 0)
             FROM purchase_price pp
             LEFT JOIN purchase pur ON pur.id = pp.purchase_id
             LEFT JOIN supplier sup ON sup.id = pur.supplier_id
             WHERE pp.product_id = ?1 AND pp.end_date IS NULL",
            [product_id],
            |r| Ok((r.get(0)?, r.get::<_, i64>(1)? == 1)),
        )
        .optional()
        .map_err(|e| AppError::db("Error al consultar costo vigente", e))?;

    let cost_alert_pct = util::get_cost_alert_pct(conn);
    let from_system_supplier = prev_info.map(|(_, sys)| sys).unwrap_or(false);
    let qty_base_for_one_pack = if unit_scale > 1 {
        unit_scale.max(1)
    } else {
        units_per_pack.max(1)
    };

    let prev_pack_cost_cents = prev_info
        .map(|(mcents, _)| util::compute_slice_cost_cents(qty_base_for_one_pack, mcents));
    let new_unit_cost_mcents =
        util::compute_unit_cost_mcents(pack_cost_cents, qty_base_for_one_pack);
    let prev_unit_cost_cents = prev_info
        .map(|(mcents, _)| util::unit_cost_mcents_to_sale_unit_cents(mcents, unit_scale.max(1)));
    let new_unit_cost_cents =
        util::unit_cost_mcents_to_sale_unit_cents(new_unit_cost_mcents, unit_scale.max(1));

    let mut has_alert = false;
    let mut increase_pct: Option<i64> = None;

    if !from_system_supplier {
        if let Some((prev_mcents, _)) = prev_info {
            if let Some(pct) = util::compute_cost_increase_pct(prev_mcents, new_unit_cost_mcents) {
                if pct + 1e-9 >= cost_alert_pct {
                    has_alert = true;
                    increase_pct = Some((pct.round() as i64).max(1));
                }
            }
        }
    }

    // Load active presentations of this product + their current sale prices
    let mut pres_stmt = conn
        .prepare(
            "SELECT pp.id, pp.name, pp.units_per_pack, pp.is_base, sp.price_cents, sp.start_date
             FROM product_presentation pp
             LEFT JOIN sale_price sp ON sp.presentation_id = pp.id AND sp.end_date IS NULL
             WHERE pp.product_id = ?1 AND pp.is_deleted = 0
             ORDER BY pp.is_base DESC, pp.units_per_pack ASC, pp.name ASC",
        )
        .map_err(|e| AppError::db("Error al preparar consulta de presentaciones", e))?;

    let raw_pres: Vec<(String, String, i64, bool, Option<i64>, Option<String>)> = pres_stmt
        .query_map([product_id], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get::<_, i64>(3)? == 1,
                r.get(4)?,
                r.get(5)?,
            ))
        })
        .map_err(|e| AppError::db("Error al consultar presentaciones del producto", e))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| AppError::db("Error al mapear presentaciones del producto", e))?;

    let resolved_draft_id: Option<String> = match draft_id {
        Some(id) if !id.trim().is_empty() => Some(id.trim().to_string()),
        _ => conn
            .query_row(
                "SELECT id FROM draft_purchase WHERE status = 'OPEN' LIMIT 1",
                [],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| AppError::db("Error al buscar borrador abierto", e))?,
    };

    let mut effective_draft_map: HashMap<String, i64> = HashMap::new();
    if let Some(prices) = draft_prices {
        for (pid_key, &val) in prices {
            effective_draft_map.insert(pid_key.clone(), val);
        }
    } else if let Some(ref did) = resolved_draft_id {
        let mut dpc_stmt = conn
            .prepare(
                "SELECT dpc.presentation_id, dpc.new_price_cents
                 FROM draft_price_change dpc
                 JOIN product_presentation pp ON pp.id = dpc.presentation_id
                 WHERE dpc.draft_id = ?1 AND pp.product_id = ?2",
            )
            .map_err(|e| AppError::db("Error al preparar consulta de draft_price_change", e))?;
        let dpc_rows = dpc_stmt
            .query_map((did, product_id), |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
            })
            .map_err(|e| AppError::db("Error al consultar draft_price_change", e))?;
        for row in dpc_rows {
            let (pid_key, val) =
                row.map_err(|e| AppError::db("Error al leer draft_price_change", e))?;
            effective_draft_map.insert(pid_key, val);
        }
    }

    let check_res = products::pricing::price_check_svc(
        conn,
        product_id,
        &effective_draft_map,
        "INGRESO",
        true,
        Some(new_unit_cost_mcents),
    )?;

    let mut presentations = Vec::with_capacity(raw_pres.len());
    for (pid, pname, upp, is_base, cur_sale_opt, cur_since) in raw_pres {
        let pres_qty_base = if unit_scale > 1 {
            unit_scale.max(1)
        } else {
            upp.max(1)
        };
        let prev_pres_cost =
            prev_info.map(|(mcents, _)| util::compute_slice_cost_cents(pres_qty_base, mcents));
        let new_pres_cost = util::compute_slice_cost_cents(pres_qty_base, new_unit_cost_mcents);
        let draft_new_price_cents = effective_draft_map.get(&pid).copied();

        let suggested_sale_price_cents = if has_alert {
            if let (Some(prev_c), Some(cur_sale)) = (prev_pres_cost, cur_sale_opt) {
                if prev_c > 0 && cur_sale > 0 {
                    let num = (new_pres_cost as i128) * (cur_sale as i128);
                    let den = (prev_c as i128) * 100;
                    let rounded_pesos = (num + den - 1) / den;
                    Some((rounded_pesos * 100) as i64)
                } else {
                    None
                }
            } else {
                None
            }
        } else {
            None
        };

        let mut pres_warnings: Vec<String> = Vec::new();
        for w in &check_res.warnings {
            if w.presentation_id == pid && !pres_warnings.iter().any(|x| x == w.code) {
                pres_warnings.push(w.code.to_string());
            }
        }

        presentations.push(CostAlertPresentationPreviewDto {
            presentation_id: pid,
            name: pname,
            units_per_pack: upp,
            is_base,
            current_sale_price_cents: cur_sale_opt,
            current_sale_price_since: cur_since,
            draft_new_price_cents,
            prev_cost_cents: prev_pres_cost,
            new_cost_cents: new_pres_cost,
            suggested_sale_price_cents,
            warnings: pres_warnings,
        });
    }

    Ok(CostAlertPreviewDto {
        has_alert,
        prev_unit_cost_cents,
        new_unit_cost_cents,
        unit_symbol,
        prev_pack_cost_cents,
        new_pack_cost_cents: pack_cost_cents,
        increase_pct,
        cost_alert_pct,
        from_system_supplier,
        presentations,
        warnings: check_res.warnings,
    })
}

pub fn add_draft_item_svc(
    conn: &Connection,
    app_paths: &AppPaths,
    draft_id: &str,
    input: AddDraftItemInput,
) -> AppResult<DraftPurchaseItemDto> {
    ensure_draft_open(conn, draft_id)?;

    if input.pack_count <= 0 {
        return Err(AppError::invalid_quantity(
            "La cantidad debe ser mayor a cero.",
        ));
    }
    let raw_cost_cents = input.cost_input_cents.unwrap_or(input.pack_cost_cents);
    if raw_cost_cents < 0 {
        return Err(AppError::invalid_price(
            "El costo no puede ser negativo.",
        ));
    }
    let raw_mode = input.cost_input_mode.as_deref().unwrap_or("PACK");
    let validated_mode = util::validate_cost_input_mode(raw_mode)?;
    let discount_bps = util::validate_discount_bps(input.discount_bps.unwrap_or(0))?;
    let iva_bps = util::validate_iva_bps(input.iva_bps.unwrap_or(0))?;
    if input.product_id.is_some() == input.new_product.is_some() {
        return Err(AppError::validation(
            "La línea debe indicar exactamente un producto existente o un producto nuevo.",
        ));
    }
    if input.presentation_id.is_some() && input.new_presentation.is_some() {
        return Err(AppError::validation(
            "Indicá una presentación existente o una presentación nueva, no ambas.",
        ));
    }

    let barcode = input.barcode.trim().to_string();
    if barcode.is_empty() {
        return Err(AppError::validation("El código de barras es obligatorio."));
    }

    let today_iso =
        db::today_local_iso(conn).map_err(|e| AppError::db("Error al obtener fecha local", e))?;
    let now = db::now_utc_iso(conn).map_err(|e| AppError::db("Error al obtener fecha UTC", e))?;

    let (
        product_id,
        presentation_id,
        new_product_json,
        new_presentation_json,
        product_name,
        is_perishable,
        resolved_unit_scale,
        resolved_units_per_pack,
    ) = if let Some(ref pid) = input.product_id {
        let prod_row = conn
            .query_row(
                "SELECT p.name, p.is_perishable, u.scale, p.barcode
                 FROM product p
                 JOIN unit u ON u.id = p.unit_id
                 WHERE p.id = ?1 AND p.is_deleted = 0",
                [pid],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, i64>(1)? == 1,
                        r.get::<_, i64>(2)?,
                        r.get::<_, Option<String>>(3)?,
                    ))
                },
            )
            .optional()
            .map_err(|e| AppError::db("Error al validar producto existente", e))?
            .ok_or_else(|| AppError::validation("El producto seleccionado no existe."))?;

        let (pname, perishable, unit_scale, existing_product_barcode) = prod_row;

        if let Some(ref pres_id) = input.presentation_id {
            let upp: i64 = conn
                .query_row(
                    "SELECT units_per_pack FROM product_presentation
                     WHERE id = ?1 AND product_id = ?2 AND is_deleted = 0",
                    (pres_id, pid),
                    |r| r.get(0),
                )
                .optional()
                .map_err(|e| AppError::db("Error al validar presentación", e))?
                .ok_or_else(|| {
                    AppError::validation("La presentación indicada no pertenece al producto.")
                })?;
            (
                Some(pid.clone()),
                Some(pres_id.clone()),
                None,
                None,
                pname,
                perishable,
                unit_scale,
                upp,
            )
        } else if let Some(ref npres) = input.new_presentation {
            let clean_npres = validate_and_prepare_new_presentation(
                conn,
                unit_scale,
                existing_product_barcode.as_deref(),
                npres,
            )?;
            if let Some(ref pbc) = clean_npres.product_barcode {
                let pnorm = util::normalize_barcode(pbc);
                for sib in load_raw_draft_items(conn, draft_id)? {
                    if sib.product_id.as_deref() == Some(pid.as_str()) {
                        if let Some(ref sjson) = sib.new_presentation_json {
                            if let Ok(snpres) = serde_json::from_str::<NewPresentationInput>(sjson) {
                                if let Some(ref spbc) = snpres.product_barcode {
                                    let snorm = util::normalize_barcode(spbc);
                                    if spbc.trim() != pbc.trim()
                                        && (pnorm.is_empty() || snorm != pnorm)
                                    {
                                        return Err(AppError::validation(
                                            "Ya hay otro código de barras de unidad pendiente para este producto en el borrador.",
                                        ));
                                    }
                                }
                            }
                        }
                    }
                }
            }
            let mut barcodes_to_check: Vec<String> = Vec::new();
            if let Some(ref bc) = clean_npres.barcode {
                barcodes_to_check.push(bc.clone());
            }
            if let Some(ref pbc) = clean_npres.product_barcode {
                barcodes_to_check.push(pbc.clone());
            }
            if !barcodes_to_check.is_empty() {
                check_draft_barcode_conflicts(
                    conn,
                    draft_id,
                    None,
                    &barcodes_to_check,
                    None,
                    clean_npres.id.as_deref(),
                )?;
            }
            let upp = clean_npres.units_per_pack;
            let json = serde_json::to_string(&clean_npres)
                .map_err(|e| AppError::db("Error al serializar presentación nueva", e))?;
            (
                Some(pid.clone()),
                None,
                None,
                Some(json),
                pname,
                perishable,
                unit_scale,
                upp,
            )
        } else {
            return Err(AppError::validation(
                "Seleccioná una presentación para el producto.",
            ));
        }
    } else {
        if input.new_presentation.is_some() {
            return Err(AppError::validation(
                "Las presentaciones de un producto nuevo se definen dentro de ese producto.",
            ));
        }
        let raw_np = input.new_product.as_ref().unwrap();
        let (clean_np, new_scale, base_pres_id) =
            validate_and_prepare_new_product(conn, raw_np, &barcode)?;
        let mut all_new_barcodes: Vec<String> = Vec::new();
        if let Some(ref ubc) = clean_np.barcode {
            all_new_barcodes.push(ubc.clone());
        }
        for p in &clean_np.presentations {
            if let Some(ref bc) = p.barcode {
                all_new_barcodes.push(bc.clone());
            }
        }
        let allow_key = product_key_for_draft_item(None, &barcode);
        check_draft_barcode_conflicts(
            conn,
            draft_id,
            None,
            &all_new_barcodes,
            Some(&allow_key),
            None,
        )?;

        let selected_pres_id = input
            .presentation_id
            .as_deref()
            .filter(|id| {
                clean_np
                    .presentations
                    .iter()
                    .any(|p| p.id.as_deref() == Some(*id))
            })
            .map(str::to_string)
            .unwrap_or(base_pres_id);

        let selected_upp = clean_np
            .presentations
            .iter()
            .find(|p| p.id.as_deref() == Some(selected_pres_id.as_str()))
            .map(|p| p.units_per_pack)
            .unwrap_or(1);

        let json = serde_json::to_string(&clean_np)
            .map_err(|e| AppError::db("Error al serializar producto nuevo", e))?;
        (
            None,
            Some(selected_pres_id),
            Some(json),
            None,
            clean_np.name,
            clean_np.is_perishable,
            new_scale,
            selected_upp,
        )
    };

    let effective_mode = if (resolved_unit_scale > 1 || resolved_units_per_pack <= 1)
        && validated_mode == "UNIT"
    {
        "PACK"
    } else {
        validated_mode
    };
    let breakdown = util::compute_purchase_line_cost(
        input.pack_count,
        resolved_units_per_pack,
        resolved_unit_scale,
        effective_mode,
        raw_cost_cents,
        discount_bps,
        iva_bps,
    );

    let expiry_date = normalize_and_validate_expiry(
        is_perishable,
        &product_name,
        input.expiry_date.as_deref(),
        &today_iso,
    )?;

    let candidate_raw = RawDraftItemRow {
        id: String::new(),
        draft_id: draft_id.to_string(),
        barcode: barcode.clone(),
        product_id: product_id.clone(),
        presentation_id: presentation_id.clone(),
        new_product_json: new_product_json.clone(),
        new_presentation_json: new_presentation_json.clone(),
        pack_count: input.pack_count,
        pack_cost_cents: breakdown.effective_pack_cost_cents,
        cost_input_mode: effective_mode.to_string(),
        cost_input_cents: Some(raw_cost_cents),
        discount_bps,
        iva_bps,
        line_total_cents: Some(breakdown.line_total_cents),
        expiry_date: expiry_date.clone(),
        created_at: now.clone(),
    };

    let target_prod_key = product_key_for_draft_item(product_id.as_deref(), &barcode);
    let target_pres_key = presentation_key_for_draft_item(&candidate_raw);
    let existing_rows = load_raw_draft_items(conn, draft_id)?;

    if let Some(sibling) = existing_rows.into_iter().find(|r| {
        product_key_for_draft_item(r.product_id.as_deref(), &r.barcode) == target_prod_key
            && presentation_key_for_draft_item(r) == target_pres_key
            && r.expiry_date == expiry_date
    }) {
        if sibling.pack_cost_cents != breakdown.effective_pack_cost_cents {
            return Err(AppError::cost_mismatch(&product_name));
        }

        let next_pack_count = sibling
            .pack_count
            .checked_add(input.pack_count)
            .ok_or_else(|| AppError::invalid_quantity("Cantidad fuera de rango."))?;

        let sib_raw_cost = sibling.cost_input_cents.unwrap_or(sibling.pack_cost_cents);
        let sib_line_total = sibling.line_total_cents.unwrap_or_else(|| {
            util::compute_purchase_line_cost(
                sibling.pack_count,
                resolved_units_per_pack,
                resolved_unit_scale,
                &sibling.cost_input_mode,
                sib_raw_cost,
                sibling.discount_bps,
                sibling.iva_bps,
            )
            .line_total_cents
        });

        let (merged_mode, merged_input_cents, merged_disc_bps, merged_iva_bps, merged_line_total) =
            if sibling.cost_input_mode == effective_mode
                && sib_raw_cost == raw_cost_cents
                && sibling.discount_bps == discount_bps
                && sibling.iva_bps == iva_bps
                && effective_mode != "SUBTOTAL"
            {
                let lt = util::compute_purchase_line_cost(
                    next_pack_count,
                    resolved_units_per_pack,
                    resolved_unit_scale,
                    effective_mode,
                    raw_cost_cents,
                    discount_bps,
                    iva_bps,
                )
                .line_total_cents;
                (effective_mode, raw_cost_cents, discount_bps, iva_bps, lt)
            } else if sibling.cost_input_mode == "SUBTOTAL"
                && effective_mode == "SUBTOTAL"
                && sibling.discount_bps == discount_bps
                && sibling.iva_bps == iva_bps
            {
                let summed_input = sib_raw_cost
                    .checked_add(raw_cost_cents)
                    .ok_or_else(|| AppError::invalid_price("Costo fuera de rango."))?;
                let lt = util::compute_purchase_line_cost(
                    next_pack_count,
                    resolved_units_per_pack,
                    resolved_unit_scale,
                    "SUBTOTAL",
                    summed_input,
                    discount_bps,
                    iva_bps,
                )
                .line_total_cents;
                ("SUBTOTAL", summed_input, discount_bps, iva_bps, lt)
            } else {
                let summed_lt = sib_line_total
                    .checked_add(breakdown.line_total_cents)
                    .ok_or_else(|| AppError::invalid_price("Costo fuera de rango."))?;
                ("SUBTOTAL", summed_lt, 0, 0, summed_lt)
            };

        conn.execute(
            "UPDATE draft_purchase_item
             SET pack_count = ?1,
                 cost_input_mode = ?2,
                 cost_input_cents = ?3,
                 discount_bps = ?4,
                 iva_bps = ?5,
                 line_total_cents = ?6
             WHERE id = ?7",
            (
                next_pack_count,
                merged_mode,
                merged_input_cents,
                merged_disc_bps,
                merged_iva_bps,
                merged_line_total,
                &sibling.id,
            ),
        )
        .map_err(|e| AppError::db("Error al sumar cantidad en línea existente", e))?;
        conn.execute(
            "UPDATE draft_purchase SET updated_at = ?1 WHERE id = ?2",
            (&now, draft_id),
        )
        .map_err(|e| AppError::db("Error al actualizar borrador", e))?;

        let updated_raw = load_raw_draft_item_by_id(conn, &sibling.id)?;
        return hydrate_draft_item(conn, app_paths, updated_raw);
    }

    let item_id = db::new_id();
    conn.execute(
        "INSERT INTO draft_purchase_item (
            id, draft_id, barcode, product_id, presentation_id,
            new_product_json, new_presentation_json,
            pack_count, pack_cost_cents,
            cost_input_mode, cost_input_cents, discount_bps, iva_bps, line_total_cents,
            expiry_date, created_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)",
        (
            &item_id,
            draft_id,
            &barcode,
            &product_id,
            &presentation_id,
            &new_product_json,
            &new_presentation_json,
            input.pack_count,
            breakdown.effective_pack_cost_cents,
            effective_mode,
            raw_cost_cents,
            discount_bps,
            iva_bps,
            breakdown.line_total_cents,
            &expiry_date,
            &now,
        ),
    )
    .map_err(|e| AppError::db("Error al agregar línea al borrador", e))?;

    conn.execute(
        "UPDATE draft_purchase SET updated_at = ?1 WHERE id = ?2",
        (&now, draft_id),
    )
    .map_err(|e| AppError::db("Error al actualizar borrador", e))?;

    let inserted = RawDraftItemRow {
        id: item_id,
        draft_id: draft_id.to_string(),
        barcode,
        product_id,
        presentation_id,
        new_product_json,
        new_presentation_json,
        pack_count: input.pack_count,
        pack_cost_cents: breakdown.effective_pack_cost_cents,
        cost_input_mode: effective_mode.to_string(),
        cost_input_cents: Some(raw_cost_cents),
        discount_bps,
        iva_bps,
        line_total_cents: Some(breakdown.line_total_cents),
        expiry_date,
        created_at: now,
    };

    hydrate_draft_item(conn, app_paths, inserted)
}

fn load_raw_draft_item_by_id(conn: &Connection, item_id: &str) -> AppResult<RawDraftItemRow> {
    conn.query_row(
        "SELECT id, draft_id, barcode, product_id, presentation_id,
                new_product_json, new_presentation_json,
                pack_count, pack_cost_cents,
                cost_input_mode, cost_input_cents, discount_bps, iva_bps, line_total_cents,
                expiry_date, created_at
         FROM draft_purchase_item WHERE id = ?1",
        [item_id],
        |r| {
            Ok(RawDraftItemRow {
                id: r.get(0)?,
                draft_id: r.get(1)?,
                barcode: r.get(2)?,
                product_id: r.get(3)?,
                presentation_id: r.get(4)?,
                new_product_json: r.get(5)?,
                new_presentation_json: r.get(6)?,
                pack_count: r.get(7)?,
                pack_cost_cents: r.get(8)?,
                cost_input_mode: r.get(9)?,
                cost_input_cents: r.get(10)?,
                discount_bps: r.get(11)?,
                iva_bps: r.get(12)?,
                line_total_cents: r.get(13)?,
                expiry_date: r.get(14)?,
                created_at: r.get(15)?,
            })
        },
    )
    .optional()
    .map_err(|e| AppError::db("Error al buscar línea", e))?
    .ok_or_else(AppError::item_not_found)
}

struct PreparedSiblingNewProductUpdate {
    id: String,
    presentation_id: String,
    pack_count: i64,
    pack_cost_cents: i64,
    cost_input_mode: String,
    cost_input_cents: i64,
    discount_bps: i64,
    iva_bps: i64,
    line_total_cents: i64,
    expiry_date: Option<String>,
}

pub fn update_draft_item_svc(
    conn: &Connection,
    app_paths: &AppPaths,
    item_id: &str,
    input: UpdateDraftItemInput,
) -> AppResult<DraftPurchaseItemDto> {
    if input.pack_count <= 0 {
        return Err(AppError::invalid_quantity(
            "La cantidad debe ser mayor a cero.",
        ));
    }
    let raw_cost_cents = input.cost_input_cents.unwrap_or(input.pack_cost_cents);
    if raw_cost_cents < 0 {
        return Err(AppError::invalid_price(
            "El costo no puede ser negativo.",
        ));
    }
    let raw_mode = input.cost_input_mode.as_deref().unwrap_or("PACK");
    let validated_mode = util::validate_cost_input_mode(raw_mode)?;
    let discount_bps = util::validate_discount_bps(input.discount_bps.unwrap_or(0))?;
    let iva_bps = util::validate_iva_bps(input.iva_bps.unwrap_or(0))?;
    if input.presentation_id.is_some() && input.new_presentation.is_some() {
        return Err(AppError::validation(
            "Indicá una presentación existente o nueva, no ambas.",
        ));
    }

    let current = load_raw_draft_item_by_id(conn, item_id)?;
    ensure_draft_open(conn, &current.draft_id)?;

    let today_iso =
        db::today_local_iso(conn).map_err(|e| AppError::db("Error al obtener fecha local", e))?;
    let now = db::now_utc_iso(conn).map_err(|e| AppError::db("Error al obtener fecha UTC", e))?;
    let target_prod_key = product_key_for_draft_item(current.product_id.as_deref(), &current.barcode);
    let siblings = load_raw_draft_items(conn, &current.draft_id)?;

    let mut next_pres_id: Option<String> = None;
    let mut next_new_product_json: Option<String> = None;
    let mut next_new_pres_json: Option<String> = None;
    let expiry_date: Option<String>;
    let mut final_pack_count = input.pack_count;
    let final_effective_mode: &'static str;
    let mut final_input_cents = raw_cost_cents;
    let mut final_discount_bps = discount_bps;
    let mut final_iva_bps = iva_bps;
    let final_pack_cost_cents: i64;
    let mut final_line_total_cents: i64;
    let mut delete_ids: Vec<String> = Vec::new();
    let mut sibling_new_prod_updates: Vec<PreparedSiblingNewProductUpdate> = Vec::new();
    let mut sibling_new_pres_updates: Vec<(String, String)> = Vec::new();

    if let Some(ref pid) = current.product_id {
        if input.new_product.is_some() {
            return Err(AppError::validation(
                "No se pueden modificar los datos de un producto existente desde el borrador.",
            ));
        }

        let prod_row = conn
            .query_row(
                "SELECT p.name, p.is_perishable, u.scale, p.barcode
                 FROM product p
                 JOIN unit u ON u.id = p.unit_id
                 WHERE p.id = ?1 AND p.is_deleted = 0",
                [pid],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, i64>(1)? == 1,
                        r.get::<_, i64>(2)?,
                        r.get::<_, Option<String>>(3)?,
                    ))
                },
            )
            .optional()
            .map_err(|e| AppError::db("Error al validar producto", e))?
            .ok_or_else(|| AppError::validation("El producto ya no existe."))?;

        let (pname, perishable, unit_scale, existing_product_barcode) = prod_row;

        let mut updated_inline_pres_id: Option<String> = None;
        let resolved_units_per_pack: i64;
        if let Some(ref pres_id) = input.presentation_id {
            let upp: i64 = conn
                .query_row(
                    "SELECT units_per_pack FROM product_presentation
                     WHERE id = ?1 AND product_id = ?2 AND is_deleted = 0",
                    (pres_id, pid),
                    |r| r.get(0),
                )
                .optional()
                .map_err(|e| AppError::db("Error al validar presentación", e))?
                .ok_or_else(|| {
                    AppError::validation("La presentación indicada no pertenece al producto.")
                })?;
            next_pres_id = Some(pres_id.clone());
            resolved_units_per_pack = upp;
        } else if let Some(ref npres) = input.new_presentation {
            let clean_npres = validate_and_prepare_new_presentation(
                conn,
                unit_scale,
                existing_product_barcode.as_deref(),
                npres,
            )?;
            if let Some(ref pbc) = clean_npres.product_barcode {
                let pnorm = util::normalize_barcode(pbc);
                for sib in &siblings {
                    if sib.id == current.id || sib.product_id.as_deref() != Some(pid) {
                        continue;
                    }
                    if let Some(ref sjson) = sib.new_presentation_json {
                        if let Ok(snpres) = serde_json::from_str::<NewPresentationInput>(sjson) {
                            if let Some(ref spbc) = snpres.product_barcode {
                                let snorm = util::normalize_barcode(spbc);
                                if spbc.trim() != pbc.trim()
                                    && (pnorm.is_empty() || snorm != pnorm)
                                {
                                    return Err(AppError::validation(
                                        "Ya hay otro código de barras de unidad pendiente para este producto en el borrador.",
                                    ));
                                }
                            }
                        }
                    }
                }
            }
            let mut barcodes_to_check: Vec<String> = Vec::new();
            if let Some(ref bc) = clean_npres.barcode {
                barcodes_to_check.push(bc.clone());
            }
            if let Some(ref pbc) = clean_npres.product_barcode {
                barcodes_to_check.push(pbc.clone());
            }
            if !barcodes_to_check.is_empty() {
                check_draft_barcode_conflicts(
                    conn,
                    &current.draft_id,
                    Some(item_id),
                    &barcodes_to_check,
                    None,
                    clean_npres.id.as_deref(),
                )?;
            }
            resolved_units_per_pack = clean_npres.units_per_pack;
            updated_inline_pres_id = clean_npres.id.clone();
            next_new_pres_json = Some(
                serde_json::to_string(&clean_npres)
                    .map_err(|e| AppError::db("Error al serializar presentación nueva", e))?,
            );
        } else {
            next_pres_id = current.presentation_id.clone();
            next_new_pres_json = current.new_presentation_json.clone();
            resolved_units_per_pack = if let Some(ref pres_id) = next_pres_id {
                conn.query_row(
                    "SELECT units_per_pack FROM product_presentation WHERE id = ?1",
                    [pres_id],
                    |r| r.get(0),
                )
                .optional()
                .map_err(|e| AppError::db("Error al consultar presentación", e))?
                .unwrap_or(1)
            } else if let Some(ref json_str) = next_new_pres_json {
                serde_json::from_str::<NewPresentationInput>(json_str)
                    .map(|p| p.units_per_pack)
                    .unwrap_or(1)
            } else {
                1
            };
        }

        let effective_mode = if (unit_scale > 1 || resolved_units_per_pack <= 1)
            && validated_mode == "UNIT"
        {
            "PACK"
        } else {
            validated_mode
        };
        let mut merged_mode = effective_mode;
        let breakdown = util::compute_purchase_line_cost(
            input.pack_count,
            resolved_units_per_pack,
            unit_scale,
            effective_mode,
            raw_cost_cents,
            discount_bps,
            iva_bps,
        );
        final_pack_cost_cents = breakdown.effective_pack_cost_cents;
        final_line_total_cents = breakdown.line_total_cents;

        expiry_date = normalize_and_validate_expiry(
            perishable,
            &pname,
            input.expiry_date.as_deref(),
            &today_iso,
        )?;

        let candidate = RawDraftItemRow {
            id: current.id.clone(),
            draft_id: current.draft_id.clone(),
            barcode: current.barcode.clone(),
            product_id: current.product_id.clone(),
            presentation_id: next_pres_id.clone(),
            new_product_json: None,
            new_presentation_json: next_new_pres_json.clone(),
            pack_count: input.pack_count,
            pack_cost_cents: breakdown.effective_pack_cost_cents,
            cost_input_mode: effective_mode.to_string(),
            cost_input_cents: Some(raw_cost_cents),
            discount_bps,
            iva_bps,
            line_total_cents: Some(breakdown.line_total_cents),
            expiry_date: expiry_date.clone(),
            created_at: current.created_at.clone(),
        };
        let target_pres_key = presentation_key_for_draft_item(&candidate);

        for sib in &siblings {
            if sib.id == current.id {
                continue;
            }
            if product_key_for_draft_item(sib.product_id.as_deref(), &sib.barcode)
                == target_prod_key
                && presentation_key_for_draft_item(sib) == target_pres_key
                && sib.expiry_date == expiry_date
            {
                if sib.pack_cost_cents != breakdown.effective_pack_cost_cents {
                    return Err(AppError::cost_mismatch(&pname));
                }
                final_pack_count = final_pack_count
                    .checked_add(sib.pack_count)
                    .ok_or_else(|| AppError::invalid_quantity("Cantidad fuera de rango."))?;
                let sib_raw_cost = sib.cost_input_cents.unwrap_or(sib.pack_cost_cents);
                let sib_lt = sib.line_total_cents.unwrap_or_else(|| {
                    util::compute_purchase_line_cost(
                        sib.pack_count,
                        resolved_units_per_pack,
                        unit_scale,
                        &sib.cost_input_mode,
                        sib_raw_cost,
                        sib.discount_bps,
                        sib.iva_bps,
                    )
                    .line_total_cents
                });
                if merged_mode == sib.cost_input_mode
                    && final_input_cents == sib_raw_cost
                    && final_discount_bps == sib.discount_bps
                    && final_iva_bps == sib.iva_bps
                    && merged_mode != "SUBTOTAL"
                {
                    final_line_total_cents = util::compute_purchase_line_cost(
                        final_pack_count,
                        resolved_units_per_pack,
                        unit_scale,
                        merged_mode,
                        final_input_cents,
                        final_discount_bps,
                        final_iva_bps,
                    )
                    .line_total_cents;
                } else if merged_mode == "SUBTOTAL"
                    && sib.cost_input_mode == "SUBTOTAL"
                    && final_discount_bps == sib.discount_bps
                    && final_iva_bps == sib.iva_bps
                {
                    final_input_cents = final_input_cents
                        .checked_add(sib_raw_cost)
                        .ok_or_else(|| AppError::invalid_price("Costo fuera de rango."))?;
                    final_line_total_cents = util::compute_purchase_line_cost(
                        final_pack_count,
                        resolved_units_per_pack,
                        unit_scale,
                        "SUBTOTAL",
                        final_input_cents,
                        final_discount_bps,
                        final_iva_bps,
                    )
                    .line_total_cents;
                } else {
                    let summed = final_line_total_cents
                        .checked_add(sib_lt)
                        .ok_or_else(|| AppError::invalid_price("Costo fuera de rango."))?;
                    merged_mode = "SUBTOTAL";
                    final_input_cents = summed;
                    final_discount_bps = 0;
                    final_iva_bps = 0;
                    final_line_total_cents = summed;
                }
                delete_ids.push(sib.id.clone());
            } else if let (Some(json), Some(inline_id)) =
                (&next_new_pres_json, &updated_inline_pres_id)
            {
                if sib.product_id.as_deref() == Some(pid) {
                    if let Some(ref sib_json) = sib.new_presentation_json {
                        if let Ok(sib_npres) = serde_json::from_str::<NewPresentationInput>(sib_json)
                        {
                            if sib_npres.id.as_deref() == Some(inline_id.as_str()) {
                                sibling_new_pres_updates.push((sib.id.clone(), json.clone()));
                            }
                        }
                    }
                }
            }
        }
        final_effective_mode = merged_mode;
    } else {
        if input.new_presentation.is_some() {
            return Err(AppError::validation(
                "Las presentaciones de un producto nuevo se definen dentro de ese producto.",
            ));
        }

        let old_unit_scale = current
            .new_product_json
            .as_deref()
            .and_then(|json| serde_json::from_str::<NewProductInput>(json).ok())
            .and_then(|old_np| units::find_unit_by_id_svc(conn, &old_np.unit_id).ok())
            .map(|u| u.scale);

        let parsed: NewProductInput = match input.new_product {
            Some(np) => np,
            None => serde_json::from_str(current.new_product_json.as_deref().unwrap_or("{}"))
                .map_err(|e| AppError::db("Error al leer producto nuevo", e))?,
        };
        let (clean_np, new_unit_scale, base_pres_id) =
            validate_and_prepare_new_product(conn, &parsed, &current.barcode)?;

        let mut all_new_barcodes: Vec<String> = Vec::new();
        if let Some(ref ubc) = clean_np.barcode {
            all_new_barcodes.push(ubc.clone());
        }
        for p in &clean_np.presentations {
            if let Some(ref bc) = p.barcode {
                all_new_barcodes.push(bc.clone());
            }
        }
        let allow_key = product_key_for_draft_item(None, &current.barcode);
        check_draft_barcode_conflicts(
            conn,
            &current.draft_id,
            Some(item_id),
            &all_new_barcodes,
            Some(&allow_key),
            None,
        )?;

        let selected_pres_id = input
            .presentation_id
            .as_deref()
            .or(current.presentation_id.as_deref())
            .filter(|id| {
                clean_np
                    .presentations
                    .iter()
                    .any(|p| p.id.as_deref() == Some(*id))
            })
            .map(str::to_string)
            .unwrap_or_else(|| base_pres_id.clone());

        let selected_upp = clean_np
            .presentations
            .iter()
            .find(|p| p.id.as_deref() == Some(selected_pres_id.as_str()))
            .map(|p| p.units_per_pack)
            .unwrap_or(1);

        let effective_mode = if (new_unit_scale > 1 || selected_upp <= 1)
            && validated_mode == "UNIT"
        {
            "PACK"
        } else {
            validated_mode
        };
        let mut merged_mode = effective_mode;
        let breakdown = util::compute_purchase_line_cost(
            input.pack_count,
            selected_upp,
            new_unit_scale,
            effective_mode,
            raw_cost_cents,
            discount_bps,
            iva_bps,
        );
        final_pack_cost_cents = breakdown.effective_pack_cost_cents;
        final_line_total_cents = breakdown.line_total_cents;

        expiry_date = normalize_and_validate_expiry(
            clean_np.is_perishable,
            &clean_np.name,
            input.expiry_date.as_deref(),
            &today_iso,
        )?;

        let old_scale = old_unit_scale.unwrap_or(new_unit_scale).max(1);
        let new_scale = new_unit_scale.max(1);
        let mut group_idx_by_key: std::collections::HashMap<(String, Option<String>), usize> =
            std::collections::HashMap::new();

        for sib in &siblings {
            if sib.id == current.id
                || sib.product_id.is_some()
                || product_key_for_draft_item(None, &sib.barcode) != target_prod_key
            {
                continue;
            }

            let sib_pres_id = sib
                .presentation_id
                .as_deref()
                .filter(|id| {
                    clean_np
                        .presentations
                        .iter()
                        .any(|p| p.id.as_deref() == Some(*id))
                })
                .map(str::to_string)
                .unwrap_or_else(|| base_pres_id.clone());

            let sib_upp = clean_np
                .presentations
                .iter()
                .find(|p| p.id.as_deref() == Some(sib_pres_id.as_str()))
                .map(|p| p.units_per_pack)
                .unwrap_or(1);

            let sib_expiry = if clean_np.is_perishable {
                let raw = sib
                    .expiry_date
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| AppError::expiry_required(&clean_np.name))?;
                Some(util::validate_expiry_date(raw, &today_iso)?)
            } else {
                None
            };

            let sib_pack_count = if old_scale != new_scale {
                (((sib.pack_count as i128 * new_scale as i128 + old_scale as i128 / 2)
                    / old_scale as i128)
                    .max(1)) as i64
            } else {
                sib.pack_count
            };

            let sib_raw_cost = sib.cost_input_cents.unwrap_or(sib.pack_cost_cents);
            let sib_mode = if (new_scale > 1 || sib_upp <= 1) && sib.cost_input_mode == "UNIT" {
                "PACK"
            } else {
                sib.cost_input_mode.as_str()
            };
            let sib_bd = util::compute_purchase_line_cost(
                sib_pack_count,
                sib_upp,
                new_scale,
                sib_mode,
                sib_raw_cost,
                sib.discount_bps,
                sib.iva_bps,
            );

            if sib_pres_id == selected_pres_id && sib_expiry == expiry_date {
                if sib_bd.effective_pack_cost_cents != breakdown.effective_pack_cost_cents {
                    return Err(AppError::cost_mismatch(&clean_np.name));
                }
                final_pack_count = final_pack_count
                    .checked_add(sib_pack_count)
                    .ok_or_else(|| AppError::invalid_quantity("Cantidad fuera de rango."))?;
                if merged_mode == sib_mode
                    && final_input_cents == sib_raw_cost
                    && final_discount_bps == sib.discount_bps
                    && final_iva_bps == sib.iva_bps
                    && merged_mode != "SUBTOTAL"
                {
                    final_line_total_cents = util::compute_purchase_line_cost(
                        final_pack_count,
                        sib_upp,
                        new_scale,
                        merged_mode,
                        final_input_cents,
                        final_discount_bps,
                        final_iva_bps,
                    )
                    .line_total_cents;
                } else if merged_mode == "SUBTOTAL"
                    && sib_mode == "SUBTOTAL"
                    && final_discount_bps == sib.discount_bps
                    && final_iva_bps == sib.iva_bps
                {
                    final_input_cents = final_input_cents
                        .checked_add(sib_raw_cost)
                        .ok_or_else(|| AppError::invalid_price("Costo fuera de rango."))?;
                    final_line_total_cents = util::compute_purchase_line_cost(
                        final_pack_count,
                        sib_upp,
                        new_scale,
                        "SUBTOTAL",
                        final_input_cents,
                        final_discount_bps,
                        final_iva_bps,
                    )
                    .line_total_cents;
                } else {
                    let summed = final_line_total_cents
                        .checked_add(sib_bd.line_total_cents)
                        .ok_or_else(|| AppError::invalid_price("Costo fuera de rango."))?;
                    merged_mode = "SUBTOTAL";
                    final_input_cents = summed;
                    final_discount_bps = 0;
                    final_iva_bps = 0;
                    final_line_total_cents = summed;
                }
                delete_ids.push(sib.id.clone());
                continue;
            }

            let key = (sib_pres_id.clone(), sib_expiry.clone());
            if let Some(&idx) = group_idx_by_key.get(&key) {
                let existing = &mut sibling_new_prod_updates[idx];
                if existing.pack_cost_cents != sib_bd.effective_pack_cost_cents {
                    return Err(AppError::cost_mismatch(&clean_np.name));
                }
                existing.pack_count = existing
                    .pack_count
                    .checked_add(sib_pack_count)
                    .ok_or_else(|| AppError::invalid_quantity("Cantidad fuera de rango."))?;
                if existing.cost_input_mode == sib_mode
                    && existing.cost_input_cents == sib_raw_cost
                    && existing.discount_bps == sib.discount_bps
                    && existing.iva_bps == sib.iva_bps
                    && sib_mode != "SUBTOTAL"
                {
                    existing.line_total_cents = util::compute_purchase_line_cost(
                        existing.pack_count,
                        sib_upp,
                        new_scale,
                        sib_mode,
                        sib_raw_cost,
                        sib.discount_bps,
                        sib.iva_bps,
                    )
                    .line_total_cents;
                } else if existing.cost_input_mode == "SUBTOTAL"
                    && sib_mode == "SUBTOTAL"
                    && existing.discount_bps == sib.discount_bps
                    && existing.iva_bps == sib.iva_bps
                {
                    existing.cost_input_cents = existing
                        .cost_input_cents
                        .checked_add(sib_raw_cost)
                        .ok_or_else(|| AppError::invalid_price("Costo fuera de rango."))?;
                    existing.line_total_cents = util::compute_purchase_line_cost(
                        existing.pack_count,
                        sib_upp,
                        new_scale,
                        "SUBTOTAL",
                        existing.cost_input_cents,
                        sib.discount_bps,
                        sib.iva_bps,
                    )
                    .line_total_cents;
                } else {
                    let summed = existing
                        .line_total_cents
                        .checked_add(sib_bd.line_total_cents)
                        .ok_or_else(|| AppError::invalid_price("Costo fuera de rango."))?;
                    existing.cost_input_mode = "SUBTOTAL".to_string();
                    existing.cost_input_cents = summed;
                    existing.discount_bps = 0;
                    existing.iva_bps = 0;
                    existing.line_total_cents = summed;
                }
                delete_ids.push(sib.id.clone());
            } else {
                let idx = sibling_new_prod_updates.len();
                group_idx_by_key.insert(key, idx);
                sibling_new_prod_updates.push(PreparedSiblingNewProductUpdate {
                    id: sib.id.clone(),
                    presentation_id: sib_pres_id,
                    pack_count: sib_pack_count,
                    pack_cost_cents: sib_bd.effective_pack_cost_cents,
                    cost_input_mode: sib_mode.to_string(),
                    cost_input_cents: sib_raw_cost,
                    discount_bps: sib.discount_bps,
                    iva_bps: sib.iva_bps,
                    line_total_cents: sib_bd.line_total_cents,
                    expiry_date: sib_expiry,
                });
            }
        }

        final_effective_mode = merged_mode;
        next_pres_id = Some(selected_pres_id);
        next_new_product_json = Some(
            serde_json::to_string(&clean_np)
                .map_err(|e| AppError::db("Error al serializar producto nuevo", e))?,
        );
    }

    conn.execute_batch("SAVEPOINT update_draft_item;")
        .map_err(|e| AppError::db("Error al iniciar actualización de línea", e))?;

    let write_res: AppResult<()> = (|| {
        for sib_id in &delete_ids {
            conn.execute("DELETE FROM draft_purchase_item WHERE id = ?1", [sib_id])
                .map_err(|e| AppError::db("Error al consolidar línea duplicada", e))?;
        }

        conn.execute(
            "UPDATE draft_purchase_item
             SET presentation_id = ?1,
                 new_product_json = ?2,
                 new_presentation_json = ?3,
                 pack_count = ?4,
                 pack_cost_cents = ?5,
                 cost_input_mode = ?6,
                 cost_input_cents = ?7,
                 discount_bps = ?8,
                 iva_bps = ?9,
                 line_total_cents = ?10,
                 expiry_date = ?11
             WHERE id = ?12",
            (
                &next_pres_id,
                &next_new_product_json,
                &next_new_pres_json,
                final_pack_count,
                final_pack_cost_cents,
                final_effective_mode,
                final_input_cents,
                final_discount_bps,
                final_iva_bps,
                final_line_total_cents,
                &expiry_date,
                item_id,
            ),
        )
        .map_err(|e| AppError::db("Error al actualizar línea", e))?;

        if let Some(ref json) = next_new_product_json {
            for sib in &sibling_new_prod_updates {
                conn.execute(
                    "UPDATE draft_purchase_item
                     SET presentation_id = ?1,
                         new_product_json = ?2,
                         pack_count = ?3,
                         pack_cost_cents = ?4,
                         cost_input_mode = ?5,
                         cost_input_cents = ?6,
                         discount_bps = ?7,
                         iva_bps = ?8,
                         line_total_cents = ?9,
                         expiry_date = ?10
                     WHERE id = ?11",
                    (
                        &sib.presentation_id,
                        json,
                        sib.pack_count,
                        sib.pack_cost_cents,
                        &sib.cost_input_mode,
                        sib.cost_input_cents,
                        sib.discount_bps,
                        sib.iva_bps,
                        sib.line_total_cents,
                        &sib.expiry_date,
                        &sib.id,
                    ),
                )
                .map_err(|e| AppError::db("Error al propagar cambios a líneas del producto", e))?;
            }
        }

        for (sib_id, pres_json) in &sibling_new_pres_updates {
            conn.execute(
                "UPDATE draft_purchase_item
                 SET new_presentation_json = ?1
                 WHERE id = ?2",
                (pres_json, sib_id),
            )
            .map_err(|e| AppError::db("Error al propagar presentación nueva", e))?;
        }

        conn.execute(
            "UPDATE draft_purchase SET updated_at = ?1 WHERE id = ?2",
            (&now, &current.draft_id),
        )
        .map_err(|e| AppError::db("Error al actualizar borrador", e))?;

        Ok(())
    })();

    if let Err(err) = write_res {
        let _ = conn
            .execute_batch("ROLLBACK TO SAVEPOINT update_draft_item; RELEASE SAVEPOINT update_draft_item;");
        return Err(err);
    }

    conn.execute_batch("RELEASE SAVEPOINT update_draft_item;")
        .map_err(|e| AppError::db("Error al confirmar actualización de línea", e))?;

    let updated = load_raw_draft_item_by_id(conn, item_id)?;
    hydrate_draft_item(conn, app_paths, updated)
}

pub fn remove_draft_item_svc(conn: &Connection, item_id: &str) -> AppResult<()> {
    let row_info: Option<(String, Option<String>)> = conn
        .query_row(
            "SELECT draft_id, product_id FROM draft_purchase_item WHERE id = ?1",
            [item_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(|e| AppError::db("Error al buscar línea", e))?;

    let (draft_id, product_id_opt) = row_info.ok_or_else(AppError::item_not_found)?;
    ensure_draft_open(conn, &draft_id)?;

    conn.execute("DELETE FROM draft_purchase_item WHERE id = ?1", [item_id])
        .map_err(|e| AppError::db("Error al quitar línea", e))?;

    if let Some(pid) = product_id_opt {
        let remaining: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM draft_purchase_item WHERE draft_id = ?1 AND product_id = ?2",
                (&draft_id, &pid),
                |r| r.get(0),
            )
            .map_err(|e| AppError::db("Error al contar líneas restantes del producto", e))?;
        if remaining == 0 {
            conn.execute(
                "DELETE FROM draft_price_change
                 WHERE draft_id = ?1
                   AND presentation_id IN (
                       SELECT id FROM product_presentation WHERE product_id = ?2
                   )",
                (&draft_id, &pid),
            )
            .map_err(|e| AppError::db("Error al limpiar cambios de precio del producto quitado", e))?;
        }
    }

    let now = db::now_utc_iso(conn).map_err(|e| AppError::db("Error al obtener fecha UTC", e))?;
    conn.execute(
        "UPDATE draft_purchase SET updated_at = ?1 WHERE id = ?2",
        (&now, &draft_id),
    )
    .map_err(|e| AppError::db("Error al actualizar borrador", e))?;

    Ok(())
}

pub fn discard_draft_svc(conn: &Connection, draft_id_opt: Option<&str>) -> AppResult<()> {
    let target_id = match draft_id_opt {
        Some(id) => {
            ensure_draft_open(conn, id)?;
            id.to_string()
        }
        None => conn
            .query_row(
                "SELECT id FROM draft_purchase WHERE status = 'OPEN' LIMIT 1",
                [],
                |r| r.get::<_, String>(0),
            )
            .optional()
            .map_err(|e| AppError::db("Error al buscar borrador abierto", e))?
            .ok_or_else(AppError::draft_not_found)?,
    };

    let now = db::now_utc_iso(conn).map_err(|e| AppError::db("Error al obtener fecha UTC", e))?;
    conn.execute(
        "UPDATE draft_purchase SET status = 'DISCARDED', updated_at = ?1 WHERE id = ?2",
        (&now, &target_id),
    )
    .map_err(|e| AppError::db("Error al descartar borrador", e))?;

    Ok(())
}

#[tauri::command]
pub fn draft_set_price(
    db: State<'_, Db>,
    draft_id: String,
    presentation_id: String,
    price_cents: Option<i64>,
) -> AppResult<Vec<DraftPriceChangeDto>> {
    let conn = db
        .0
        .lock()
        .map_err(|_| AppError::new("DB_ERROR", "No se pudo bloquear la base de datos."))?;
    draft_set_price_svc(&conn, &draft_id, &presentation_id, price_cents)
}

#[tauri::command]
pub fn cost_alert_preview(
    db: State<'_, Db>,
    product_id: String,
    presentation_id: String,
    pack_cost_cents: i64,
    draft_id: Option<String>,
    draft_prices: Option<HashMap<String, i64>>,
) -> AppResult<CostAlertPreviewDto> {
    let conn = db
        .0
        .lock()
        .map_err(|_| AppError::new("DB_ERROR", "No se pudo bloquear la base de datos."))?;
    cost_alert_preview_svc(
        &conn,
        &product_id,
        &presentation_id,
        pack_cost_cents,
        draft_id.as_deref(),
        draft_prices.as_ref(),
    )
}

#[tauri::command]
pub fn draft_peek_open(
    db: State<'_, Db>,
    app_paths: State<'_, AppPaths>,
) -> AppResult<Option<DraftPurchaseDto>> {
    let conn = db
        .0
        .lock()
        .map_err(|_| AppError::new("DB_ERROR", "No se pudo bloquear la base de datos."))?;
    peek_open_draft_svc(&conn, &app_paths)
}

#[tauri::command]
pub fn draft_open(
    db: State<'_, Db>,
    app_paths: State<'_, AppPaths>,
) -> AppResult<DraftPurchaseDto> {
    let conn = db
        .0
        .lock()
        .map_err(|_| AppError::new("DB_ERROR", "No se pudo bloquear la base de datos."))?;
    open_draft_svc(&conn, &app_paths)
}

#[tauri::command]
pub fn draft_update_header(
    db: State<'_, Db>,
    app_paths: State<'_, AppPaths>,
    draft_id: String,
    input: UpdateDraftHeaderInput,
) -> AppResult<DraftPurchaseDto> {
    let conn = db
        .0
        .lock()
        .map_err(|_| AppError::new("DB_ERROR", "No se pudo bloquear la base de datos."))?;
    update_draft_header_svc(&conn, &app_paths, &draft_id, input)
}

#[tauri::command]
pub fn draft_add_item(
    db: State<'_, Db>,
    app_paths: State<'_, AppPaths>,
    draft_id: String,
    input: AddDraftItemInput,
) -> AppResult<DraftPurchaseItemDto> {
    let conn = db
        .0
        .lock()
        .map_err(|_| AppError::new("DB_ERROR", "No se pudo bloquear la base de datos."))?;
    add_draft_item_svc(&conn, &app_paths, &draft_id, input)
}

#[tauri::command]
pub fn draft_update_item(
    db: State<'_, Db>,
    app_paths: State<'_, AppPaths>,
    item_id: String,
    input: UpdateDraftItemInput,
) -> AppResult<DraftPurchaseItemDto> {
    let conn = db
        .0
        .lock()
        .map_err(|_| AppError::new("DB_ERROR", "No se pudo bloquear la base de datos."))?;
    update_draft_item_svc(&conn, &app_paths, &item_id, input)
}

#[tauri::command]
pub fn draft_remove_item(db: State<'_, Db>, item_id: String) -> AppResult<()> {
    let conn = db
        .0
        .lock()
        .map_err(|_| AppError::new("DB_ERROR", "No se pudo bloquear la base de datos."))?;
    remove_draft_item_svc(&conn, &item_id)
}

#[tauri::command]
pub fn draft_discard(db: State<'_, Db>, draft_id: Option<String>) -> AppResult<()> {
    let conn = db
        .0
        .lock()
        .map_err(|_| AppError::new("DB_ERROR", "No se pudo bloquear la base de datos."))?;
    discard_draft_svc(&conn, draft_id.as_deref())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn test_paths(label: &str) -> (PathBuf, AppPaths) {
        let root = std::env::temp_dir().join(format!("ms_draft_test_{label}_{}", db::new_id()));
        std::fs::create_dir_all(&root).unwrap();
        let paths = AppPaths::from_app_data_dir(root.clone());
        (root, paths)
    }

    fn today_plus(conn: &Connection, days: i64) -> String {
        let modifier = if days >= 0 {
            format!("+{days} days")
        } else {
            format!("{days} days")
        };
        conn.query_row("SELECT date('now', 'localtime', ?1)", [modifier], |r| {
            r.get(0)
        })
        .unwrap()
    }

    fn base_pres(id: Option<String>, sale_price_cents: i64) -> NewProductPresentationInput {
        NewProductPresentationInput {
            id,
            name: "Unidad".to_string(),
            units_per_pack: 1,
            barcode: None,
            is_base: true,
            sale_price_cents,
        }
    }

    fn insert_existing_product(
        conn: &Connection,
        name: &str,
        barcode: &str,
        unit_id: &str,
        is_perishable: bool,
    ) -> (String, String) {
        let prod_id = db::new_id();
        let pres_id = db::new_id();
        let now = db::now_utc_iso(conn).unwrap();
        conn.execute(
            "INSERT INTO product (id, name, barcode, unit_id, is_perishable, min_stock, is_deleted, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, 0, 0, ?6, ?6)",
            (&prod_id, name, barcode, unit_id, if is_perishable { 1 } else { 0 }, &now),
        )
        .unwrap();
        conn.execute(
            "INSERT INTO product_presentation (id, product_id, name, units_per_pack, barcode, is_base, is_deleted, created_at)
             VALUES (?1, ?2, 'Unidad', 1, NULL, 1, 0, ?3)",
            (&pres_id, &prod_id, &now),
        )
        .unwrap();
        conn.execute(
            "INSERT INTO sale_price (id, presentation_id, price_cents, start_date, end_date)
             VALUES (?1, ?2, 150000, ?3, NULL)",
            (db::new_id(), &pres_id, &now),
        )
        .unwrap();
        (prod_id, pres_id)
    }

    #[test]
    fn update_new_product_propagates_all_fields_to_siblings() {
        let db = Db::open_in_memory().unwrap();
        let conn = db.0.lock().unwrap();
        let (_root, paths) = test_paths("propagate_new");
        let unit = units::find_unit_by_code_svc(&conn, "UNIT").unwrap();
        let draft = open_draft_svc(&conn, &paths).unwrap();
        let exp1 = today_plus(&conn, 15);
        let exp2 = today_plus(&conn, 30);

        let base_id = "pres-base-1".to_string();
        let box_id = "pres-box-1".to_string();
        let np = NewProductInput {
            name: "Galletitas A".to_string(),
            brand: None,
            unit_id: unit.id.clone(),
            is_perishable: true,
            image_source_path: None,
            unit_barcode_is_null: false,
            barcode: None,
            presentations: vec![
                base_pres(Some(base_id.clone()), 100_000),
                NewProductPresentationInput {
                    id: Some(box_id.clone()),
                    name: "Caja x12".to_string(),
                    units_per_pack: 12,
                    barcode: Some("7799990001112".to_string()),
                    is_base: false,
                    sale_price_cents: 1_100_000,
                },
            ],
        };

        let item1 = add_draft_item_svc(
            &conn,
            &paths,
            &draft.id,
            AddDraftItemInput {
                barcode: "7791110002223".to_string(),
                product_id: None,
                presentation_id: Some(base_id.clone()),
                new_product: Some(np.clone()),
                new_presentation: None,
                pack_count: 5,
                pack_cost_cents: 60_000,
                expiry_date: Some(exp1.clone()),
                cost_input_mode: None,
                cost_input_cents: None,
                discount_bps: None,
                iva_bps: None,
            },
        )
        .unwrap();

        let item2 = add_draft_item_svc(
            &conn,
            &paths,
            &draft.id,
            AddDraftItemInput {
                barcode: "7791110002223".to_string(),
                product_id: None,
                presentation_id: Some(box_id.clone()),
                new_product: Some(np),
                new_presentation: None,
                pack_count: 2,
                pack_cost_cents: 700_000,
                expiry_date: Some(exp2.clone()),
                cost_input_mode: None,
                cost_input_cents: None,
                discount_bps: None,
                iva_bps: None,
            },
        )
        .unwrap();

        let updated_np = NewProductInput {
            name: "Galletitas B Premium".to_string(),
            brand: None,
            unit_id: unit.id.clone(),
            is_perishable: true,
            image_source_path: None,
            unit_barcode_is_null: false,
            barcode: None,
            presentations: vec![
                base_pres(Some(base_id.clone()), 125_000),
                NewProductPresentationInput {
                    id: Some(box_id.clone()),
                    name: "Display x12".to_string(),
                    units_per_pack: 12,
                    barcode: Some("7799990001119".to_string()),
                    is_base: false,
                    sale_price_cents: 1_350_000,
                },
            ],
        };

        update_draft_item_svc(
            &conn,
            &paths,
            &item1.id,
            UpdateDraftItemInput {
                presentation_id: Some(base_id),
                new_product: Some(updated_np),
                new_presentation: None,
                pack_count: 8,
                pack_cost_cents: 65_000,
                expiry_date: Some(exp1),
                cost_input_mode: None,
                cost_input_cents: None,
                discount_bps: None,
                iva_bps: None,
            },
        )
        .unwrap();

        let reloaded = load_draft_by_id(&conn, &paths, &draft.id).unwrap();
        assert_eq!(reloaded.items.len(), 2);
        let r1 = reloaded.items.iter().find(|i| i.id == item1.id).unwrap();
        let r2 = reloaded.items.iter().find(|i| i.id == item2.id).unwrap();
        assert_eq!(r1.product_name, "Galletitas B Premium");
        assert_eq!(r2.product_name, "Galletitas B Premium");
        assert_eq!(r2.presentation_name, "Display x12");
        assert_eq!(r2.sale_price_cents, 1_350_000);
        assert_eq!(r2.pack_count, 2);
    }

    #[test]
    fn update_new_product_to_perishable_fails_atomically_when_sibling_lacks_expiry() {
        let db = Db::open_in_memory().unwrap();
        let conn = db.0.lock().unwrap();
        let (_root, paths) = test_paths("atomic_perishable");
        let unit = units::find_unit_by_code_svc(&conn, "UNIT").unwrap();
        let draft = open_draft_svc(&conn, &paths).unwrap();
        let exp = today_plus(&conn, 20);

        let base_id = "pres-base-np".to_string();
        let box_id = "pres-box-np".to_string();
        let np = NewProductInput {
            name: "Sal Fina".to_string(),
            brand: None,
            unit_id: unit.id.clone(),
            is_perishable: false,
            image_source_path: None,
            unit_barcode_is_null: false,
            barcode: None,
            presentations: vec![
                base_pres(Some(base_id.clone()), 50_000),
                NewProductPresentationInput {
                    id: Some(box_id.clone()),
                    name: "Bulto x10".to_string(),
                    units_per_pack: 10,
                    barcode: None,
                    is_base: false,
                    sale_price_cents: 450_000,
                },
            ],
        };

        let item1 = add_draft_item_svc(
            &conn,
            &paths,
            &draft.id,
            AddDraftItemInput {
                barcode: "7798880001110".to_string(),
                product_id: None,
                presentation_id: Some(base_id.clone()),
                new_product: Some(np.clone()),
                new_presentation: None,
                pack_count: 3,
                pack_cost_cents: 30_000,
                expiry_date: None,
                cost_input_mode: None,
                cost_input_cents: None,
                discount_bps: None,
                iva_bps: None,
            },
        )
        .unwrap();

        let item2 = add_draft_item_svc(
            &conn,
            &paths,
            &draft.id,
            AddDraftItemInput {
                barcode: "7798880001110".to_string(),
                product_id: None,
                presentation_id: Some(box_id.clone()),
                new_product: Some(np),
                new_presentation: None,
                pack_count: 4,
                pack_cost_cents: 280_000,
                expiry_date: None,
                cost_input_mode: None,
                cost_input_cents: None,
                discount_bps: None,
                iva_bps: None,
            },
        )
        .unwrap();

        let err = update_draft_item_svc(
            &conn,
            &paths,
            &item1.id,
            UpdateDraftItemInput {
                presentation_id: Some(base_id.clone()),
                new_product: Some(NewProductInput {
                    name: "Sal Fina Editada".to_string(),
                    brand: None,
                    unit_id: unit.id,
                    is_perishable: true,
                    image_source_path: None,
                    unit_barcode_is_null: false,
                    barcode: None,
                    presentations: vec![
                        base_pres(Some(base_id), 55_000),
                        NewProductPresentationInput {
                            id: Some(box_id),
                            name: "Bulto x10".to_string(),
                            units_per_pack: 10,
                            barcode: None,
                            is_base: false,
                            sale_price_cents: 500_000,
                        },
                    ],
                }),
                new_presentation: None,
                pack_count: 10,
                pack_cost_cents: 30_000,
                expiry_date: Some(exp),
                cost_input_mode: None,
                cost_input_cents: None,
                discount_bps: None,
                iva_bps: None,
            },
        )
        .unwrap_err();
        assert_eq!(err.code, "EXPIRY_REQUIRED");

        // Neither row should be mutated
        let reloaded = load_draft_by_id(&conn, &paths, &draft.id).unwrap();
        let r1 = reloaded.items.iter().find(|i| i.id == item1.id).unwrap();
        let r2 = reloaded.items.iter().find(|i| i.id == item2.id).unwrap();
        assert_eq!(r1.product_name, "Sal Fina");
        assert!(!r1.is_perishable);
        assert_eq!(r1.pack_count, 3);
        assert_eq!(r2.product_name, "Sal Fina");
    }

    #[test]
    fn update_new_product_to_non_perishable_clears_expiry_and_consolidates_siblings() {
        let db = Db::open_in_memory().unwrap();
        let conn = db.0.lock().unwrap();
        let (_root, paths) = test_paths("non_perishable_merge");
        let unit = units::find_unit_by_code_svc(&conn, "UNIT").unwrap();
        let draft = open_draft_svc(&conn, &paths).unwrap();
        let exp1 = today_plus(&conn, 10);
        let exp2 = today_plus(&conn, 25);

        let base_id = "pres-base-p".to_string();
        let np = NewProductInput {
            name: "Yerba".to_string(),
            brand: None,
            unit_id: unit.id.clone(),
            is_perishable: true,
            image_source_path: None,
            unit_barcode_is_null: false,
            barcode: None,
            presentations: vec![base_pres(Some(base_id.clone()), 300_000)],
        };

        let item1 = add_draft_item_svc(
            &conn,
            &paths,
            &draft.id,
            AddDraftItemInput {
                barcode: "7797770001111".to_string(),
                product_id: None,
                presentation_id: Some(base_id.clone()),
                new_product: Some(np.clone()),
                new_presentation: None,
                pack_count: 5,
                pack_cost_cents: 200_000,
                expiry_date: Some(exp1),
                cost_input_mode: None,
                cost_input_cents: None,
                discount_bps: None,
                iva_bps: None,
            },
        )
        .unwrap();

        let _item2 = add_draft_item_svc(
            &conn,
            &paths,
            &draft.id,
            AddDraftItemInput {
                barcode: "7797770001111".to_string(),
                product_id: None,
                presentation_id: Some(base_id.clone()),
                new_product: Some(np.clone()),
                new_presentation: None,
                pack_count: 7,
                pack_cost_cents: 200_000,
                expiry_date: Some(exp2),
                cost_input_mode: None,
                cost_input_cents: None,
                discount_bps: None,
                iva_bps: None,
            },
        )
        .unwrap();

        // First test cost mismatch rejection if we change item1 cost to 210_000 while merging
        let err = update_draft_item_svc(
            &conn,
            &paths,
            &item1.id,
            UpdateDraftItemInput {
                presentation_id: Some(base_id.clone()),
                new_product: Some(NewProductInput {
                    is_perishable: false,
                    ..np.clone()
                }),
                new_presentation: None,
                pack_count: 5,
                pack_cost_cents: 210_000,
                expiry_date: None,
                cost_input_mode: None,
                cost_input_cents: None,
                discount_bps: None,
                iva_bps: None,
            },
        )
        .unwrap_err();
        assert_eq!(err.code, "COST_MISMATCH");

        // Now with matching cost, both lines consolidate into 5 + 7 = 12 with expiry_date = None
        update_draft_item_svc(
            &conn,
            &paths,
            &item1.id,
            UpdateDraftItemInput {
                presentation_id: Some(base_id),
                new_product: Some(NewProductInput {
                    is_perishable: false,
                    ..np
                }),
                new_presentation: None,
                pack_count: 5,
                pack_cost_cents: 200_000,
                expiry_date: None,
                cost_input_mode: None,
                cost_input_cents: None,
                discount_bps: None,
                iva_bps: None,
            },
        )
        .unwrap();

        let reloaded = load_draft_by_id(&conn, &paths, &draft.id).unwrap();
        assert_eq!(reloaded.items.len(), 1);
        assert_eq!(reloaded.items[0].pack_count, 12);
        assert_eq!(reloaded.items[0].expiry_date, None);
        assert!(!reloaded.items[0].is_perishable);
    }

    #[test]
    fn update_new_product_barcode_collision_returns_barcode_duplicate() {
        let db = Db::open_in_memory().unwrap();
        let conn = db.0.lock().unwrap();
        let (_root, paths) = test_paths("dup_barcode");
        let unit = units::find_unit_by_code_svc(&conn, "UNIT").unwrap();
        insert_existing_product(&conn, "Existente DB", "7791111111111", &unit.id, false);
        let draft = open_draft_svc(&conn, &paths).unwrap();

        let _other = add_draft_item_svc(
            &conn,
            &paths,
            &draft.id,
            AddDraftItemInput {
                barcode: "7792222222222".to_string(),
                product_id: None,
                presentation_id: Some("p-other".to_string()),
                new_product: Some(NewProductInput {
                    name: "Otro Nuevo".to_string(),
                    brand: None,
                    unit_id: unit.id.clone(),
                    is_perishable: false,
                    image_source_path: None,
                    unit_barcode_is_null: false,
                    barcode: None,
                    presentations: vec![base_pres(Some("p-other".to_string()), 10_000)],
                }),
                new_presentation: None,
                pack_count: 1,
                pack_cost_cents: 5_000,
                expiry_date: None,
                cost_input_mode: None,
                cost_input_cents: None,
                discount_bps: None,
                iva_bps: None,
            },
        )
        .unwrap();

        let target = add_draft_item_svc(
            &conn,
            &paths,
            &draft.id,
            AddDraftItemInput {
                barcode: "7793333333333".to_string(),
                product_id: None,
                presentation_id: Some("p-target".to_string()),
                new_product: Some(NewProductInput {
                    name: "Editable".to_string(),
                    brand: None,
                    unit_id: unit.id.clone(),
                    is_perishable: false,
                    image_source_path: None,
                    unit_barcode_is_null: false,
                    barcode: None,
                    presentations: vec![base_pres(Some("p-target".to_string()), 20_000)],
                }),
                new_presentation: None,
                pack_count: 1,
                pack_cost_cents: 10_000,
                expiry_date: None,
                cost_input_mode: None,
                cost_input_cents: None,
                discount_bps: None,
                iva_bps: None,
            },
        )
        .unwrap();

        // Collision against DB product via presentation barcode
        let err_db = update_draft_item_svc(
            &conn,
            &paths,
            &target.id,
            UpdateDraftItemInput {
                presentation_id: Some("p-target".to_string()),
                new_product: Some(NewProductInput {
                    name: "Editable".to_string(),
                    brand: None,
                    unit_id: unit.id.clone(),
                    is_perishable: false,
                    image_source_path: None,
                    unit_barcode_is_null: false,
                    barcode: None,
                    presentations: vec![
                        base_pres(Some("p-target".to_string()), 20_000),
                        NewProductPresentationInput {
                            id: Some("p-box".to_string()),
                            name: "Caja x6".to_string(),
                            units_per_pack: 6,
                            barcode: Some("7791111111111".to_string()),
                            is_base: false,
                            sale_price_cents: 100_000,
                        },
                    ],
                }),
                new_presentation: None,
                pack_count: 1,
                pack_cost_cents: 10_000,
                expiry_date: None,
                cost_input_mode: None,
                cost_input_cents: None,
                discount_bps: None,
                iva_bps: None,
            },
        )
        .unwrap_err();
        assert_eq!(err_db.code, "BARCODE_DUPLICATE");

        // Collision against another draft item via presentation barcode
        let err_draft = update_draft_item_svc(
            &conn,
            &paths,
            &target.id,
            UpdateDraftItemInput {
                presentation_id: Some("p-target".to_string()),
                new_product: Some(NewProductInput {
                    name: "Editable".to_string(),
                    brand: None,
                    unit_id: unit.id,
                    is_perishable: false,
                    image_source_path: None,
                    unit_barcode_is_null: false,
                    barcode: None,
                    presentations: vec![
                        base_pres(Some("p-target".to_string()), 20_000),
                        NewProductPresentationInput {
                            id: Some("p-box".to_string()),
                            name: "Caja x6".to_string(),
                            units_per_pack: 6,
                            barcode: Some("7792222222222".to_string()),
                            is_base: false,
                            sale_price_cents: 100_000,
                        },
                    ],
                }),
                new_presentation: None,
                pack_count: 1,
                pack_cost_cents: 10_000,
                expiry_date: None,
                cost_input_mode: None,
                cost_input_cents: None,
                discount_bps: None,
                iva_bps: None,
            },
        )
        .unwrap_err();
        assert_eq!(err_draft.code, "BARCODE_DUPLICATE");
    }

    #[test]
    fn update_existing_product_rejects_new_product_validates_expiry_and_propagates_shared_inline_presentation() {
        let db = Db::open_in_memory().unwrap();
        let conn = db.0.lock().unwrap();
        let (_root, paths) = test_paths("existing_edit");
        let unit = units::find_unit_by_code_svc(&conn, "UNIT").unwrap();
        let (prod_id, pres_id) =
            insert_existing_product(&conn, "Leche Entera", "7794444444444", &unit.id, true);
        let draft = open_draft_svc(&conn, &paths).unwrap();
        let exp1 = today_plus(&conn, 15);
        let exp2 = today_plus(&conn, 30);
        let past_exp = today_plus(&conn, -1);

        let inline_pres = NewPresentationInput {
            id: Some("inline-box-1".to_string()),
            name: "Caja x12".to_string(),
            units_per_pack: 12,
            barcode: Some("7795555555555".to_string()),
            sale_price_cents: 1_800_000,
            product_barcode: None,
        };

        let line1 = add_draft_item_svc(
            &conn,
            &paths,
            &draft.id,
            AddDraftItemInput {
                barcode: "7795555555555".to_string(),
                product_id: Some(prod_id.clone()),
                presentation_id: None,
                new_product: None,
                new_presentation: Some(inline_pres.clone()),
                pack_count: 2,
                pack_cost_cents: 1_200_000,
                expiry_date: Some(exp1.clone()),
                cost_input_mode: None,
                cost_input_cents: None,
                discount_bps: None,
                iva_bps: None,
            },
        )
        .unwrap();

        let line2 = add_draft_item_svc(
            &conn,
            &paths,
            &draft.id,
            AddDraftItemInput {
                barcode: "7795555555555".to_string(),
                product_id: Some(prod_id),
                presentation_id: None,
                new_product: None,
                new_presentation: Some(inline_pres),
                pack_count: 3,
                pack_cost_cents: 1_200_000,
                expiry_date: Some(exp2.clone()),
                cost_input_mode: None,
                cost_input_cents: None,
                discount_bps: None,
                iva_bps: None,
            },
        )
        .unwrap();

        // Rejects modifying existing product fields
        let err_ro = update_draft_item_svc(
            &conn,
            &paths,
            &line1.id,
            UpdateDraftItemInput {
                presentation_id: Some(pres_id.clone()),
                new_product: Some(NewProductInput {
                    name: "Hack".to_string(),
                    brand: None,
                    unit_id: unit.id,
                    is_perishable: false,
                    image_source_path: None,
                    unit_barcode_is_null: false,
                    barcode: None,
                    presentations: vec![base_pres(None, 100)],
                }),
                new_presentation: None,
                pack_count: 2,
                pack_cost_cents: 100_000,
                expiry_date: Some(exp1.clone()),
                cost_input_mode: None,
                cost_input_cents: None,
                discount_bps: None,
                iva_bps: None,
            },
        )
        .unwrap_err();
        assert_eq!(err_ro.code, "VALIDATION_ERROR");

        // Rejects missing expiry on perishable existing product
        let err_req = update_draft_item_svc(
            &conn,
            &paths,
            &line1.id,
            UpdateDraftItemInput {
                presentation_id: Some(pres_id.clone()),
                new_product: None,
                new_presentation: None,
                pack_count: 2,
                pack_cost_cents: 100_000,
                expiry_date: None,
                cost_input_mode: None,
                cost_input_cents: None,
                discount_bps: None,
                iva_bps: None,
            },
        )
        .unwrap_err();
        assert_eq!(err_req.code, "EXPIRY_REQUIRED");

        // Rejects past expiry
        let err_past = update_draft_item_svc(
            &conn,
            &paths,
            &line1.id,
            UpdateDraftItemInput {
                presentation_id: Some(pres_id),
                new_product: None,
                new_presentation: None,
                pack_count: 2,
                pack_cost_cents: 100_000,
                expiry_date: Some(past_exp),
                cost_input_mode: None,
                cost_input_cents: None,
                discount_bps: None,
                iva_bps: None,
            },
        )
        .unwrap_err();
        assert_eq!(err_past.code, "EXPIRY_IN_PAST");

        // Editing shared inline presentation across 2 lines must NOT trigger false BARCODE_DUPLICATE
        // and must propagate updated presentation name/price to line2
        update_draft_item_svc(
            &conn,
            &paths,
            &line1.id,
            UpdateDraftItemInput {
                presentation_id: None,
                new_product: None,
                new_presentation: Some(NewPresentationInput {
                    id: Some("inline-box-1".to_string()),
                    name: "Pack x12 Nuevo".to_string(),
                    units_per_pack: 12,
                    barcode: Some("7795555555555".to_string()),
                    sale_price_cents: 2_000_000,
                    product_barcode: None,
                }),
                pack_count: 4,
                pack_cost_cents: 1_250_000,
                expiry_date: Some(exp1),
                cost_input_mode: None,
                cost_input_cents: None,
                discount_bps: None,
                iva_bps: None,
            },
        )
        .unwrap();

        let reloaded = load_draft_by_id(&conn, &paths, &draft.id).unwrap();
        let r2 = reloaded.items.iter().find(|i| i.id == line2.id).unwrap();
        assert_eq!(r2.presentation_name, "Pack x12 Nuevo");
        assert_eq!(r2.sale_price_cents, 2_000_000);
    }

    #[test]
    fn update_draft_item_rejects_closed_or_discarded_draft() {
        let db = Db::open_in_memory().unwrap();
        let conn = db.0.lock().unwrap();
        let (_root, paths) = test_paths("closed_draft_edit");
        let unit = units::find_unit_by_code_svc(&conn, "UNIT").unwrap();
        let draft = open_draft_svc(&conn, &paths).unwrap();

        let item = add_draft_item_svc(
            &conn,
            &paths,
            &draft.id,
            AddDraftItemInput {
                barcode: "7796666666666".to_string(),
                product_id: None,
                presentation_id: Some("p-closed".to_string()),
                new_product: Some(NewProductInput {
                    name: "Agua Mineral".to_string(),
                    brand: None,
                    unit_id: unit.id,
                    is_perishable: false,
                    image_source_path: None,
                    unit_barcode_is_null: false,
                    barcode: None,
                    presentations: vec![base_pres(Some("p-closed".to_string()), 80_000)],
                }),
                new_presentation: None,
                pack_count: 6,
                pack_cost_cents: 50_000,
                expiry_date: None,
                cost_input_mode: None,
                cost_input_cents: None,
                discount_bps: None,
                iva_bps: None,
            },
        )
        .unwrap();

        discard_draft_svc(&conn, Some(&draft.id)).unwrap();
        let err_discarded = update_draft_item_svc(
            &conn,
            &paths,
            &item.id,
            UpdateDraftItemInput {
                presentation_id: Some("p-closed".to_string()),
                new_product: None,
                new_presentation: None,
                pack_count: 10,
                pack_cost_cents: 50_000,
                expiry_date: None,
                cost_input_mode: None,
                cost_input_cents: None,
                discount_bps: None,
                iva_bps: None,
            },
        )
        .unwrap_err();
        assert_eq!(err_discarded.code, "DRAFT_NOT_OPEN");

        conn.execute(
            "UPDATE draft_purchase SET status = 'CONFIRMED' WHERE id = ?1",
            [&draft.id],
        )
        .unwrap();
        let err_confirmed = update_draft_item_svc(
            &conn,
            &paths,
            &item.id,
            UpdateDraftItemInput {
                presentation_id: Some("p-closed".to_string()),
                new_product: None,
                new_presentation: None,
                pack_count: 10,
                pack_cost_cents: 50_000,
                expiry_date: None,
                cost_input_mode: None,
                cost_input_cents: None,
                discount_bps: None,
                iva_bps: None,
            },
        )
        .unwrap_err();
        assert_eq!(err_confirmed.code, "DRAFT_NOT_OPEN");
    }

    #[test]
    fn test_draft_set_price_and_cost_alert_preview_for_all_presentations() {
        let db = Db::open_in_memory().unwrap();
        let mut conn = db.0.lock().unwrap();
        let (root, paths) = test_paths("set_price_all_pres");
        let unit = units::find_unit_by_code_svc(&conn, "UNIT").unwrap();
        let sup = crate::suppliers::create_supplier_svc(
            &conn,
            crate::suppliers::CreateSupplierInput {
                name: "Mayorista Centro".to_string(),
                phone: None,
                notes: None,
            },
        )
        .unwrap();

        // Create product with Unidad ($2.000 -> 200_000 cents) and Caja x24 ($40.000 -> 4_000_000 cents),
        // initial unit cost = $100 (10_000 cents -> 10_000_000 mcents).
        let base_id = db::new_id();
        let box_id = db::new_id();
        let d1 = open_draft_svc(&conn, &paths).unwrap();
        update_draft_header_svc(
            &conn,
            &paths,
            &d1.id,
            UpdateDraftHeaderInput {
                supplier_id: Some(sup.id.clone()),
                document_number: Some("F-1".to_string()),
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
                barcode: "7798000001001".to_string(),
                product_id: None,
                presentation_id: Some(base_id.clone()),
                new_product: Some(NewProductInput {
                    name: "Bombón Clásico".to_string(),
                    brand: None,
                    unit_id: unit.id.clone(),
                    is_perishable: true,
                    image_source_path: None,
                    unit_barcode_is_null: false,
                    barcode: None,
                    presentations: vec![
                        base_pres(Some(base_id.clone()), 200_000),
                        NewProductPresentationInput {
                            id: Some(box_id.clone()),
                            name: "Caja x24".to_string(),
                            units_per_pack: 24,
                            barcode: Some("7798000001024".to_string()),
                            is_base: false,
                            sale_price_cents: 4_000_000,
                        },
                    ],
                }),
                new_presentation: None,
                pack_count: 24,
                pack_cost_cents: 10_000,
                expiry_date: Some(today_plus(&conn, 60)),
                cost_input_mode: None,
                cost_input_cents: None,
                discount_bps: None,
                iva_bps: None,
            },
        )
        .unwrap();
        crate::purchases::confirm::confirm_purchase_svc(&mut conn, &paths, &d1.id, None).unwrap();

        let prod_id: String = conn
            .query_row(
                "SELECT id FROM product WHERE barcode = '7798000001001'",
                [],
                |r| r.get(0),
            )
            .unwrap();

        // Draft 2: empty draft -> draft_set_price must reject with PRICE_CHANGE_INVALID
        let d2 = open_draft_svc(&conn, &paths).unwrap();
        let err_no_line = draft_set_price_svc(&conn, &d2.id, &base_id, Some(220_000)).unwrap_err();
        assert_eq!(err_no_line.code, "PRICE_CHANGE_INVALID");

        // Also create an archived presentation -> PRICE_CHANGE_INVALID
        let archived_pres_id = db::new_id();
        let now = db::now_utc_iso(&conn).unwrap();
        conn.execute(
            "INSERT INTO product_presentation (id, product_id, name, units_per_pack, barcode, is_base, is_deleted, created_at)
             VALUES (?1, ?2, 'Pack Arch', 6, NULL, 0, 1, ?3)",
            (&archived_pres_id, &prod_id, &now),
        )
        .unwrap();
        let err_arch =
            draft_set_price_svc(&conn, &d2.id, &archived_pres_id, Some(100_000)).unwrap_err();
        assert_eq!(err_arch.code, "PRICE_CHANGE_INVALID");

        // Add two lines of the product (buying ONLY boxes!) with 2 different expiries at +20% cost:
        // box cost = 24 * $120 = $2.880 (288_000 cents)
        let exp1 = today_plus(&conn, 30);
        let exp2 = today_plus(&conn, 90);
        let l1 = add_draft_item_svc(
            &conn,
            &paths,
            &d2.id,
            AddDraftItemInput {
                barcode: "7798000001024".to_string(),
                product_id: Some(prod_id.clone()),
                presentation_id: Some(box_id.clone()),
                new_product: None,
                new_presentation: None,
                pack_count: 1,
                pack_cost_cents: 288_000,
                expiry_date: Some(exp1),
                cost_input_mode: None,
                cost_input_cents: None,
                discount_bps: None,
                iva_bps: None,
            },
        )
        .unwrap();
        let l2 = add_draft_item_svc(
            &conn,
            &paths,
            &d2.id,
            AddDraftItemInput {
                barcode: "7798000001024".to_string(),
                product_id: Some(prod_id.clone()),
                presentation_id: Some(box_id.clone()),
                new_product: None,
                new_presentation: None,
                pack_count: 2,
                pack_cost_cents: 288_000,
                expiry_date: Some(exp2),
                cost_input_mode: None,
                cost_input_cents: None,
                discount_bps: None,
                iva_bps: None,
            },
        )
        .unwrap();

        // Buying ONLY boxes triggers +20% alert and computes suggested price for BOTH Unidad and Caja x24!
        let preview = cost_alert_preview_svc(
            &conn,
            &prod_id,
            &box_id,
            288_000,
            Some(&d2.id),
            None,
        )
        .unwrap();
        assert!(preview.has_alert);
        assert_eq!(preview.increase_pct, Some(20));
        assert_eq!(preview.presentations.len(), 2);
        let p_unit = preview.presentations.iter().find(|p| p.is_base).unwrap();
        let p_box = preview.presentations.iter().find(|p| !p.is_base).unwrap();
        // Unidad: prev cost $100 -> new cost $120, cur sale $2.000 -> suggested = $2.400 (240_000)
        assert_eq!(p_unit.prev_cost_cents, Some(10_000));
        assert_eq!(p_unit.new_cost_cents, 12_000);
        assert_eq!(p_unit.suggested_sale_price_cents, Some(240_000));
        // Caja x24: prev cost $2.400 -> new cost $2.880, cur sale $40.000 -> suggested = $48.000 (4_800_000)
        assert_eq!(p_box.prev_cost_cents, Some(240_000));
        assert_eq!(p_box.new_cost_cents, 288_000);
        assert_eq!(p_box.suggested_sale_price_cents, Some(4_800_000));

        // Both lines share a single draft_price_change entry per presentation
        draft_set_price_svc(&conn, &d2.id, &base_id, Some(230_000)).unwrap();
        let changes = draft_set_price_svc(&conn, &d2.id, &box_id, Some(4_400_000)).unwrap();
        assert_eq!(changes.len(), 2);

        // Removing with None deletes just that presentation's draft_price_change
        let after_none = draft_set_price_svc(&conn, &d2.id, &box_id, None).unwrap();
        assert_eq!(after_none.len(), 1);
        assert_eq!(after_none[0].presentation_id, base_id);

        // Removing one line leaves the remaining line's product in draft -> draft_price_change persists
        remove_draft_item_svc(&conn, &l1.id).unwrap();
        let still_there = load_draft_price_changes(&conn, &d2.id).unwrap();
        assert_eq!(still_there.len(), 1);

        // Removing the LAST line of that product cleans up its draft_price_change rows!
        remove_draft_item_svc(&conn, &l2.id).unwrap();
        let after_last = load_draft_price_changes(&conn, &d2.id).unwrap();
        assert!(after_last.is_empty());

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn draft_header_default_iva_and_cost_modes_work() {
        let db = Db::open_in_memory().unwrap();
        let conn = db.0.lock().unwrap();
        let (root, paths) = test_paths("cost_modes_and_iva");
        let unit = units::find_unit_by_code_svc(&conn, "UNIT").unwrap();

        let draft = open_draft_svc(&conn, &paths).unwrap();
        assert_eq!(draft.default_iva_bps, 0);

        // Set default_iva_bps = 2100
        let d_iva = update_draft_header_svc(
            &conn,
            &paths,
            &draft.id,
            UpdateDraftHeaderInput {
                supplier_id: None,
                document_number: None,
                purchase_date: draft.purchase_date.clone(),
                notes: None,
                default_iva_bps: Some(2100),
            },
        )
        .unwrap();
        assert_eq!(d_iva.default_iva_bps, 2100);

        // Passing None preserves existing default_iva_bps
        let d_preserved = update_draft_header_svc(
            &conn,
            &paths,
            &draft.id,
            UpdateDraftHeaderInput {
                supplier_id: None,
                document_number: None,
                purchase_date: draft.purchase_date.clone(),
                notes: Some("Factura A".to_string()),
                default_iva_bps: None,
            },
        )
        .unwrap();
        assert_eq!(d_preserved.default_iva_bps, 2100);

        // Invalid IVA is rejected
        let err_iva = update_draft_header_svc(
            &conn,
            &paths,
            &draft.id,
            UpdateDraftHeaderInput {
                supplier_id: None,
                document_number: None,
                purchase_date: draft.purchase_date.clone(),
                notes: None,
                default_iva_bps: Some(1500),
            },
        )
        .unwrap_err();
        assert_eq!(err_iva.code, "VALIDATION_ERROR");

        // Baggio: 2 x Caja x 8, SUBTOTAL = $41.416,03 exact
        let base_id = db::new_id();
        let box_id = db::new_id();
        let added = add_draft_item_svc(
            &conn,
            &paths,
            &draft.id,
            AddDraftItemInput {
                barcode: "7790000111001".to_string(),
                product_id: None,
                presentation_id: Some(box_id.clone()),
                new_product: Some(NewProductInput {
                    name: "Baggio Chocolatada".to_string(),
                    brand: Some("Baggio".to_string()),
                    unit_id: unit.id.clone(),
                    is_perishable: false,
                    image_source_path: None,
                    unit_barcode_is_null: false,
                    barcode: None,
                    presentations: vec![
                        base_pres(Some(base_id), 350_000),
                        NewProductPresentationInput {
                            id: Some(box_id.clone()),
                            name: "Caja x 8".to_string(),
                            units_per_pack: 8,
                            barcode: Some("7790000111008".to_string()),
                            is_base: false,
                            sale_price_cents: 2_600_000,
                        },
                    ],
                }),
                new_presentation: None,
                pack_count: 2,
                pack_cost_cents: 2_070_802,
                cost_input_mode: Some("SUBTOTAL".to_string()),
                cost_input_cents: Some(4_141_603),
                discount_bps: Some(0),
                iva_bps: Some(0),
                expiry_date: None,
            },
        )
        .unwrap();
        assert_eq!(added.cost_input_mode, "SUBTOTAL");
        assert_eq!(added.cost_input_cents, 4_141_603);
        assert_eq!(added.line_total_cents, 4_141_603);
        assert_eq!(added.unit_cost_mcents, 258_850_188);

        // Update to UNIT mode with 14% discount and 10.5% IVA
        let updated = update_draft_item_svc(
            &conn,
            &paths,
            &added.id,
            UpdateDraftItemInput {
                presentation_id: Some(box_id),
                new_product: None,
                new_presentation: None,
                pack_count: 2,
                pack_cost_cents: 0,
                cost_input_mode: Some("UNIT".to_string()),
                cost_input_cents: Some(261_647),
                discount_bps: Some(1400),
                iva_bps: Some(1050),
                expiry_date: None,
            },
        )
        .unwrap();
        assert_eq!(updated.cost_input_mode, "UNIT");
        assert_eq!(updated.cost_input_cents, 261_647);
        assert_eq!(updated.discount_bps, 1400);
        assert_eq!(updated.iva_bps, 1050);
        // 16 * 261_647 = 4_186_352 -> -14% = 3_600_263 -> +10.5% = 3_978_291
        assert_eq!(updated.line_total_cents, 3_978_291);

        let _ = std::fs::remove_dir_all(&root);
    }
}
