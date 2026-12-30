use std::collections::HashMap;
use std::path::{Path, PathBuf};

use rusqlite::{Connection, OptionalExtension, TransactionBehavior};
use serde::Serialize;
use tauri::State;

use crate::db::{self, AppPaths, Db};
use crate::error::{AppError, AppResult};
use crate::presentations;
use crate::purchases::draft::{
    load_raw_draft_items, product_key_for_draft_item, validate_and_prepare_new_product,
    NewPresentationInput, NewProductInput,
};
use crate::units;
use crate::util;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PurchaseConfirmResultDto {
    pub purchase_id: String,
    pub created_products_count: usize,
    pub total_cents: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DuplicatePurchaseDto {
    pub id: String,
    pub purchase_date: String,
    pub total_cents: i64,
    pub document_number: String,
}

pub fn find_duplicate_purchases_svc(
    conn: &Connection,
    supplier_id: &str,
    document_number: &str,
) -> AppResult<Vec<DuplicatePurchaseDto>> {
    let target_norm = util::normalize_document_number(document_number);
    if supplier_id.trim().is_empty() || target_norm.is_empty() {
        return Ok(Vec::new());
    }

    let mut stmt = conn
        .prepare(
            "SELECT id, purchase_date, total_cents, document_number
             FROM purchase
             WHERE supplier_id = ?1
               AND document_number IS NOT NULL
               AND status = 'COMPLETED'
             ORDER BY purchase_date DESC, created_at DESC",
        )
        .map_err(|e| AppError::db("Error al buscar comprobantes duplicados", e))?;

    let rows = stmt
        .query_map([supplier_id.trim()], |r| {
            Ok(DuplicatePurchaseDto {
                id: r.get(0)?,
                purchase_date: r.get(1)?,
                total_cents: r.get(2)?,
                document_number: r.get(3)?,
            })
        })
        .map_err(|e| AppError::db("Error al leer comprobantes", e))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| AppError::db("Error al mapear comprobantes", e))?;

    Ok(rows
        .into_iter()
        .filter(|row| util::normalize_document_number(&row.document_number) == target_norm)
        .collect())
}

struct PreparedNewProduct {
    product_id: String,
    barcode: String,
    input: NewProductInput,
    rel_image_path: Option<String>,
}

struct PreparedNewPresentation {
    presentation_id: String,
    product_id: String,
    unit_scale: i64,
    input: NewPresentationInput,
}

struct ConsolidatedLine {
    product_id: String,
    presentation_id: String,
    pack_count: i64,
    pack_cost_cents: i64,
    quantity: i64,
    line_total_cents: i64,
    unit_cost_mcents: i64,
    discount_bps: i64,
    iva_bps: i64,
    expiry_date: Option<String>,
}

pub fn confirm_purchase_svc(
    conn: &mut Connection,
    app_paths: &AppPaths,
    draft_id: &str,
    document_number_override: Option<&str>,
) -> AppResult<PurchaseConfirmResultDto> {
    let pre_status: Option<String> = conn
        .query_row(
            "SELECT status FROM draft_purchase WHERE id = ?1",
            [draft_id],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| AppError::db("Error al consultar borrador", e))?;

    match pre_status.as_deref() {
        None => return Err(AppError::draft_not_found()),
        Some("OPEN") => {}
        Some(_) => return Err(AppError::draft_not_open()),
    }

    let raw_items_preflight = load_raw_draft_items(conn, draft_id)?;
    if raw_items_preflight.is_empty() {
        return Err(AppError::draft_empty());
    }

    let mut prepared_new_products: HashMap<String, PreparedNewProduct> = HashMap::new();
    let mut copied_files: Vec<PathBuf> = Vec::new();

    for item in &raw_items_preflight {
        if item.product_id.is_some() {
            continue;
        }
        let key = product_key_for_draft_item(None, &item.barcode);
        if prepared_new_products.contains_key(&key) {
            continue;
        }
        let json_str = item
            .new_product_json
            .as_deref()
            .ok_or_else(|| AppError::validation("Falta definición de producto nuevo."))?;
        let parsed: NewProductInput = serde_json::from_str(json_str)
            .map_err(|e| AppError::db("Error al leer producto nuevo", e))?;

        let product_id = db::new_id();
        let mut rel_image_path = None;

        if let Some(ref src_str) = parsed.image_source_path {
            let src = Path::new(src_str.trim());
            if !src_str.trim().is_empty() && src.is_file() {
                if let Err(err) = std::fs::create_dir_all(&app_paths.product_images_dir) {
                    cleanup_files(&copied_files);
                    return Err(AppError::db(
                        "Error al crear carpeta de imágenes de productos",
                        err,
                    ));
                }
                let ext = src
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|e| e.to_ascii_lowercase())
                    .filter(|e| matches!(e.as_str(), "jpg" | "jpeg" | "png" | "webp"))
                    .unwrap_or_else(|| "jpg".to_string());
                let filename = format!("{product_id}.{ext}");
                let dest = app_paths.product_images_dir.join(&filename);
                if let Err(err) = std::fs::copy(src, &dest) {
                    cleanup_files(&copied_files);
                    return Err(AppError::db("Error al copiar imagen del producto", err));
                }
                copied_files.push(dest);
                rel_image_path = Some(format!("product_images/{filename}"));
            }
        }

        prepared_new_products.insert(
            key,
            PreparedNewProduct {
                product_id,
                barcode: item.barcode.trim().to_string(),
                input: parsed,
                rel_image_path,
            },
        );
    }

    let tx_result = execute_confirm_tx(
        conn,
        draft_id,
        document_number_override,
        &prepared_new_products,
    );

    if tx_result.is_err() {
        cleanup_files(&copied_files);
    }

    tx_result
}

fn cleanup_files(paths: &[PathBuf]) {
    for p in paths {
        let _ = std::fs::remove_file(p);
    }
}

fn execute_confirm_tx(
    conn: &mut Connection,
    draft_id: &str,
    document_number_override: Option<&str>,
    prepared_new_products: &HashMap<String, PreparedNewProduct>,
) -> AppResult<PurchaseConfirmResultDto> {
    let now = db::now_utc_iso(conn).map_err(|e| AppError::db("Error al obtener fecha UTC", e))?;
    let today_iso =
        db::today_local_iso(conn).map_err(|e| AppError::db("Error al obtener fecha local", e))?;

    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|e| AppError::db("Error al iniciar transacción de confirmación", e))?;

    let header: Option<(
        String,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
    )> = tx
        .query_row(
            "SELECT status, supplier_id, document_number, purchase_date, notes
             FROM draft_purchase WHERE id = ?1",
            [draft_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )
        .optional()
        .map_err(|e| AppError::db("Error al consultar borrador", e))?;

    let (status, supplier_id_opt, draft_document_number, purchase_date_opt, notes) =
        header.ok_or_else(AppError::draft_not_found)?;

    if status != "OPEN" {
        return Err(AppError::draft_not_open());
    }

    let supplier_id = supplier_id_opt
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(AppError::supplier_not_found)?
        .to_string();

    let supplier_exists: bool = tx
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM supplier WHERE id = ?1 AND is_deleted = 0)",
            [&supplier_id],
            |r| r.get(0),
        )
        .map_err(|e| AppError::db("Error al validar proveedor", e))?;
    if !supplier_exists {
        return Err(AppError::supplier_not_found());
    }

    let document_number: Option<String> = match document_number_override {
        Some(raw) => {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_string())
            }
        }
        None => draft_document_number
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string),
    };

    let purchase_date = purchase_date_opt
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| AppError::validation("La fecha del documento es obligatoria."))?
        .to_string();
    util::validate_iso_date_format(&purchase_date)?;

    let raw_items = load_raw_draft_items(&tx, draft_id)?;
    if raw_items.is_empty() {
        return Err(AppError::draft_empty());
    }

    let mut created_products_order: Vec<String> = Vec::new();
    let mut validated_new_products: HashMap<String, (NewProductInput, i64, String)> =
        HashMap::new();
    let mut new_presentations_order: Vec<String> = Vec::new();
    let mut prepared_new_presentations: HashMap<String, PreparedNewPresentation> = HashMap::new();

    let mut consolidated: Vec<ConsolidatedLine> = Vec::new();
    let mut line_index_by_key: HashMap<(String, String, Option<String>), usize> = HashMap::new();
    let mut product_latest_unit_cost_mcents: HashMap<String, i64> = HashMap::new();
    let mut existing_pres_names: HashMap<String, String> = HashMap::new();

    for item in raw_items {
        if item.pack_count <= 0 {
            return Err(AppError::invalid_quantity(
                "Todas las cantidades deben ser mayores a cero.",
            ));
        }
        if item.pack_cost_cents < 0 {
            return Err(AppError::invalid_price(
                "Los costos no pueden ser negativos.",
            ));
        }

        let (
            resolved_product_id,
            resolved_pres_id,
            product_name,
            unit_scale,
            units_per_pack,
            is_perishable,
        ) = if let Some(ref pid) = item.product_id {
            let prod = tx
                .query_row(
                    "SELECT p.name, u.scale, p.is_perishable, p.barcode
                     FROM product p
                     JOIN unit u ON u.id = p.unit_id
                     WHERE p.id = ?1 AND p.is_deleted = 0",
                    [pid],
                    |r| {
                        Ok((
                            r.get::<_, String>(0)?,
                            r.get::<_, i64>(1)?,
                            r.get::<_, i64>(2)? == 1,
                            r.get::<_, Option<String>>(3)?,
                        ))
                    },
                )
                .optional()
                .map_err(|e| AppError::db("Error al verificar producto existente", e))?
                .ok_or_else(|| {
                    AppError::validation("Uno de los productos del borrador fue eliminado.")
                })?;

            let (pname, scale, perishable, existing_product_barcode) = prod;

            if let Some(ref pres_id) = item.presentation_id {
                let (upp, pres_name): (i64, String) = tx
                    .query_row(
                        "SELECT units_per_pack, name FROM product_presentation
                         WHERE id = ?1 AND product_id = ?2 AND is_deleted = 0",
                        (pres_id, pid),
                        |r| Ok((r.get(0)?, r.get(1)?)),
                    )
                    .optional()
                    .map_err(|e| AppError::db("Error al verificar presentación", e))?
                    .ok_or_else(|| {
                        AppError::validation("Una presentación del borrador ya no existe.")
                    })?;
                existing_pres_names.insert(pres_id.clone(), pres_name);
                (
                    pid.clone(),
                    pres_id.clone(),
                    pname,
                    scale,
                    upp,
                    perishable,
                )
            } else {
                let json_str = item
                    .new_presentation_json
                    .as_deref()
                    .ok_or_else(|| AppError::validation("Falta presentación de la línea."))?;
                let parsed_npres: NewPresentationInput = serde_json::from_str(json_str)
                    .map_err(|e| AppError::db("Error al leer presentación nueva", e))?;
                let pname_pres = parsed_npres.name.trim().to_string();
                if pname_pres.is_empty() {
                    return Err(AppError::validation(
                        "El nombre de la presentación nueva es obligatorio.",
                    ));
                }
                if parsed_npres.sale_price_cents < 0 {
                    return Err(AppError::invalid_price(
                        "El precio de venta de la presentación no puede ser negativo.",
                    ));
                }
                let barcode =
                    presentations::normalize_optional_barcode(parsed_npres.barcode.as_deref());
                presentations::validate_presentation_for_unit_scale(
                    scale,
                    false,
                    parsed_npres.units_per_pack,
                    barcode.as_deref(),
                )?;
                let product_barcode = presentations::normalize_optional_barcode(
                    parsed_npres.product_barcode.as_deref(),
                );
                if let Some(ref pbc) = product_barcode {
                    if existing_product_barcode
                        .as_deref()
                        .map(str::trim)
                        .is_some_and(|s| !s.is_empty())
                    {
                        return Err(AppError::product_barcode_exists());
                    }
                    if let Some(ref box_bc) = barcode {
                        let pnorm = util::normalize_barcode(pbc);
                        let bnorm = util::normalize_barcode(box_bc);
                        if pbc.trim() == box_bc.trim() || (!pnorm.is_empty() && pnorm == bnorm) {
                            return Err(AppError::barcode_duplicate(&pname_pres, pbc));
                        }
                    }
                }
                let pres_id = parsed_npres
                    .id
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .unwrap_or_else(db::new_id);

                if !prepared_new_presentations.contains_key(&pres_id) {
                    new_presentations_order.push(pres_id.clone());
                    prepared_new_presentations.insert(
                        pres_id.clone(),
                        PreparedNewPresentation {
                            presentation_id: pres_id.clone(),
                            product_id: pid.clone(),
                            unit_scale: scale,
                            input: NewPresentationInput {
                                id: Some(pres_id.clone()),
                                name: pname_pres,
                                units_per_pack: parsed_npres.units_per_pack,
                                barcode,
                                sale_price_cents: parsed_npres.sale_price_cents,
                                product_barcode,
                            },
                        },
                    );
                }

                (
                    pid.clone(),
                    pres_id,
                    pname,
                    scale,
                    parsed_npres.units_per_pack,
                    perishable,
                )
            }
        } else {
            let key = product_key_for_draft_item(None, &item.barcode);
            let prep = prepared_new_products.get(&key).ok_or_else(|| {
                AppError::validation("Definición de producto nuevo inconsistente.")
            })?;

            if !validated_new_products.contains_key(&key) {
                let (clean_np, scale, base_id) =
                    validate_and_prepare_new_product(&tx, &prep.input, &prep.barcode)?;
                created_products_order.push(key.clone());
                validated_new_products.insert(key.clone(), (clean_np, scale, base_id));
            }

            let (clean_np, scale, base_id) = &validated_new_products[&key];
            let selected_pres = item
                .presentation_id
                .as_deref()
                .and_then(|pid| {
                    clean_np
                        .presentations
                        .iter()
                        .find(|p| p.id.as_deref() == Some(pid))
                })
                .or_else(|| {
                    clean_np
                        .presentations
                        .iter()
                        .find(|p| p.id.as_deref() == Some(base_id.as_str()))
                })
                .ok_or_else(|| {
                    AppError::validation("La presentación elegida no existe en el producto nuevo.")
                })?;

            (
                prep.product_id.clone(),
                selected_pres.id.clone().unwrap(),
                clean_np.name.clone(),
                *scale,
                selected_pres.units_per_pack,
                clean_np.is_perishable,
            )
        };

        let expiry_date = match item
            .expiry_date
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(raw_exp) => {
                if !is_perishable {
                    return Err(AppError::validation(format!(
                        "El producto no perecedero '{product_name}' no debe tener vencimiento."
                    )));
                }
                Some(util::validate_expiry_date(raw_exp, &today_iso)?)
            }
            None => {
                if is_perishable {
                    return Err(AppError::expiry_required(&product_name));
                }
                None
            }
        };

        let raw_line_cost_cents = item.cost_input_cents.unwrap_or(item.pack_cost_cents);
        let item_line_total_cents = item.line_total_cents.unwrap_or_else(|| {
            util::compute_purchase_line_cost(
                item.pack_count,
                units_per_pack,
                unit_scale,
                &item.cost_input_mode,
                raw_line_cost_cents,
                item.discount_bps,
                item.iva_bps,
            )
            .line_total_cents
        });

        let line_key = (
            resolved_product_id.clone(),
            resolved_pres_id.clone(),
            expiry_date.clone(),
        );

        if let Some(&idx) = line_index_by_key.get(&line_key) {
            let existing = &mut consolidated[idx];
            if existing.pack_cost_cents != item.pack_cost_cents {
                return Err(AppError::cost_mismatch(&product_name));
            }
            existing.pack_count = existing
                .pack_count
                .checked_add(item.pack_count)
                .ok_or_else(|| AppError::invalid_quantity("Cantidad fuera de rango."))?;
            existing.quantity = existing
                .pack_count
                .checked_mul(units_per_pack)
                .ok_or_else(|| AppError::invalid_quantity("Cantidad fuera de rango."))?;
            existing.line_total_cents = existing
                .line_total_cents
                .checked_add(item_line_total_cents)
                .ok_or_else(|| AppError::invalid_price("Total de línea fuera de rango."))?;
            if existing.discount_bps != item.discount_bps {
                existing.discount_bps = 0;
            }
            if existing.iva_bps != item.iva_bps {
                existing.iva_bps = 0;
            }
            existing.unit_cost_mcents =
                util::compute_unit_cost_mcents(existing.line_total_cents, existing.quantity);
            product_latest_unit_cost_mcents
                .insert(resolved_product_id, existing.unit_cost_mcents);
        } else {
            let quantity = item
                .pack_count
                .checked_mul(units_per_pack)
                .ok_or_else(|| AppError::invalid_quantity("Cantidad fuera de rango."))?;
            let line_total_cents = item_line_total_cents;
            let unit_cost_mcents = util::compute_unit_cost_mcents(line_total_cents, quantity);
            product_latest_unit_cost_mcents.insert(resolved_product_id.clone(), unit_cost_mcents);

            let idx = consolidated.len();
            line_index_by_key.insert(line_key, idx);
            consolidated.push(ConsolidatedLine {
                product_id: resolved_product_id,
                presentation_id: resolved_pres_id,
                pack_count: item.pack_count,
                pack_cost_cents: item.pack_cost_cents,
                quantity,
                line_total_cents,
                unit_cost_mcents,
                discount_bps: item.discount_bps,
                iva_bps: item.iva_bps,
                expiry_date,
            });
        }
    }

    // Revalidate all barcodes across DB AND across every new product/presentation in this draft before writes.
    let mut seen_confirm_barcodes: std::collections::HashSet<String> =
        std::collections::HashSet::new();
    for key in &created_products_order {
        let prep = &prepared_new_products[key];
        let (clean_np, _, _) = &validated_new_products[key];
        if let Some(ubc) = crate::purchases::draft::resolve_new_product_unit_barcode(
            clean_np,
            &prep.barcode,
        ) {
            let norm = util::normalize_barcode(&ubc);
            let dedup = if norm.is_empty() { ubc.clone() } else { norm };
            if !seen_confirm_barcodes.insert(dedup) {
                return Err(AppError::barcode_duplicate(&clean_np.name, &ubc));
            }
            presentations::check_barcode_available_across_tables(&tx, &ubc)?;
        }
        for pres in &clean_np.presentations {
            if let Some(ref pbc) = pres.barcode {
                let norm = util::normalize_barcode(pbc);
                let dedup = if norm.is_empty() { pbc.clone() } else { norm };
                if !seen_confirm_barcodes.insert(dedup) {
                    return Err(AppError::barcode_duplicate(&clean_np.name, pbc));
                }
                presentations::check_barcode_available_across_tables(&tx, pbc)?;
            }
        }
    }
    let mut pending_product_barcodes: HashMap<String, String> = HashMap::new();
    for pres_id in &new_presentations_order {
        let p = &prepared_new_presentations[pres_id];
        if let Some(ref bc) = p.input.barcode {
            let norm = util::normalize_barcode(bc);
            let dedup = if norm.is_empty() { bc.clone() } else { norm };
            if !seen_confirm_barcodes.insert(dedup) {
                return Err(AppError::barcode_duplicate(&p.input.name, bc));
            }
            presentations::check_barcode_available_across_tables(&tx, bc)?;
        }
        if let Some(ref pbc) = p.input.product_barcode {
            let norm = util::normalize_barcode(pbc);
            if let Some(prev_bc) = pending_product_barcodes.get(&p.product_id) {
                let prev_norm = util::normalize_barcode(prev_bc);
                if prev_bc.trim() != pbc.trim() && (norm.is_empty() || prev_norm != norm) {
                    return Err(AppError::validation(
                        "Hay códigos de barras de unidad distintos pendientes para el mismo producto.",
                    ));
                }
            } else {
                let dedup = if norm.is_empty() { pbc.clone() } else { norm };
                if !seen_confirm_barcodes.insert(dedup) {
                    return Err(AppError::barcode_duplicate(&p.input.name, pbc));
                }
                presentations::check_barcode_available_across_tables(&tx, pbc)?;
                pending_product_barcodes.insert(p.product_id.clone(), pbc.clone());
            }
        }
    }

    // 3. Insert unique new products, ALL their presentations, and a sale_price per presentation.
    for key in &created_products_order {
        let prep = &prepared_new_products[key];
        let (clean_np, _, _) = &validated_new_products[key];
        let effective_product_barcode =
            crate::purchases::draft::resolve_new_product_unit_barcode(clean_np, &prep.barcode);
        if let Some(ref pbc) = effective_product_barcode {
            presentations::check_barcode_available_across_tables(&tx, pbc)?;
        }

        let unit = units::find_unit_by_id_svc(&tx, &clean_np.unit_id)?;
        let clean_brand = clean_np
            .brand
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        tx.execute(
            "INSERT INTO product (
                id, name, brand, description, barcode, sku, unit_id,
                is_perishable, min_stock, image_path, is_deleted, created_at, updated_at
             ) VALUES (?1, ?2, ?3, NULL, ?4, NULL, ?5, ?6, 0, ?7, 0, ?8, ?8)",
            (
                &prep.product_id,
                &clean_np.name,
                &clean_brand,
                &effective_product_barcode,
                &unit.id,
                if clean_np.is_perishable { 1 } else { 0 },
                &prep.rel_image_path,
                &now,
            ),
        )
        .map_err(|e| AppError::db("Error al crear producto nuevo", e))?;

        for pres in &clean_np.presentations {
            if let Some(ref pbc) = pres.barcode {
                presentations::check_barcode_available_across_tables(&tx, pbc)?;
            }
            let pres_id = pres.id.as_ref().unwrap();
            tx.execute(
                "INSERT INTO product_presentation (
                    id, product_id, name, units_per_pack, barcode, is_base, is_deleted, created_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0, ?7)",
                (
                    pres_id,
                    &prep.product_id,
                    &pres.name,
                    pres.units_per_pack,
                    &pres.barcode,
                    if pres.is_base { 1 } else { 0 },
                    &now,
                ),
            )
            .map_err(|e| AppError::db("Error al crear presentación del producto", e))?;

            tx.execute(
                "INSERT INTO sale_price (id, presentation_id, source, purchase_id, adjustment_id, price_cents, start_date, end_date)
                 VALUES (?1, ?2, 'INITIAL', NULL, NULL, ?3, ?4, NULL)",
                (db::new_id(), pres_id, pres.sale_price_cents, &now),
            )
            .map_err(|e| AppError::db("Error al registrar precio de venta inicial", e))?;
        }
    }

    // 4. Insert new presentations for existing products + their sale_price.
    for pres_id in &new_presentations_order {
        let p = &prepared_new_presentations[pres_id];
        presentations::validate_presentation_for_unit_scale(
            p.unit_scale,
            false,
            p.input.units_per_pack,
            p.input.barcode.as_deref(),
        )?;
        if let Some(ref bc) = p.input.barcode {
            presentations::check_barcode_available_across_tables(&tx, bc)?;
        }

        tx.execute(
            "INSERT INTO product_presentation (
                id, product_id, name, units_per_pack, barcode, is_base, is_deleted, created_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, 0, 0, ?6)",
            (
                &p.presentation_id,
                &p.product_id,
                &p.input.name,
                p.input.units_per_pack,
                &p.input.barcode,
                &now,
            ),
        )
        .map_err(|e| AppError::db("Error al crear presentación nueva", e))?;

        tx.execute(
            "INSERT INTO sale_price (id, presentation_id, source, purchase_id, adjustment_id, price_cents, start_date, end_date)
             VALUES (?1, ?2, 'INITIAL', NULL, NULL, ?3, ?4, NULL)",
            (db::new_id(), &p.presentation_id, p.input.sale_price_cents, &now),
        )
        .map_err(|e| AppError::db("Error al registrar precio de presentación nueva", e))?;
    }

    // 4b. Assign optional unit barcodes to existing products that currently lack one.
    for (product_id, new_unit_bc) in pending_product_barcodes {
        let existing_bc: Option<String> = tx
            .query_row(
                "SELECT barcode FROM product WHERE id = ?1 AND is_deleted = 0",
                [&product_id],
                |r| r.get(0),
            )
            .map_err(|e| AppError::db("Error al verificar código del producto", e))?;
        if existing_bc
            .as_deref()
            .map(str::trim)
            .is_some_and(|s| !s.is_empty())
        {
            return Err(AppError::product_barcode_exists());
        }
        presentations::check_barcode_available_across_tables(&tx, &new_unit_bc)?;
        let updated = tx
            .execute(
                "UPDATE product SET barcode = ?1, updated_at = ?2 WHERE id = ?3 AND barcode IS NULL",
                (&new_unit_bc, &now, &product_id),
            )
            .map_err(|e| AppError::db("Error al asignar código de barras a la unidad", e))?;
        if updated != 1 {
            return Err(AppError::product_barcode_exists());
        }
    }

    // Capture pre-purchase unit_cost_mcents for existing products (NULL if missing or from a system supplier).
    let created_product_ids: std::collections::HashSet<String> = created_products_order
        .iter()
        .map(|k| prepared_new_products[k].product_id.clone())
        .collect();
    let mut prev_cost_by_existing_product: HashMap<String, Option<i64>> = HashMap::new();
    for line in &consolidated {
        if created_product_ids.contains(&line.product_id)
            || prev_cost_by_existing_product.contains_key(&line.product_id)
        {
            continue;
        }
        let current_pp: Option<(i64, i64)> = tx
            .query_row(
                "SELECT pp.unit_cost_mcents, COALESCE(s.is_system, 0)
                 FROM purchase_price pp
                 LEFT JOIN purchase p ON p.id = pp.purchase_id
                 LEFT JOIN supplier s ON s.id = p.supplier_id
                 WHERE pp.product_id = ?1 AND pp.end_date IS NULL",
                [&line.product_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(|e| AppError::db("Error al consultar costo previo del producto", e))?;
        let recorded_prev = match current_pp {
            Some((mcents, is_sys)) if is_sys == 0 => Some(mcents),
            _ => None,
        };
        prev_cost_by_existing_product.insert(line.product_id.clone(), recorded_prev);
    }

    let supplier_is_system: bool = tx
        .query_row(
            "SELECT is_system FROM supplier WHERE id = ?1",
            [&supplier_id],
            |r| r.get::<_, i64>(0),
        )
        .map(|v| v == 1)
        .unwrap_or(false);

    // 5. Compute exact purchase total and insert purchase header first so purchase_price.purchase_id is valid.
    let total_cents: i64 = consolidated.iter().map(|l| l.line_total_cents).sum();

    let purchase_id = db::new_id();
    tx.execute(
        "INSERT INTO purchase (
            id, supplier_id, scanner_id, document_number,
            purchase_date, total_cents, status, notes, created_at
         ) VALUES (?1, ?2, NULL, ?3, ?4, ?5, 'COMPLETED', ?6, ?7)",
        (
            &purchase_id,
            &supplier_id,
            &document_number,
            &purchase_date,
            total_cents,
            &notes,
            &now,
        ),
    )
    .map_err(|e| AppError::db("Error al registrar compra", e))?;

    // 6. Update current purchase_price (in unit_cost_mcents) for every product if changed or replacing system estimate.
    for (product_id, new_unit_cost_mcents) in product_latest_unit_cost_mcents {
        let current_pp: Option<(String, i64, i64)> = tx
            .query_row(
                "SELECT pp.id, pp.unit_cost_mcents, COALESCE(s.is_system, 0)
                 FROM purchase_price pp
                 LEFT JOIN purchase p ON p.id = pp.purchase_id
                 LEFT JOIN supplier s ON s.id = p.supplier_id
                 WHERE pp.product_id = ?1 AND pp.end_date IS NULL",
                [&product_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
            .map_err(|e| AppError::db("Error al consultar costo vigente", e))?;

        match current_pp {
            Some((_pp_id, cur_mcents, from_sys))
                if cur_mcents == new_unit_cost_mcents
                    && (from_sys == 0 || supplier_is_system) => {}
            Some((pp_id, _, _)) => {
                tx.execute(
                    "UPDATE purchase_price SET end_date = ?1 WHERE id = ?2",
                    (&now, &pp_id),
                )
                .map_err(|e| AppError::db("Error al cerrar costo anterior", e))?;

                tx.execute(
                    "INSERT INTO purchase_price (id, product_id, purchase_id, unit_cost_mcents, start_date, end_date)
                     VALUES (?1, ?2, ?3, ?4, ?5, NULL)",
                    (db::new_id(), &product_id, &purchase_id, new_unit_cost_mcents, &now),
                )
                .map_err(|e| AppError::db("Error al registrar nuevo costo vigente", e))?;
            }
            None => {
                tx.execute(
                    "INSERT INTO purchase_price (id, product_id, purchase_id, unit_cost_mcents, start_date, end_date)
                     VALUES (?1, ?2, ?3, ?4, ?5, NULL)",
                    (db::new_id(), &product_id, &purchase_id, new_unit_cost_mcents, &now),
                )
                .map_err(|e| AppError::db("Error al registrar costo vigente", e))?;
            }
        }
    }

    // 6b. Apply draft_price_change rows for existing products that have lines in this draft.
    let existing_products_in_draft: std::collections::HashSet<String> = consolidated
        .iter()
        .map(|l| l.product_id.clone())
        .filter(|pid| !created_product_ids.contains(pid))
        .collect();

    let draft_price_changes: Vec<(String, i64)> = {
        let mut stmt = tx
            .prepare(
                "SELECT presentation_id, new_price_cents
                 FROM draft_price_change
                 WHERE draft_id = ?1
                 ORDER BY rowid ASC",
            )
            .map_err(|e| AppError::db("Error al consultar cambios de precio del borrador", e))?;
        let rows = stmt
            .query_map([draft_id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))
            .map_err(|e| AppError::db("Error al leer cambios de precio del borrador", e))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| AppError::db("Error al mapear cambios de precio del borrador", e))?;
        rows
    };

    for (pres_id, new_sp) in draft_price_changes {
        if !(0..crate::products::MAX_SALE_PRICE_CENTS).contains(&new_sp) {
            return Err(AppError::invalid_price(
                "Uno de los precios de venta propuestos es inválido.",
            ));
        }
        if prepared_new_presentations.contains_key(&pres_id) {
            return Err(AppError::price_change_invalid(
                "Los precios de presentaciones nuevas se definen dentro de la presentación.",
            ));
        }

        let owner_pid: Option<String> = tx
            .query_row(
                "SELECT pp.product_id
                 FROM product_presentation pp
                 JOIN product p ON p.id = pp.product_id
                 WHERE pp.id = ?1 AND pp.is_deleted = 0 AND p.is_deleted = 0",
                [&pres_id],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| AppError::db("Error al validar presentación del cambio de precio", e))?;

        let Some(pid) = owner_pid else {
            return Err(AppError::price_change_invalid(
                "Uno de los cambios de precio apunta a una presentación archivada o inexistente.",
            ));
        };

        if !existing_products_in_draft.contains(&pid) {
            return Err(AppError::price_change_invalid(
                "Uno de los cambios de precio corresponde a un producto que no tiene líneas en el ingreso.",
            ));
        }

        let current_sp: Option<(String, i64)> = tx
            .query_row(
                "SELECT id, price_cents FROM sale_price WHERE presentation_id = ?1 AND end_date IS NULL",
                [&pres_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(|e| AppError::db("Error al consultar precio de venta vigente", e))?;

        match current_sp {
            Some((_, cur_cents)) if cur_cents == new_sp => {
                // Igual al vigente: se ignora.
            }
            Some((cur_sp_id, cur_cents)) => {
                tx.execute(
                    "UPDATE sale_price SET end_date = ?1 WHERE id = ?2",
                    (&now, &cur_sp_id),
                )
                .map_err(|e| AppError::db("Error al cerrar precio de venta anterior", e))?;
                tx.execute(
                    "INSERT INTO sale_price (id, presentation_id, source, purchase_id, adjustment_id, price_cents, start_date, end_date)
                     VALUES (?1, ?2, 'PURCHASE', ?3, NULL, ?4, ?5, NULL)",
                    (db::new_id(), &pres_id, &purchase_id, new_sp, &now),
                )
                .map_err(|e| AppError::db("Error al registrar nuevo precio de venta", e))?;
                tx.execute(
                    "INSERT INTO purchase_price_change (id, purchase_id, presentation_id, prev_price_cents, new_price_cents)
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                    (db::new_id(), &purchase_id, &pres_id, cur_cents, new_sp),
                )
                .map_err(|e| AppError::db("Error al registrar cambio de precio de venta", e))?;
            }
            None => {
                tx.execute(
                    "INSERT INTO sale_price (id, presentation_id, source, purchase_id, adjustment_id, price_cents, start_date, end_date)
                     VALUES (?1, ?2, 'PURCHASE', ?3, NULL, ?4, ?5, NULL)",
                    (db::new_id(), &pres_id, &purchase_id, new_sp, &now),
                )
                .map_err(|e| AppError::db("Error al registrar precio de venta", e))?;
                tx.execute(
                    "INSERT INTO purchase_price_change (id, purchase_id, presentation_id, prev_price_cents, new_price_cents)
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                    (db::new_id(), &purchase_id, &pres_id, 0_i64, new_sp),
                )
                .map_err(|e| AppError::db("Error al registrar cambio de precio de venta", e))?;
            }
        }
    }

    for line in &consolidated {
        let purchase_item_id = db::new_id();
        let prev_unit_cost_mcents = prev_cost_by_existing_product
            .get(&line.product_id)
            .copied()
            .flatten();
        tx.execute(
            "INSERT INTO purchase_item (
                id, purchase_id, product_id, presentation_id,
                pack_count, quantity, line_total_cents, prev_unit_cost_mcents,
                discount_bps, iva_bps, expiry_date
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            (
                &purchase_item_id,
                &purchase_id,
                &line.product_id,
                &line.presentation_id,
                line.pack_count,
                line.quantity,
                line.line_total_cents,
                prev_unit_cost_mcents,
                line.discount_bps,
                line.iva_bps,
                &line.expiry_date,
            ),
        )
        .map_err(|e| AppError::db("Error al registrar ítem de compra", e))?;

        let batch_id = db::new_id();
        tx.execute(
            "INSERT INTO batch (
                id, product_id, purchase_item_id, expiry_date,
                quantity, unit_cost_mcents, received_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            (
                &batch_id,
                &line.product_id,
                &purchase_item_id,
                &line.expiry_date,
                line.quantity,
                line.unit_cost_mcents,
                &now,
            ),
        )
        .map_err(|e| AppError::db("Error al crear lote de stock", e))?;

        tx.execute(
            "INSERT INTO stock_movement (
                id, product_id, batch_id, quantity_delta, reason,
                scanner_id, reference_type, reference_id, note, created_at
             ) VALUES (?1, ?2, ?3, ?4, 'PURCHASE', NULL, 'PURCHASE', ?5, ?6, ?7)",
            (
                db::new_id(),
                &line.product_id,
                &batch_id,
                line.quantity,
                &purchase_id,
                &notes,
                &now,
            ),
        )
        .map_err(|e| AppError::db("Error al registrar movimiento de compra", e))?;
    }

    tx.execute(
        "UPDATE draft_purchase
         SET status = 'CONFIRMED', document_number = ?1, updated_at = ?2
         WHERE id = ?3",
        (&document_number, &now, draft_id),
    )
    .map_err(|e| AppError::db("Error al cerrar borrador", e))?;

    tx.commit()
        .map_err(|e| AppError::db("Error al confirmar transacción de compra", e))?;

    Ok(PurchaseConfirmResultDto {
        purchase_id,
        created_products_count: created_products_order.len(),
        total_cents,
    })
}

#[tauri::command]
pub fn purchase_find_duplicates(
    db: State<'_, Db>,
    supplier_id: String,
    document_number: String,
) -> AppResult<Vec<DuplicatePurchaseDto>> {
    let conn = db
        .0
        .lock()
        .map_err(|_| AppError::new("DB_ERROR", "No se pudo bloquear la base de datos."))?;
    find_duplicate_purchases_svc(&conn, &supplier_id, &document_number)
}

#[tauri::command]
pub fn purchase_confirm(
    db: State<'_, Db>,
    app_paths: State<'_, AppPaths>,
    draft_id: String,
    document_number: Option<String>,
) -> AppResult<PurchaseConfirmResultDto> {
    let mut conn = db
        .0
        .lock()
        .map_err(|_| AppError::new("DB_ERROR", "No se pudo bloquear la base de datos."))?;
    confirm_purchase_svc(&mut conn, &app_paths, &draft_id, document_number.as_deref())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::{lookup_barcode_svc, CatalogDb, LookupBarcodeResult};
    use crate::purchases::draft::{
        add_draft_item_svc, open_draft_svc, update_draft_header_svc, AddDraftItemInput,
        NewProductPresentationInput, UpdateDraftHeaderInput,
    };
    use crate::suppliers::{create_supplier_svc, CreateSupplierInput};

    fn test_paths(label: &str) -> (PathBuf, AppPaths) {
        let root = std::env::temp_dir().join(format!("ms_test_{label}_{}", db::new_id()));
        std::fs::create_dir_all(&root).unwrap();
        let paths = AppPaths::from_app_data_dir(root.clone());
        (root, paths)
    }

    fn today_plus(conn: &Connection, days: i64) -> String {
        conn.query_row(
            "SELECT date('now', 'localtime', ?1)",
            [format!("+{days} days")],
            |r| r.get(0),
        )
        .unwrap()
    }

    fn base_pres_input(id: Option<String>, sale_price_cents: i64) -> NewProductPresentationInput {
        NewProductPresentationInput {
            id,
            name: "Unidad".to_string(),
            units_per_pack: 1,
            barcode: None,
            is_base: true,
            sale_price_cents,
        }
    }

    #[test]
    fn confirm_new_product_creates_prices_purchase_batch_movement_and_copies_image() {
        let db = Db::open_in_memory().unwrap();
        let mut conn = db.0.lock().unwrap();
        let (root, paths) = test_paths("new_prod");

        let src_img = root.join("sample.jpg");
        std::fs::write(&src_img, b"fake-jpeg-bytes").unwrap();

        let sup = crate::suppliers::list_suppliers_svc(&conn)
            .unwrap()
            .into_iter()
            .find(|s| s.name == "Stock inicial")
            .unwrap_or_else(|| {
                create_supplier_svc(
                    &conn,
                    CreateSupplierInput {
                        name: "Distribuidora Norte".to_string(),
                        phone: None,
                        notes: None,
                    },
                )
                .unwrap()
            });
        let unit = units::find_unit_by_code_svc(&conn, "UNIT").unwrap();
        let exp = today_plus(&conn, 30);

        let draft = open_draft_svc(&conn, &paths).unwrap();
        update_draft_header_svc(
            &conn,
            &paths,
            &draft.id,
            UpdateDraftHeaderInput {
                supplier_id: Some(sup.id),
                document_number: Some("0001-0001".to_string()),
                purchase_date: draft.purchase_date.clone(),
                notes: None,
                default_iva_bps: None,
            },
        )
        .unwrap();

        add_draft_item_svc(
            &conn,
            &paths,
            &draft.id,
            AddDraftItemInput {
                barcode: "7791234567890".to_string(),
                product_id: None,
                presentation_id: None,
                new_product: Some(NewProductInput {
                    name: "Galletitas".to_string(),
                    brand: None,
                    unit_id: unit.id,
                    is_perishable: true,
                    image_source_path: Some(src_img.to_string_lossy().to_string()),
                    unit_barcode_is_null: false,
                    barcode: None,
                    presentations: vec![base_pres_input(None, 150_000)],
                }),
                new_presentation: None,
                pack_count: 10,
                pack_cost_cents: 90_000,
                expiry_date: Some(exp),
                cost_input_mode: None,
                cost_input_cents: None,
                discount_bps: None,
                iva_bps: None,
            },
        )
        .unwrap();

        let res = confirm_purchase_svc(&mut conn, &paths, &draft.id, None).unwrap();
        assert_eq!(res.created_products_count, 1);
        assert_eq!(res.total_cents, 900_000);

        let (prod_id, rel_img): (String, Option<String>) = conn
            .query_row("SELECT id, image_path FROM product", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .unwrap();
        assert!(rel_img.is_some());
        assert!(paths.resolve_product_image(rel_img.as_deref()).is_some());

        let sale_cents: i64 = conn
            .query_row(
                "SELECT sp.price_cents
                 FROM sale_price sp
                 JOIN product_presentation pp ON pp.id = sp.presentation_id
                 WHERE pp.product_id = ?1 AND sp.end_date IS NULL",
                [&prod_id],
                |r| r.get(0),
            )
            .unwrap();
        let unit_cost_mcents: i64 = conn
            .query_row(
                "SELECT unit_cost_mcents FROM purchase_price WHERE product_id = ?1 AND end_date IS NULL",
                [&prod_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(sale_cents, 150_000);
        assert_eq!(unit_cost_mcents, 90_000_000);

        let stock: i64 = conn
            .query_row(
                "SELECT quantity FROM v_stock WHERE product_id = ?1",
                [&prod_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(stock, 10);

        let mov_delta: i64 = conn
            .query_row(
                "SELECT quantity_delta FROM stock_movement WHERE reference_id = ?1 AND reason = 'PURCHASE'",
                [&res.purchase_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(mov_delta, 10);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn boxes_of_12_create_base_units_exact_totals_and_millicents() {
        let db = Db::open_in_memory().unwrap();
        let mut conn = db.0.lock().unwrap();
        let (root, paths) = test_paths("boxes_12");

        let sup = create_supplier_svc(
            &conn,
            CreateSupplierInput {
                name: "Mayorista".to_string(),
                phone: None,
                notes: None,
            },
        )
        .unwrap();
        let unit = units::find_unit_by_code_svc(&conn, "UNIT").unwrap();

        let base_id = db::new_id();
        let box_id = db::new_id();

        let draft = open_draft_svc(&conn, &paths).unwrap();
        update_draft_header_svc(
            &conn,
            &paths,
            &draft.id,
            UpdateDraftHeaderInput {
                supplier_id: Some(sup.id),
                document_number: None,
                purchase_date: draft.purchase_date.clone(),
                notes: None,
                default_iva_bps: None,
            },
        )
        .unwrap();

        // 5 boxes x12 at $1.000/box (100_000 cents/box) -> 60 units, $5.000 (500_000 cents), unit_cost_mcents = 8_333_333
        add_draft_item_svc(
            &conn,
            &paths,
            &draft.id,
            AddDraftItemInput {
                barcode: "779400001".to_string(),
                product_id: None,
                presentation_id: Some(box_id.clone()),
                new_product: Some(NewProductInput {
                    name: "Turrón".to_string(),
                    brand: None,
                    unit_id: unit.id,
                    is_perishable: false,
                    image_source_path: None,
                    unit_barcode_is_null: false,
                    barcode: None,
                    presentations: vec![
                        base_pres_input(Some(base_id.clone()), 12_000),
                        NewProductPresentationInput {
                            id: Some(box_id.clone()),
                            name: "Caja x12".to_string(),
                            units_per_pack: 12,
                            barcode: Some("1779400001".to_string()),
                            is_base: false,
                            sale_price_cents: 130_000,
                        },
                    ],
                }),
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

        let res = confirm_purchase_svc(&mut conn, &paths, &draft.id, None).unwrap();
        assert_eq!(res.created_products_count, 1);
        assert_eq!(res.total_cents, 500_000);

        let (batch_qty, batch_mcents): (i64, i64) = conn
            .query_row(
                "SELECT quantity, unit_cost_mcents FROM batch",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(batch_qty, 60);
        assert_eq!(batch_mcents, 8_333_333);

        let mov_delta: i64 = conn
            .query_row("SELECT quantity_delta FROM stock_movement", [], |r| r.get(0))
            .unwrap();
        assert_eq!(mov_delta, 60);

        let active_prices: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sale_price WHERE end_date IS NULL",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(active_prices, 2);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn same_product_in_box_and_units_same_expiry_creates_two_lines_and_two_batches() {
        let db = Db::open_in_memory().unwrap();
        let mut conn = db.0.lock().unwrap();
        let (root, paths) = test_paths("box_and_unit_same_exp");
        let now = db::now_utc_iso(&conn).unwrap();
        let unit = units::find_unit_by_code_svc(&conn, "UNIT").unwrap();

        let sup = create_supplier_svc(
            &conn,
            CreateSupplierInput {
                name: "Prov".to_string(),
                phone: None,
                notes: None,
            },
        )
        .unwrap();

        let prod_id = db::new_id();
        let base_id = db::new_id();
        let box_id = db::new_id();
        conn.execute(
            "INSERT INTO product (id, name, barcode, unit_id, is_perishable, min_stock, is_deleted, created_at, updated_at)
             VALUES (?1, 'Postre', '779500001', ?2, 1, 0, 0, ?3, ?3)",
            (&prod_id, &unit.id, &now),
        )
        .unwrap();
        conn.execute(
            "INSERT INTO product_presentation (id, product_id, name, units_per_pack, barcode, is_base, is_deleted, created_at)
             VALUES (?1, ?2, 'Unidad', 1, NULL, 1, 0, ?3)",
            (&base_id, &prod_id, &now),
        )
        .unwrap();
        conn.execute(
            "INSERT INTO product_presentation (id, product_id, name, units_per_pack, barcode, is_base, is_deleted, created_at)
             VALUES (?1, ?2, 'Caja x12', 12, NULL, 0, 0, ?3)",
            (&box_id, &prod_id, &now),
        )
        .unwrap();

        let exp = today_plus(&conn, 15);
        let draft = open_draft_svc(&conn, &paths).unwrap();
        update_draft_header_svc(
            &conn,
            &paths,
            &draft.id,
            UpdateDraftHeaderInput {
                supplier_id: Some(sup.id),
                document_number: None,
                purchase_date: draft.purchase_date.clone(),
                notes: None,
                default_iva_bps: None,
            },
        )
        .unwrap();

        // 1 box x12 at 100_000 cents + 3 units at 9_000 cents, same expiry
        add_draft_item_svc(
            &conn,
            &paths,
            &draft.id,
            AddDraftItemInput {
                barcode: "779500001".to_string(),
                product_id: Some(prod_id.clone()),
                presentation_id: Some(box_id),
                new_product: None,
                new_presentation: None,
                pack_count: 1,
                pack_cost_cents: 100_000,
                expiry_date: Some(exp.clone()),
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
            &draft.id,
            AddDraftItemInput {
                barcode: "779500001".to_string(),
                product_id: Some(prod_id.clone()),
                presentation_id: Some(base_id),
                new_product: None,
                new_presentation: None,
                pack_count: 3,
                pack_cost_cents: 9_000,
                expiry_date: Some(exp),
                cost_input_mode: None,
                cost_input_cents: None,
                discount_bps: None,
                iva_bps: None,
            },
        )
        .unwrap();

        let res = confirm_purchase_svc(&mut conn, &paths, &draft.id, None).unwrap();
        assert_eq!(res.total_cents, 127_000);

        let pi_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM purchase_item", [], |r| r.get(0))
            .unwrap();
        let batch_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM batch", [], |r| r.get(0))
            .unwrap();
        let stock: i64 = conn
            .query_row(
                "SELECT quantity FROM v_stock WHERE product_id = ?1",
                [&prod_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(pi_count, 2);
        assert_eq!(batch_count, 2);
        assert_eq!(stock, 15);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn empty_barcodes_on_multiple_presentations_are_valid_and_unique_constraint_ignores_nulls() {
        let db = Db::open_in_memory().unwrap();
        let mut conn = db.0.lock().unwrap();
        let (root, paths) = test_paths("codeless_boxes");

        let sup = create_supplier_svc(
            &conn,
            CreateSupplierInput {
                name: "Prov".to_string(),
                phone: None,
                notes: None,
            },
        )
        .unwrap();
        let unit = units::find_unit_by_code_svc(&conn, "UNIT").unwrap();
        let box6_id = db::new_id();
        let box12_id = db::new_id();

        let draft = open_draft_svc(&conn, &paths).unwrap();
        update_draft_header_svc(
            &conn,
            &paths,
            &draft.id,
            UpdateDraftHeaderInput {
                supplier_id: Some(sup.id),
                document_number: None,
                purchase_date: draft.purchase_date.clone(),
                notes: None,
                default_iva_bps: None,
            },
        )
        .unwrap();

        add_draft_item_svc(
            &conn,
            &paths,
            &draft.id,
            AddDraftItemInput {
                barcode: "779600001".to_string(),
                product_id: None,
                presentation_id: Some(box6_id.clone()),
                new_product: Some(NewProductInput {
                    name: "Agua".to_string(),
                    brand: None,
                    unit_id: unit.id,
                    is_perishable: false,
                    image_source_path: None,
                    unit_barcode_is_null: false,
                    barcode: None,
                    presentations: vec![
                        base_pres_input(None, 80_000),
                        NewProductPresentationInput {
                            id: Some(box6_id),
                            name: "Pack x6".to_string(),
                            units_per_pack: 6,
                            barcode: Some("   ".to_string()),
                            is_base: false,
                            sale_price_cents: 450_000,
                        },
                        NewProductPresentationInput {
                            id: Some(box12_id),
                            name: "Pack x12".to_string(),
                            units_per_pack: 12,
                            barcode: Some("".to_string()),
                            is_base: false,
                            sale_price_cents: 850_000,
                        },
                    ],
                }),
                new_presentation: None,
                pack_count: 2,
                pack_cost_cents: 300_000,
                expiry_date: None,
                cost_input_mode: None,
                cost_input_cents: None,
                discount_bps: None,
                iva_bps: None,
            },
        )
        .unwrap();

        let res = confirm_purchase_svc(&mut conn, &paths, &draft.id, None).unwrap();
        assert_eq!(res.created_products_count, 1);

        let pres_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM product_presentation WHERE barcode IS NULL",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(pres_count, 3);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn extra_presentation_on_kg_product_is_rejected() {
        let db = Db::open_in_memory().unwrap();
        let conn = db.0.lock().unwrap();
        let (root, paths) = test_paths("kg_no_extra_pres");
        let kg = units::find_unit_by_code_svc(&conn, "KG").unwrap();
        let draft = open_draft_svc(&conn, &paths).unwrap();

        let err = add_draft_item_svc(
            &conn,
            &paths,
            &draft.id,
            AddDraftItemInput {
                barcode: "779650001".to_string(),
                product_id: None,
                presentation_id: None,
                new_product: Some(NewProductInput {
                    name: "Queso".to_string(),
                    brand: None,
                    unit_id: kg.id,
                    is_perishable: false,
                    image_source_path: None,
                    unit_barcode_is_null: false,
                    barcode: None,
                    presentations: vec![
                        NewProductPresentationInput {
                            id: None,
                            name: "Kilogramo".to_string(),
                            units_per_pack: 1,
                            barcode: None,
                            is_base: true,
                            sale_price_cents: 900_000,
                        },
                        NewProductPresentationInput {
                            id: None,
                            name: "Horma".to_string(),
                            units_per_pack: 4,
                            barcode: None,
                            is_base: false,
                            sale_price_cents: 3_400_000,
                        },
                    ],
                }),
                new_presentation: None,
                pack_count: 1000,
                pack_cost_cents: 600_000,
                expiry_date: None,
                cost_input_mode: None,
                cost_input_cents: None,
                discount_bps: None,
                iva_bps: None,
            },
        )
        .unwrap_err();
        assert_eq!(err.code, "VALIDATION_ERROR");

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn confirm_existing_product_adds_batch_and_updates_purchase_price() {
        let db = Db::open_in_memory().unwrap();
        let mut conn = db.0.lock().unwrap();
        let (root, paths) = test_paths("existing_prod");
        let now = db::now_utc_iso(&conn).unwrap();
        let unit = units::find_unit_by_code_svc(&conn, "UNIT").unwrap();

        let sup = create_supplier_svc(
            &conn,
            CreateSupplierInput {
                name: "Prov 1".to_string(),
                phone: None,
                notes: None,
            },
        )
        .unwrap();

        let prod_id = db::new_id();
        let pres_id = db::new_id();
        conn.execute(
            "INSERT INTO product (id, name, barcode, unit_id, is_perishable, min_stock, is_deleted, created_at, updated_at)
             VALUES (?1, 'Aceite', '779000111', ?2, 0, 0, 0, ?3, ?3)",
            (&prod_id, &unit.id, &now),
        )
        .unwrap();
        conn.execute(
            "INSERT INTO product_presentation (id, product_id, name, units_per_pack, barcode, is_base, is_deleted, created_at)
             VALUES (?1, ?2, 'Unidad', 1, NULL, 1, 0, ?3)",
            (&pres_id, &prod_id, &now),
        )
        .unwrap();
        conn.execute(
            "INSERT INTO purchase_price (id, product_id, unit_cost_mcents, start_date, end_date)
             VALUES (?1, ?2, 100_000_000, ?3, NULL)",
            (db::new_id(), &prod_id, &now),
        )
        .unwrap();

        let draft = open_draft_svc(&conn, &paths).unwrap();
        update_draft_header_svc(
            &conn,
            &paths,
            &draft.id,
            UpdateDraftHeaderInput {
                supplier_id: Some(sup.id),
                document_number: None,
                purchase_date: draft.purchase_date.clone(),
                notes: None,
                default_iva_bps: None,
            },
        )
        .unwrap();

        add_draft_item_svc(
            &conn,
            &paths,
            &draft.id,
            AddDraftItemInput {
                barcode: "779000111".to_string(),
                product_id: Some(prod_id.clone()),
                presentation_id: Some(pres_id),
                new_product: None,
                new_presentation: None,
                pack_count: 6,
                pack_cost_cents: 120_000,
                expiry_date: None,
                cost_input_mode: None,
                cost_input_cents: None,
                discount_bps: None,
                iva_bps: None,
            },
        )
        .unwrap();

        let res = confirm_purchase_svc(&mut conn, &paths, &draft.id, None).unwrap();
        assert_eq!(res.created_products_count, 0);
        assert_eq!(res.total_cents, 720_000);

        let prod_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM product", [], |r| r.get(0))
            .unwrap();
        assert_eq!(prod_count, 1);

        let current_mcents: i64 = conn
            .query_row(
                "SELECT unit_cost_mcents FROM purchase_price WHERE product_id = ?1 AND end_date IS NULL",
                [&prod_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(current_mcents, 120_000_000);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn same_new_product_two_expiries_creates_one_product_and_two_batches() {
        let db = Db::open_in_memory().unwrap();
        let mut conn = db.0.lock().unwrap();
        let (root, paths) = test_paths("two_exp");

        let sup = create_supplier_svc(
            &conn,
            CreateSupplierInput {
                name: "Prov 1".to_string(),
                phone: None,
                notes: None,
            },
        )
        .unwrap();
        let unit = units::find_unit_by_code_svc(&conn, "UNIT").unwrap();
        let exp1 = today_plus(&conn, 10);
        let exp2 = today_plus(&conn, 20);
        let base_id = db::new_id();

        let draft = open_draft_svc(&conn, &paths).unwrap();
        update_draft_header_svc(
            &conn,
            &paths,
            &draft.id,
            UpdateDraftHeaderInput {
                supplier_id: Some(sup.id),
                document_number: None,
                purchase_date: draft.purchase_date.clone(),
                notes: None,
                default_iva_bps: None,
            },
        )
        .unwrap();

        let np = NewProductInput {
            name: "Leche".to_string(),
            brand: None,
            barcode: None,
            unit_id: unit.id,
            is_perishable: true,
            image_source_path: None,
            unit_barcode_is_null: false,
            presentations: vec![base_pres_input(Some(base_id.clone()), 200_000)],
        };

        add_draft_item_svc(
            &conn,
            &paths,
            &draft.id,
            AddDraftItemInput {
                barcode: "779222222".to_string(),
                product_id: None,
                presentation_id: Some(base_id.clone()),
                new_product: Some(np.clone()),
                new_presentation: None,
                pack_count: 4,
                pack_cost_cents: 130_000,
                expiry_date: Some(exp1),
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
            &draft.id,
            AddDraftItemInput {
                barcode: "00779222222".to_string(),
                product_id: None,
                presentation_id: Some(base_id),
                new_product: Some(np),
                new_presentation: None,
                pack_count: 6,
                pack_cost_cents: 130_000,
                expiry_date: Some(exp2),
                cost_input_mode: None,
                cost_input_cents: None,
                discount_bps: None,
                iva_bps: None,
            },
        )
        .unwrap();

        let res = confirm_purchase_svc(&mut conn, &paths, &draft.id, None).unwrap();
        assert_eq!(res.created_products_count, 1);

        let prod_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM product", [], |r| r.get(0))
            .unwrap();
        let batch_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM batch", [], |r| r.get(0))
            .unwrap();
        let stock: i64 = conn
            .query_row("SELECT quantity FROM v_stock", [], |r| r.get(0))
            .unwrap();
        assert_eq!(prod_count, 1);
        assert_eq!(batch_count, 2);
        assert_eq!(stock, 10);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn perishable_without_expiry_and_cost_mismatch_fail() {
        let db = Db::open_in_memory().unwrap();
        let conn = db.0.lock().unwrap();
        let (root, paths) = test_paths("perishable_err");
        let unit = units::find_unit_by_code_svc(&conn, "UNIT").unwrap();
        let draft = open_draft_svc(&conn, &paths).unwrap();
        let exp = today_plus(&conn, 15);
        let base_id = db::new_id();

        let np = NewProductInput {
            name: "Yogur".to_string(),
            brand: None,
            barcode: None,
            unit_id: unit.id,
            is_perishable: true,
            image_source_path: None,
            unit_barcode_is_null: false,
            presentations: vec![base_pres_input(Some(base_id.clone()), 100_000)],
        };

        let err_exp = add_draft_item_svc(
            &conn,
            &paths,
            &draft.id,
            AddDraftItemInput {
                barcode: "779333".to_string(),
                product_id: None,
                presentation_id: Some(base_id.clone()),
                new_product: Some(np.clone()),
                new_presentation: None,
                pack_count: 2,
                pack_cost_cents: 60_000,
                expiry_date: None,
                cost_input_mode: None,
                cost_input_cents: None,
                discount_bps: None,
                iva_bps: None,
            },
        )
        .unwrap_err();
        assert_eq!(err_exp.code, "EXPIRY_REQUIRED");

        add_draft_item_svc(
            &conn,
            &paths,
            &draft.id,
            AddDraftItemInput {
                barcode: "779333".to_string(),
                product_id: None,
                presentation_id: Some(base_id.clone()),
                new_product: Some(np.clone()),
                new_presentation: None,
                pack_count: 2,
                pack_cost_cents: 60_000,
                expiry_date: Some(exp.clone()),
                cost_input_mode: None,
                cost_input_cents: None,
                discount_bps: None,
                iva_bps: None,
            },
        )
        .unwrap();

        let err_cost = add_draft_item_svc(
            &conn,
            &paths,
            &draft.id,
            AddDraftItemInput {
                barcode: "779333".to_string(),
                product_id: None,
                presentation_id: Some(base_id),
                new_product: Some(np),
                new_presentation: None,
                pack_count: 1,
                pack_cost_cents: 65_000,
                expiry_date: Some(exp),
                cost_input_mode: None,
                cost_input_cents: None,
                discount_bps: None,
                iva_bps: None,
            },
        )
        .unwrap_err();
        assert_eq!(err_cost.code, "COST_MISMATCH");

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn mid_transaction_failure_rolls_back_presentations_prices_and_copied_images() {
        let db = Db::open_in_memory().unwrap();
        let mut conn = db.0.lock().unwrap();
        let (root, paths) = test_paths("rollback_img");

        let src_img = root.join("orphan_test.jpg");
        std::fs::write(&src_img, b"img").unwrap();

        let sup = create_supplier_svc(
            &conn,
            CreateSupplierInput {
                name: "Prov".to_string(),
                phone: None,
                notes: None,
            },
        )
        .unwrap();
        let unit = units::find_unit_by_code_svc(&conn, "UNIT").unwrap();
        let draft = open_draft_svc(&conn, &paths).unwrap();
        update_draft_header_svc(
            &conn,
            &paths,
            &draft.id,
            UpdateDraftHeaderInput {
                supplier_id: Some(sup.id),
                document_number: None,
                purchase_date: draft.purchase_date.clone(),
                notes: None,
                default_iva_bps: None,
            },
        )
        .unwrap();

        add_draft_item_svc(
            &conn,
            &paths,
            &draft.id,
            AddDraftItemInput {
                barcode: "779555666".to_string(),
                product_id: None,
                presentation_id: None,
                new_product: Some(NewProductInput {
                    name: "Nuevo con foto".to_string(),
                    brand: None,
                    unit_id: unit.id.clone(),
                    is_perishable: false,
                    image_source_path: Some(src_img.to_string_lossy().to_string()),
                    unit_barcode_is_null: false,
                    barcode: None,
                    presentations: vec![
                        base_pres_input(None, 100_000),
                        NewProductPresentationInput {
                            id: None,
                            name: "Caja x10".to_string(),
                            units_per_pack: 10,
                            barcode: Some("1779555666".to_string()),
                            is_base: false,
                            sale_price_cents: 950_000,
                        },
                    ],
                }),
                new_presentation: None,
                pack_count: 3,
                pack_cost_cents: 50_000,
                expiry_date: None,
                cost_input_mode: None,
                cost_input_cents: None,
                discount_bps: None,
                iva_bps: None,
            },
        )
        .unwrap();

        // Simulate another product with same barcode inserted before confirm runs
        let now = db::now_utc_iso(&conn).unwrap();
        conn.execute(
            "INSERT INTO product (id, name, barcode, unit_id, is_perishable, min_stock, is_deleted, created_at, updated_at)
             VALUES (?1, 'Producto Preexistente', '00779555666', ?2, 0, 0, 0, ?3, ?3)",
            (db::new_id(), &unit.id, &now),
        )
        .unwrap();

        let err = confirm_purchase_svc(&mut conn, &paths, &draft.id, None).unwrap_err();
        assert_eq!(err.code, "BARCODE_DUPLICATE");
        assert!(err.message.contains("Producto Preexistente"));

        let purchase_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM purchase", [], |r| r.get(0))
            .unwrap();
        let pres_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM product_presentation", [], |r| r.get(0))
            .unwrap();
        let price_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM sale_price", [], |r| r.get(0))
            .unwrap();
        assert_eq!(purchase_count, 0);
        assert_eq!(pres_count, 0);
        assert_eq!(price_count, 0);

        let leftover_imgs = if paths.product_images_dir.is_dir() {
            std::fs::read_dir(&paths.product_images_dir).unwrap().count()
        } else {
            0
        };
        assert_eq!(leftover_imgs, 0);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn kg_product_computes_exact_total_from_grams_and_cost_per_kg() {
        let db = Db::open_in_memory().unwrap();
        let mut conn = db.0.lock().unwrap();
        let (root, paths) = test_paths("kg_total");

        let sup = create_supplier_svc(
            &conn,
            CreateSupplierInput {
                name: "Prov".to_string(),
                phone: None,
                notes: None,
            },
        )
        .unwrap();
        let kg = units::find_unit_by_code_svc(&conn, "KG").unwrap();

        let draft = open_draft_svc(&conn, &paths).unwrap();
        update_draft_header_svc(
            &conn,
            &paths,
            &draft.id,
            UpdateDraftHeaderInput {
                supplier_id: Some(sup.id),
                document_number: None,
                purchase_date: draft.purchase_date.clone(),
                notes: None,
                default_iva_bps: None,
            },
        )
        .unwrap();

        // 2500 grams (2.5 kg) at 400_000 cents/kg -> 1_000_000 cents
        add_draft_item_svc(
            &conn,
            &paths,
            &draft.id,
            AddDraftItemInput {
                barcode: "779888999".to_string(),
                product_id: None,
                presentation_id: None,
                new_product: Some(NewProductInput {
                    name: "Queso".to_string(),
                    brand: None,
                    unit_id: kg.id,
                    is_perishable: false,
                    image_source_path: None,
                    unit_barcode_is_null: false,
                    barcode: None,
                    presentations: vec![NewProductPresentationInput {
                        id: None,
                        name: "Kilogramo".to_string(),
                        units_per_pack: 1,
                        barcode: None,
                        is_base: true,
                        sale_price_cents: 600_000,
                    }],
                }),
                new_presentation: None,
                pack_count: 2500,
                pack_cost_cents: 400_000,
                expiry_date: None,
                cost_input_mode: None,
                cost_input_cents: None,
                discount_bps: None,
                iva_bps: None,
            },
        )
        .unwrap();

        let res = confirm_purchase_svc(&mut conn, &paths, &draft.id, None).unwrap();
        assert_eq!(res.total_cents, 1_000_000);

        let lookup =
            lookup_barcode_svc(&conn, &CatalogDb::unavailable(), &paths, "00779888999").unwrap();
        match lookup {
            LookupBarcodeResult::Existing { stock_quantity, .. } => {
                assert_eq!(stock_quantity, 2500);
            }
            _ => panic!("expected Existing"),
        }

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn confirm_without_document_number_saves_null() {
        let db = Db::open_in_memory().unwrap();
        let mut conn = db.0.lock().unwrap();
        let (root, paths) = test_paths("no_doc_num");

        let sup = create_supplier_svc(
            &conn,
            CreateSupplierInput {
                name: "Prov Sin Comprobante".to_string(),
                phone: None,
                notes: None,
            },
        )
        .unwrap();
        let unit = units::find_unit_by_code_svc(&conn, "UNIT").unwrap();

        let draft = open_draft_svc(&conn, &paths).unwrap();
        update_draft_header_svc(
            &conn,
            &paths,
            &draft.id,
            UpdateDraftHeaderInput {
                supplier_id: Some(sup.id),
                document_number: None,
                purchase_date: draft.purchase_date.clone(),
                notes: None,
                default_iva_bps: None,
            },
        )
        .unwrap();

        add_draft_item_svc(
            &conn,
            &paths,
            &draft.id,
            AddDraftItemInput {
                barcode: "779700100".to_string(),
                product_id: None,
                presentation_id: None,
                new_product: Some(NewProductInput {
                    name: "Fideos".to_string(),
                    brand: None,
                    unit_id: unit.id,
                    is_perishable: false,
                    image_source_path: None,
                    unit_barcode_is_null: false,
                    barcode: None,
                    presentations: vec![base_pres_input(None, 120_000)],
                }),
                new_presentation: None,
                pack_count: 2,
                pack_cost_cents: 80_000,
                expiry_date: None,
                cost_input_mode: None,
                cost_input_cents: None,
                discount_bps: None,
                iva_bps: None,
            },
        )
        .unwrap();

        let res = confirm_purchase_svc(&mut conn, &paths, &draft.id, Some("   ")).unwrap();
        let stored_doc: Option<String> = conn
            .query_row(
                "SELECT document_number FROM purchase WHERE id = ?1",
                [&res.purchase_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(stored_doc, None);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn purchase_find_duplicates_matches_case_and_whitespace_insensitively() {
        let db = Db::open_in_memory().unwrap();
        let mut conn = db.0.lock().unwrap();
        let (root, paths) = test_paths("dup_same_sup");

        let sup = create_supplier_svc(
            &conn,
            CreateSupplierInput {
                name: "Prov Dups".to_string(),
                phone: None,
                notes: None,
            },
        )
        .unwrap();
        let unit = units::find_unit_by_code_svc(&conn, "UNIT").unwrap();

        let draft = open_draft_svc(&conn, &paths).unwrap();
        update_draft_header_svc(
            &conn,
            &paths,
            &draft.id,
            UpdateDraftHeaderInput {
                supplier_id: Some(sup.id.clone()),
                document_number: None,
                purchase_date: draft.purchase_date.clone(),
                notes: None,
                default_iva_bps: None,
            },
        )
        .unwrap();

        add_draft_item_svc(
            &conn,
            &paths,
            &draft.id,
            AddDraftItemInput {
                barcode: "779800100".to_string(),
                product_id: None,
                presentation_id: None,
                new_product: Some(NewProductInput {
                    name: "Arroz".to_string(),
                    brand: None,
                    unit_id: unit.id,
                    is_perishable: false,
                    image_source_path: None,
                    unit_barcode_is_null: false,
                    barcode: None,
                    presentations: vec![base_pres_input(None, 150_000)],
                }),
                new_presentation: None,
                pack_count: 3,
                pack_cost_cents: 100_000,
                expiry_date: None,
                cost_input_mode: None,
                cost_input_cents: None,
                discount_bps: None,
                iva_bps: None,
            },
        )
        .unwrap();

        let res =
            confirm_purchase_svc(&mut conn, &paths, &draft.id, Some("  R   0001-00004521 "))
                .unwrap();

        let dups = find_duplicate_purchases_svc(&conn, &sup.id, "r 0001-00004521").unwrap();
        assert_eq!(dups.len(), 1);
        assert_eq!(dups[0].id, res.purchase_id);
        assert_eq!(dups[0].total_cents, 300_000);
        assert_eq!(dups[0].document_number, "R   0001-00004521");

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn purchase_find_duplicates_ignores_other_suppliers() {
        let db = Db::open_in_memory().unwrap();
        let mut conn = db.0.lock().unwrap();
        let (root, paths) = test_paths("dup_other_sup");

        let sup_a = create_supplier_svc(
            &conn,
            CreateSupplierInput {
                name: "Prov A".to_string(),
                phone: None,
                notes: None,
            },
        )
        .unwrap();
        let sup_b = create_supplier_svc(
            &conn,
            CreateSupplierInput {
                name: "Prov B".to_string(),
                phone: None,
                notes: None,
            },
        )
        .unwrap();
        let unit = units::find_unit_by_code_svc(&conn, "UNIT").unwrap();

        let draft = open_draft_svc(&conn, &paths).unwrap();
        update_draft_header_svc(
            &conn,
            &paths,
            &draft.id,
            UpdateDraftHeaderInput {
                supplier_id: Some(sup_a.id.clone()),
                document_number: None,
                purchase_date: draft.purchase_date.clone(),
                notes: None,
                default_iva_bps: None,
            },
        )
        .unwrap();

        add_draft_item_svc(
            &conn,
            &paths,
            &draft.id,
            AddDraftItemInput {
                barcode: "779900100".to_string(),
                product_id: None,
                presentation_id: None,
                new_product: Some(NewProductInput {
                    name: "Azúcar".to_string(),
                    brand: None,
                    unit_id: unit.id,
                    is_perishable: false,
                    image_source_path: None,
                    unit_barcode_is_null: false,
                    barcode: None,
                    presentations: vec![base_pres_input(None, 110_000)],
                }),
                new_presentation: None,
                pack_count: 1,
                pack_cost_cents: 70_000,
                expiry_date: None,
                cost_input_mode: None,
                cost_input_cents: None,
                discount_bps: None,
                iva_bps: None,
            },
        )
        .unwrap();

        confirm_purchase_svc(&mut conn, &paths, &draft.id, Some("F-0001-999")).unwrap();

        let dups_b = find_duplicate_purchases_svc(&conn, &sup_b.id, "F-0001-999").unwrap();
        assert!(dups_b.is_empty());

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn existing_product_new_presentation_and_rounding_sum_match_exact_receipt_total() {
        let db = Db::open_in_memory().unwrap();
        let mut conn = db.0.lock().unwrap();
        let (root, paths) = test_paths("new_pres_existing_prod");
        let now = db::now_utc_iso(&conn).unwrap();
        let unit = units::find_unit_by_code_svc(&conn, "UNIT").unwrap();

        let sup = create_supplier_svc(
            &conn,
            CreateSupplierInput {
                name: "Prov".to_string(),
                phone: None,
                notes: None,
            },
        )
        .unwrap();

        let prod_id = db::new_id();
        let base_id = db::new_id();
        conn.execute(
            "INSERT INTO product (id, name, barcode, unit_id, is_perishable, min_stock, is_deleted, created_at, updated_at)
             VALUES (?1, 'Jugo', '779111222', ?2, 0, 0, 0, ?3, ?3)",
            (&prod_id, &unit.id, &now),
        )
        .unwrap();
        conn.execute(
            "INSERT INTO product_presentation (id, product_id, name, units_per_pack, barcode, is_base, is_deleted, created_at)
             VALUES (?1, ?2, 'Unidad', 1, NULL, 1, 0, ?3)",
            (&base_id, &prod_id, &now),
        )
        .unwrap();

        let draft = open_draft_svc(&conn, &paths).unwrap();
        update_draft_header_svc(
            &conn,
            &paths,
            &draft.id,
            UpdateDraftHeaderInput {
                supplier_id: Some(sup.id),
                document_number: None,
                purchase_date: draft.purchase_date.clone(),
                notes: None,
                default_iva_bps: None,
            },
        )
        .unwrap();

        // Line 1: 1 x Caja x12 at 100_000 cents (creates new presentation for existing product)
        add_draft_item_svc(
            &conn,
            &paths,
            &draft.id,
            AddDraftItemInput {
                barcode: "1779111222".to_string(),
                product_id: Some(prod_id.clone()),
                presentation_id: None,
                new_product: None,
                new_presentation: Some(NewPresentationInput {
                    id: None,
                    name: "Caja x12".to_string(),
                    units_per_pack: 12,
                    barcode: Some("1779111222".to_string()),
                    sale_price_cents: 150_000,
                    product_barcode: None,
                }),
                pack_count: 1,
                pack_cost_cents: 100_000,
                expiry_date: None,
                cost_input_mode: None,
                cost_input_cents: None,
                discount_bps: None,
                iva_bps: None,
            },
        )
        .unwrap();

        // Line 2: 3 x Unidad at 7_333 cents -> 21_999 cents
        add_draft_item_svc(
            &conn,
            &paths,
            &draft.id,
            AddDraftItemInput {
                barcode: "779111222".to_string(),
                product_id: Some(prod_id.clone()),
                presentation_id: Some(base_id),
                new_product: None,
                new_presentation: None,
                pack_count: 3,
                pack_cost_cents: 7_333,
                expiry_date: None,
                cost_input_mode: None,
                cost_input_cents: None,
                discount_bps: None,
                iva_bps: None,
            },
        )
        .unwrap();

        let res = confirm_purchase_svc(&mut conn, &paths, &draft.id, None).unwrap();
        assert_eq!(res.total_cents, 121_999);

        let sum_lines: i64 = conn
            .query_row(
                "SELECT SUM(line_total_cents) FROM purchase_item WHERE purchase_id = ?1",
                [&res.purchase_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(sum_lines, res.total_cents);

        // Lookup by the newly added box barcode now finds it directly!
        match lookup_barcode_svc(&conn, &CatalogDb::unavailable(), &paths, "1779111222").unwrap() {
            LookupBarcodeResult::Existing {
                matched_presentation_id,
                presentations,
                stock_quantity,
                ..
            } => {
                assert!(matched_presentation_id.is_some());
                assert_eq!(presentations.len(), 2);
                assert_eq!(stock_quantity, 15);
            }
            _ => panic!("expected Existing"),
        }

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn new_product_created_from_box_barcode_leaves_product_barcode_null_and_relookup_returns_box() {
        let db = Db::open_in_memory().unwrap();
        let mut conn = db.0.lock().unwrap();
        let (root, paths) = test_paths("bombon_box_origin");

        let sup = crate::suppliers::list_suppliers_svc(&conn)
            .unwrap()
            .into_iter()
            .next()
            .unwrap();
        let unit = units::find_unit_by_code_svc(&conn, "UNIT").unwrap();

        let base_id = db::new_id();
        let box_id = db::new_id();

        let draft = open_draft_svc(&conn, &paths).unwrap();
        update_draft_header_svc(
            &conn,
            &paths,
            &draft.id,
            UpdateDraftHeaderInput {
                supplier_id: Some(sup.id.clone()),
                document_number: None,
                purchase_date: Some(today_plus(&conn, 0)),
                notes: None,
                default_iva_bps: None,
            },
        )
        .unwrap();

        add_draft_item_svc(
            &conn,
            &paths,
            &draft.id,
            AddDraftItemInput {
                barcode: "7799990024001".to_string(),
                product_id: None,
                presentation_id: Some(box_id.clone()),
                new_product: Some(NewProductInput {
                    name: "Bombón".to_string(),
                    brand: None,
                    unit_id: unit.id,
                    is_perishable: false,
                    image_source_path: None,
                    unit_barcode_is_null: true,
                    barcode: None,
                    presentations: vec![
                        NewProductPresentationInput {
                            id: Some(base_id.clone()),
                            name: "Unidad".to_string(),
                            units_per_pack: 1,
                            barcode: None,
                            is_base: true,
                            sale_price_cents: 50_000,
                        },
                        NewProductPresentationInput {
                            id: Some(box_id.clone()),
                            name: "Caja x24".to_string(),
                            units_per_pack: 24,
                            barcode: Some("7799990024001".to_string()),
                            is_base: false,
                            sale_price_cents: 1_000_000,
                        },
                    ],
                }),
                new_presentation: None,
                pack_count: 5,
                pack_cost_cents: 600_000,
                expiry_date: None,
                cost_input_mode: None,
                cost_input_cents: None,
                discount_bps: None,
                iva_bps: None,
            },
        )
        .unwrap();

        confirm_purchase_svc(&mut conn, &paths, &draft.id, None).unwrap();

        let (prod_id, prod_barcode): (String, Option<String>) = conn
            .query_row(
                "SELECT id, barcode FROM product WHERE name = 'Bombón'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert!(prod_barcode.is_none());

        let box_barcode_db: Option<String> = conn
            .query_row(
                "SELECT barcode FROM product_presentation WHERE id = ?1",
                [&box_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(box_barcode_db.as_deref(), Some("7799990024001"));

        let stock: i64 = conn
            .query_row(
                "SELECT quantity FROM v_stock WHERE product_id = ?1",
                [&prod_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(stock, 120);

        // Scanning the box barcode again identifies the box presentation directly
        match lookup_barcode_svc(&conn, &CatalogDb::unavailable(), &paths, "7799990024001")
            .unwrap()
        {
            LookupBarcodeResult::Existing {
                product_id,
                matched_presentation_id,
                presentations,
                stock_quantity,
                ..
            } => {
                assert_eq!(product_id, prod_id);
                assert_eq!(matched_presentation_id.as_deref(), Some(box_id.as_str()));
                assert_eq!(presentations.len(), 2);
                assert_eq!(stock_quantity, 120);
            }
            _ => panic!("expected Existing product matched by box barcode"),
        }

        // Second purchase buying 3 loose units via the base presentation selector
        let draft2 = open_draft_svc(&conn, &paths).unwrap();
        update_draft_header_svc(
            &conn,
            &paths,
            &draft2.id,
            UpdateDraftHeaderInput {
                supplier_id: Some(sup.id),
                document_number: None,
                purchase_date: Some(today_plus(&conn, 0)),
                notes: None,
                default_iva_bps: None,
            },
        )
        .unwrap();
        add_draft_item_svc(
            &conn,
            &paths,
            &draft2.id,
            AddDraftItemInput {
                barcode: "7799990024001".to_string(),
                product_id: Some(prod_id.clone()),
                presentation_id: Some(base_id),
                new_product: None,
                new_presentation: None,
                pack_count: 3,
                pack_cost_cents: 25_000,
                expiry_date: None,
                cost_input_mode: None,
                cost_input_cents: None,
                discount_bps: None,
                iva_bps: None,
            },
        )
        .unwrap();
        confirm_purchase_svc(&mut conn, &paths, &draft2.id, None).unwrap();

        let stock_after: i64 = conn
            .query_row(
                "SELECT quantity FROM v_stock WHERE product_id = ?1",
                [&prod_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(stock_after, 123);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn new_product_scanning_box_with_optional_unit_barcode_saves_both_and_identifies_each_presentation() {
        let db = Db::open_in_memory().unwrap();
        let mut conn = db.0.lock().unwrap();
        let (root, paths) = test_paths("box_and_opt_unit");
        let sup = create_supplier_svc(
            &conn,
            CreateSupplierInput {
                name: "Distribuidora Bombones".to_string(),
                phone: None,
                notes: None,
            },
        )
        .unwrap();
        let unit = units::find_unit_by_code_svc(&conn, "UNIT").unwrap();

        let draft = open_draft_svc(&conn, &paths).unwrap();
        update_draft_header_svc(
            &conn,
            &paths,
            &draft.id,
            UpdateDraftHeaderInput {
                supplier_id: Some(sup.id),
                document_number: Some("C-10".to_string()),
                purchase_date: Some(today_plus(&conn, 0)),
                notes: None,
                default_iva_bps: None,
            },
        )
        .unwrap();

        let base_id = db::new_id();
        let box_id = db::new_id();
        add_draft_item_svc(
            &conn,
            &paths,
            &draft.id,
            AddDraftItemInput {
                barcode: "7799000012001".to_string(),
                product_id: None,
                presentation_id: Some(box_id.clone()),
                new_product: Some(NewProductInput {
                    name: "Chocolatín".to_string(),
                    brand: None,
                    barcode: Some("7799000012999".to_string()),
                    unit_id: unit.id,
                    is_perishable: false,
                    image_source_path: None,
                    unit_barcode_is_null: true,
                    presentations: vec![
                        NewProductPresentationInput {
                            id: Some(base_id.clone()),
                            name: "Unidad".to_string(),
                            units_per_pack: 1,
                            barcode: None,
                            is_base: true,
                            sale_price_cents: 80_000,
                        },
                        NewProductPresentationInput {
                            id: Some(box_id.clone()),
                            name: "Caja x12".to_string(),
                            units_per_pack: 12,
                            barcode: Some("7799000012001".to_string()),
                            is_base: false,
                            sale_price_cents: 850_000,
                        },
                    ],
                }),
                new_presentation: None,
                pack_count: 3,
                pack_cost_cents: 600_000,
                expiry_date: None,
                cost_input_mode: None,
                cost_input_cents: None,
                discount_bps: None,
                iva_bps: None,
            },
        )
        .unwrap();

        confirm_purchase_svc(&mut conn, &paths, &draft.id, None).unwrap();

        let prod_bc: Option<String> = conn
            .query_row(
                "SELECT barcode FROM product WHERE name = 'Chocolatín'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(prod_bc.as_deref(), Some("7799000012999"));

        match lookup_barcode_svc(&conn, &CatalogDb::unavailable(), &paths, "7799000012001").unwrap() {
            LookupBarcodeResult::Existing {
                matched_presentation_id,
                ..
            } => assert_eq!(matched_presentation_id.as_deref(), Some(box_id.as_str())),
            _ => panic!("expected Existing matched to box"),
        }

        match lookup_barcode_svc(&conn, &CatalogDb::unavailable(), &paths, "007799000012999").unwrap() {
            LookupBarcodeResult::Existing {
                matched_presentation_id,
                ..
            } => assert_eq!(matched_presentation_id.as_deref(), Some(base_id.as_str())),
            _ => panic!("expected Existing matched to base unit"),
        }

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn new_product_scanning_unit_with_optional_box_barcode_saves_both_and_empty_optional_succeeds() {
        let db = Db::open_in_memory().unwrap();
        let mut conn = db.0.lock().unwrap();
        let (root, paths) = test_paths("unit_and_opt_box");
        let sup = create_supplier_svc(
            &conn,
            CreateSupplierInput {
                name: "Distribuidora Alfa".to_string(),
                phone: None,
                notes: None,
            },
        )
        .unwrap();
        let unit = units::find_unit_by_code_svc(&conn, "UNIT").unwrap();

        let draft = open_draft_svc(&conn, &paths).unwrap();
        update_draft_header_svc(
            &conn,
            &paths,
            &draft.id,
            UpdateDraftHeaderInput {
                supplier_id: Some(sup.id),
                document_number: None,
                purchase_date: Some(today_plus(&conn, 0)),
                notes: None,
                default_iva_bps: None,
            },
        )
        .unwrap();

        let p1_base = db::new_id();
        let p1_box = db::new_id();
        add_draft_item_svc(
            &conn,
            &paths,
            &draft.id,
            AddDraftItemInput {
                barcode: "7798001110001".to_string(),
                product_id: None,
                presentation_id: Some(p1_base.clone()),
                new_product: Some(NewProductInput {
                    name: "Turrón Con Caja".to_string(),
                    brand: None,
                    barcode: None,
                    unit_id: unit.id.clone(),
                    is_perishable: false,
                    image_source_path: None,
                    unit_barcode_is_null: false,
                    presentations: vec![
                        NewProductPresentationInput {
                            id: Some(p1_base.clone()),
                            name: "Unidad".to_string(),
                            units_per_pack: 1,
                            barcode: None,
                            is_base: true,
                            sale_price_cents: 40_000,
                        },
                        NewProductPresentationInput {
                            id: Some(p1_box.clone()),
                            name: "Caja x20".to_string(),
                            units_per_pack: 20,
                            barcode: Some("7798001110012".to_string()),
                            is_base: false,
                            sale_price_cents: 720_000,
                        },
                    ],
                }),
                new_presentation: None,
                pack_count: 5,
                pack_cost_cents: 25_000,
                expiry_date: None,
                cost_input_mode: None,
                cost_input_cents: None,
                discount_bps: None,
                iva_bps: None,
            },
        )
        .unwrap();

        // Product 2: optional box barcode left as whitespace -> treated as NULL cleanly
        let p2_base = db::new_id();
        let p2_box = db::new_id();
        add_draft_item_svc(
            &conn,
            &paths,
            &draft.id,
            AddDraftItemInput {
                barcode: "7798002220001".to_string(),
                product_id: None,
                presentation_id: Some(p2_base.clone()),
                new_product: Some(NewProductInput {
                    name: "Chicle Caja Sin Código".to_string(),
                    brand: None,
                    barcode: None,
                    unit_id: unit.id,
                    is_perishable: false,
                    image_source_path: None,
                    unit_barcode_is_null: false,
                    presentations: vec![
                        NewProductPresentationInput {
                            id: Some(p2_base),
                            name: "Unidad".to_string(),
                            units_per_pack: 1,
                            barcode: None,
                            is_base: true,
                            sale_price_cents: 10_000,
                        },
                        NewProductPresentationInput {
                            id: Some(p2_box.clone()),
                            name: "Display x30".to_string(),
                            units_per_pack: 30,
                            barcode: Some("   ".to_string()),
                            is_base: false,
                            sale_price_cents: 270_000,
                        },
                    ],
                }),
                new_presentation: None,
                pack_count: 10,
                pack_cost_cents: 6_000,
                expiry_date: None,
                cost_input_mode: None,
                cost_input_cents: None,
                discount_bps: None,
                iva_bps: None,
            },
        )
        .unwrap();

        confirm_purchase_svc(&mut conn, &paths, &draft.id, None).unwrap();

        let saved_box_bc: Option<String> = conn
            .query_row(
                "SELECT barcode FROM product_presentation WHERE id = ?1",
                [&p1_box],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(saved_box_bc.as_deref(), Some("7798001110012"));

        let saved_empty_bc: Option<String> = conn
            .query_row(
                "SELECT barcode FROM product_presentation WHERE id = ?1",
                [&p2_box],
                |r| r.get(0),
            )
            .unwrap();
        assert!(saved_empty_bc.is_none());

        match lookup_barcode_svc(&conn, &CatalogDb::unavailable(), &paths, "7798001110012").unwrap() {
            LookupBarcodeResult::Existing {
                matched_presentation_id,
                ..
            } => assert_eq!(matched_presentation_id.as_deref(), Some(p1_box.as_str())),
            _ => panic!("expected box presentation from optional box barcode"),
        }
        match lookup_barcode_svc(&conn, &CatalogDb::unavailable(), &paths, "7798001110001").unwrap() {
            LookupBarcodeResult::Existing {
                matched_presentation_id,
                ..
            } => assert_eq!(matched_presentation_id.as_deref(), Some(p1_base.as_str())),
            _ => panic!("expected base presentation from unit barcode"),
        }

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn optional_barcodes_reject_duplicates_across_scanned_existing_and_same_draft_and_recheck_at_confirm() {
        let db = Db::open_in_memory().unwrap();
        let mut conn = db.0.lock().unwrap();
        let (root, paths) = test_paths("opt_dup_bc");
        let sup = create_supplier_svc(
            &conn,
            CreateSupplierInput {
                name: "Distribuidora Dup".to_string(),
                phone: None,
                notes: None,
            },
        )
        .unwrap();
        let unit = units::find_unit_by_code_svc(&conn, "UNIT").unwrap();

        // Seed existing product + coded box in DB
        let ex_d = open_draft_svc(&conn, &paths).unwrap();
        update_draft_header_svc(
            &conn,
            &paths,
            &ex_d.id,
            UpdateDraftHeaderInput {
                supplier_id: Some(sup.id.clone()),
                document_number: None,
                purchase_date: Some(today_plus(&conn, 0)),
                notes: None,
                default_iva_bps: None,
            },
        )
        .unwrap();
        let ex_box = db::new_id();
        add_draft_item_svc(
            &conn,
            &paths,
            &ex_d.id,
            AddDraftItemInput {
                barcode: "779111000001".to_string(),
                product_id: None,
                presentation_id: None,
                new_product: Some(NewProductInput {
                    name: "Existente DB".to_string(),
                    brand: None,
                    barcode: None,
                    unit_id: unit.id.clone(),
                    is_perishable: false,
                    image_source_path: None,
                    unit_barcode_is_null: false,
                    presentations: vec![
                        base_pres_input(None, 50_000),
                        NewProductPresentationInput {
                            id: Some(ex_box),
                            name: "Caja x6".to_string(),
                            units_per_pack: 6,
                            barcode: Some("779111000006".to_string()),
                            is_base: false,
                            sale_price_cents: 280_000,
                        },
                    ],
                }),
                new_presentation: None,
                pack_count: 1,
                pack_cost_cents: 30_000,
                expiry_date: None,
                cost_input_mode: None,
                cost_input_cents: None,
                discount_bps: None,
                iva_bps: None,
            },
        )
        .unwrap();
        confirm_purchase_svc(&mut conn, &paths, &ex_d.id, None).unwrap();

        let d = open_draft_svc(&conn, &paths).unwrap();
        update_draft_header_svc(
            &conn,
            &paths,
            &d.id,
            UpdateDraftHeaderInput {
                supplier_id: Some(sup.id),
                document_number: None,
                purchase_date: Some(today_plus(&conn, 0)),
                notes: None,
                default_iva_bps: None,
            },
        )
        .unwrap();

        // 1. Optional unit barcode equal to scanned box barcode (different leading zeros) -> BARCODE_DUPLICATE
        let box_dup_id = db::new_id();
        let err_self = add_draft_item_svc(
            &conn,
            &paths,
            &d.id,
            AddDraftItemInput {
                barcode: "779222000001".to_string(),
                product_id: None,
                presentation_id: Some(box_dup_id.clone()),
                new_product: Some(NewProductInput {
                    name: "Self Dup".to_string(),
                    brand: None,
                    barcode: Some("00779222000001".to_string()),
                    unit_id: unit.id.clone(),
                    is_perishable: false,
                    image_source_path: None,
                    unit_barcode_is_null: true,
                    presentations: vec![
                        base_pres_input(None, 50_000),
                        NewProductPresentationInput {
                            id: Some(box_dup_id),
                            name: "Caja x10".to_string(),
                            units_per_pack: 10,
                            barcode: Some("779222000001".to_string()),
                            is_base: false,
                            sale_price_cents: 450_000,
                        },
                    ],
                }),
                new_presentation: None,
                pack_count: 1,
                pack_cost_cents: 300_000,
                expiry_date: None,
                cost_input_mode: None,
                cost_input_cents: None,
                discount_bps: None,
                iva_bps: None,
            },
        )
        .unwrap_err();
        assert_eq!(err_self.code, "BARCODE_DUPLICATE");

        // 2. Optional unit barcode equal to existing presentation in DB -> BARCODE_DUPLICATE
        let box_db_id = db::new_id();
        let err_db = add_draft_item_svc(
            &conn,
            &paths,
            &d.id,
            AddDraftItemInput {
                barcode: "779333000001".to_string(),
                product_id: None,
                presentation_id: Some(box_db_id.clone()),
                new_product: Some(NewProductInput {
                    name: "Dup DB Pres".to_string(),
                    brand: None,
                    barcode: Some("00779111000006".to_string()),
                    unit_id: unit.id.clone(),
                    is_perishable: false,
                    image_source_path: None,
                    unit_barcode_is_null: true,
                    presentations: vec![
                        base_pres_input(None, 50_000),
                        NewProductPresentationInput {
                            id: Some(box_db_id),
                            name: "Caja x10".to_string(),
                            units_per_pack: 10,
                            barcode: Some("779333000001".to_string()),
                            is_base: false,
                            sale_price_cents: 450_000,
                        },
                    ],
                }),
                new_presentation: None,
                pack_count: 1,
                pack_cost_cents: 300_000,
                expiry_date: None,
                cost_input_mode: None,
                cost_input_cents: None,
                discount_bps: None,
                iva_bps: None,
            },
        )
        .unwrap_err();
        assert_eq!(err_db.code, "BARCODE_DUPLICATE");

        // 3. Add a valid box-scanned new product with optional unit barcode "779444000099"
        let p1_box = db::new_id();
        add_draft_item_svc(
            &conn,
            &paths,
            &d.id,
            AddDraftItemInput {
                barcode: "779444000001".to_string(),
                product_id: None,
                presentation_id: Some(p1_box.clone()),
                new_product: Some(NewProductInput {
                    name: "Primero En Borrador".to_string(),
                    brand: None,
                    barcode: Some("779444000099".to_string()),
                    unit_id: unit.id.clone(),
                    is_perishable: false,
                    image_source_path: None,
                    unit_barcode_is_null: true,
                    presentations: vec![
                        base_pres_input(None, 50_000),
                        NewProductPresentationInput {
                            id: Some(p1_box),
                            name: "Caja x10".to_string(),
                            units_per_pack: 10,
                            barcode: Some("779444000001".to_string()),
                            is_base: false,
                            sale_price_cents: 450_000,
                        },
                    ],
                }),
                new_presentation: None,
                pack_count: 1,
                pack_cost_cents: 300_000,
                expiry_date: None,
                cost_input_mode: None,
                cost_input_cents: None,
                discount_bps: None,
                iva_bps: None,
            },
        )
        .unwrap();

        // 4. Another new product in same draft using optional box barcode "00779444000099" -> BARCODE_DUPLICATE at add!
        let p2_box = db::new_id();
        let err_draft = add_draft_item_svc(
            &conn,
            &paths,
            &d.id,
            AddDraftItemInput {
                barcode: "779555000001".to_string(),
                product_id: None,
                presentation_id: None,
                new_product: Some(NewProductInput {
                    name: "Segundo Con Dup".to_string(),
                    brand: None,
                    barcode: None,
                    unit_id: unit.id.clone(),
                    is_perishable: false,
                    image_source_path: None,
                    unit_barcode_is_null: false,
                    presentations: vec![
                        base_pres_input(None, 50_000),
                        NewProductPresentationInput {
                            id: Some(p2_box.clone()),
                            name: "Caja x8".to_string(),
                            units_per_pack: 8,
                            barcode: Some("00779444000099".to_string()),
                            is_base: false,
                            sale_price_cents: 360_000,
                        },
                    ],
                }),
                new_presentation: None,
                pack_count: 1,
                pack_cost_cents: 25_000,
                expiry_date: None,
                cost_input_mode: None,
                cost_input_cents: None,
                discount_bps: None,
                iva_bps: None,
            },
        )
        .unwrap_err();
        assert_eq!(err_draft.code, "BARCODE_DUPLICATE");

        // 5. Inject duplicate directly into draft_purchase_item to verify confirm_purchase_svc ALSO catches & rolls back
        let p2_base = db::new_id();
        let conflict_np_json = serde_json::to_string(&NewProductInput {
            name: "Inyectado Conflictivo".to_string(),
            brand: None,
            barcode: None,
            unit_id: unit.id,
            is_perishable: false,
            image_source_path: None,
            unit_barcode_is_null: false,
            presentations: vec![
                base_pres_input(Some(p2_base.clone()), 40_000),
                NewProductPresentationInput {
                    id: Some(p2_box),
                    name: "Caja x8".to_string(),
                    units_per_pack: 8,
                    barcode: Some("00779444000099".to_string()),
                    is_base: false,
                    sale_price_cents: 300_000,
                },
            ],
        })
        .unwrap();
        let now = db::now_utc_iso(&conn).unwrap();
        conn.execute(
            "INSERT INTO draft_purchase_item (
                id, draft_id, barcode, product_id, presentation_id, new_product_json,
                new_presentation_json, pack_count, pack_cost_cents,
                expiry_date, created_at
             ) VALUES (?1, ?2, '779555000001', NULL, ?3, ?4, NULL, 1, 20000, NULL, ?5)",
            (db::new_id(), &d.id, &p2_base, &conflict_np_json, &now),
        )
        .unwrap();

        let prod_count_before: i64 = conn
            .query_row("SELECT COUNT(*) FROM product", [], |r| r.get(0))
            .unwrap();
        let err_confirm = confirm_purchase_svc(&mut conn, &paths, &d.id, None).unwrap_err();
        assert_eq!(err_confirm.code, "BARCODE_DUPLICATE");
        let prod_count_after: i64 = conn
            .query_row("SELECT COUNT(*) FROM product", [], |r| r.get(0))
            .unwrap();
        assert_eq!(prod_count_after, prod_count_before);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn test_confirm_box_with_new_product_creates_product_unit_box_and_two_prices() {
        let db = Db::open_in_memory().unwrap();
        let mut conn = db.0.lock().unwrap();
        let (root, paths) = test_paths("confirm_box_new_product_prices");
        let sup = create_supplier_svc(
            &conn,
            CreateSupplierInput {
                name: "Mayorista Norte".to_string(),
                phone: None,
                notes: None,
            },
        )
        .unwrap();
        let unit = units::find_unit_by_code_svc(&conn, "UNIT").unwrap();

        let draft = open_draft_svc(&conn, &paths).unwrap();
        update_draft_header_svc(
            &conn,
            &paths,
            &draft.id,
            UpdateDraftHeaderInput {
                supplier_id: Some(sup.id),
                document_number: Some("B-100".to_string()),
                purchase_date: Some(today_plus(&conn, 0)),
                notes: None,
                default_iva_bps: None,
            },
        )
        .unwrap();

        let base_id = db::new_id();
        let box_id = db::new_id();
        // Scanned box barcode "7798880001010", optional unit barcode omitted (NULL)
        add_draft_item_svc(
            &conn,
            &paths,
            &draft.id,
            AddDraftItemInput {
                barcode: "7798880001010".to_string(),
                product_id: None,
                presentation_id: Some(box_id.clone()),
                new_product: Some(NewProductInput {
                    name: "Turrón Maní".to_string(),
                    brand: Some("Arcor".to_string()),
                    barcode: None,
                    unit_id: unit.id,
                    is_perishable: true,
                    image_source_path: None,
                    unit_barcode_is_null: true,
                    presentations: vec![
                        base_pres_input(Some(base_id.clone()), 500),
                        NewProductPresentationInput {
                            id: Some(box_id.clone()),
                            name: "Caja x 10".to_string(),
                            units_per_pack: 10,
                            barcode: Some("7798880001010".to_string()),
                            is_base: false,
                            sale_price_cents: 3_000,
                        },
                    ],
                }),
                new_presentation: None,
                pack_count: 3,
                pack_cost_cents: 2_000,
                expiry_date: Some(today_plus(&conn, 120)),
                cost_input_mode: None,
                cost_input_cents: None,
                discount_bps: None,
                iva_bps: None,
            },
        )
        .unwrap();

        let res = confirm_purchase_svc(&mut conn, &paths, &draft.id, None).unwrap();
        assert_eq!(res.created_products_count, 1);
        assert_eq!(res.total_cents, 6_000);

        let (prod_id, prod_barcode): (String, Option<String>) = conn
            .query_row(
                "SELECT id, barcode FROM product WHERE name = 'Turrón Maní'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        // Scanned code MUST never be assigned to the unit when "box" was selected
        assert_eq!(prod_barcode, None);

        let presentations = crate::presentations::list_presentations_svc(&conn, &prod_id).unwrap();
        assert_eq!(presentations.len(), 2);
        let base_p = presentations.iter().find(|p| p.is_base).unwrap();
        let box_p = presentations.iter().find(|p| !p.is_base).unwrap();
        assert_eq!(base_p.sale_price_cents, Some(500));
        assert_eq!(base_p.barcode, None);
        assert_eq!(box_p.units_per_pack, 10);
        assert_eq!(box_p.barcode.as_deref(), Some("7798880001010"));
        assert_eq!(box_p.sale_price_cents, Some(3_000));

        let (batch_qty, batch_mcents): (i64, i64) = conn
            .query_row(
                "SELECT quantity, unit_cost_mcents FROM batch WHERE product_id = ?1",
                [&prod_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(batch_qty, 30);
        assert_eq!(batch_mcents, 200_000); // $2.00 per unit = 200_000 mcents

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn test_confirm_box_for_existing_product_without_and_with_unit_barcode() {
        let db = Db::open_in_memory().unwrap();
        let mut conn = db.0.lock().unwrap();
        let (root, paths) = test_paths("confirm_box_existing_unit_bc");
        let sup = create_supplier_svc(
            &conn,
            CreateSupplierInput {
                name: "Mayorista Sur".to_string(),
                phone: None,
                notes: None,
            },
        )
        .unwrap();
        let unit = units::find_unit_by_code_svc(&conn, "UNIT").unwrap();
        let now = db::now_utc_iso(&conn).unwrap();

        // Product A: existing product WITHOUT unit barcode (barcode IS NULL)
        let prod_no_bc = db::new_id();
        let base_no_bc = db::new_id();
        conn.execute(
            "INSERT INTO product (id, name, barcode, unit_id, is_perishable, min_stock, is_deleted, created_at, updated_at)
             VALUES (?1, 'Chupetín Suelto', NULL, ?2, 0, 0, 0, ?3, ?3)",
            (&prod_no_bc, &unit.id, &now),
        )
        .unwrap();
        conn.execute(
            "INSERT INTO product_presentation (id, product_id, name, units_per_pack, barcode, is_base, is_deleted, created_at)
             VALUES (?1, ?2, 'Unidad', 1, NULL, 1, 0, ?3)",
            (&base_no_bc, &prod_no_bc, &now),
        )
        .unwrap();
        conn.execute(
            "INSERT INTO sale_price (id, presentation_id, source, purchase_id, adjustment_id, price_cents, start_date, end_date)
             VALUES (?1, ?2, 'INITIAL', NULL, NULL, 500, ?3, NULL)",
            (db::new_id(), &base_no_bc, &now),
        )
        .unwrap();

        // Product B: existing product WITH unit barcode
        let prod_with_bc = db::new_id();
        let base_with_bc = db::new_id();
        conn.execute(
            "INSERT INTO product (id, name, barcode, unit_id, is_perishable, min_stock, is_deleted, created_at, updated_at)
             VALUES (?1, 'Alfajor Triple', '7791234560001', ?2, 0, 0, 0, ?3, ?3)",
            (&prod_with_bc, &unit.id, &now),
        )
        .unwrap();
        conn.execute(
            "INSERT INTO product_presentation (id, product_id, name, units_per_pack, barcode, is_base, is_deleted, created_at)
             VALUES (?1, ?2, 'Unidad', 1, NULL, 1, 0, ?3)",
            (&base_with_bc, &prod_with_bc, &now),
        )
        .unwrap();
        conn.execute(
            "INSERT INTO sale_price (id, presentation_id, source, purchase_id, adjustment_id, price_cents, start_date, end_date)
             VALUES (?1, ?2, 'INITIAL', NULL, NULL, 1500, ?3, NULL)",
            (db::new_id(), &base_with_bc, &now),
        )
        .unwrap();

        let draft = open_draft_svc(&conn, &paths).unwrap();
        update_draft_header_svc(
            &conn,
            &paths,
            &draft.id,
            UpdateDraftHeaderInput {
                supplier_id: Some(sup.id.clone()),
                document_number: Some("C-200".to_string()),
                purchase_date: Some(today_plus(&conn, 0)),
                notes: None,
                default_iva_bps: None,
            },
        )
        .unwrap();

        // Trying to assign product_barcode to Product B (which already has one) fails at draft add!
        let err_has_bc = add_draft_item_svc(
            &conn,
            &paths,
            &draft.id,
            AddDraftItemInput {
                barcode: "7799991112223".to_string(),
                product_id: Some(prod_with_bc.clone()),
                presentation_id: None,
                new_product: None,
                new_presentation: Some(NewPresentationInput {
                    id: None,
                    name: "Caja x12".to_string(),
                    units_per_pack: 12,
                    barcode: Some("7799991112223".to_string()),
                    sale_price_cents: 15_000,
                    product_barcode: Some("7790000000999".to_string()),
                }),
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
        assert_eq!(err_has_bc.code, "PRODUCT_BARCODE_EXISTS");

        // Trying to assign duplicate product_barcode matching Product B's barcode (without leading zero check) fails!
        let err_dup = add_draft_item_svc(
            &conn,
            &paths,
            &draft.id,
            AddDraftItemInput {
                barcode: "7798881112223".to_string(),
                product_id: Some(prod_no_bc.clone()),
                presentation_id: None,
                new_product: None,
                new_presentation: Some(NewPresentationInput {
                    id: None,
                    name: "Caja x10".to_string(),
                    units_per_pack: 10,
                    barcode: Some("7798881112223".to_string()),
                    sale_price_cents: 4_000,
                    product_barcode: Some("007791234560001".to_string()),
                }),
                pack_count: 1,
                pack_cost_cents: 2_500,
                expiry_date: None,
                cost_input_mode: None,
                cost_input_cents: None,
                discount_bps: None,
                iva_bps: None,
            },
        )
        .unwrap_err();
        assert_eq!(err_dup.code, "BARCODE_DUPLICATE");

        // Valid: Product A gets box "7798881112223" + optional unit barcode "7798881110000"
        add_draft_item_svc(
            &conn,
            &paths,
            &draft.id,
            AddDraftItemInput {
                barcode: "7798881112223".to_string(),
                product_id: Some(prod_no_bc.clone()),
                presentation_id: None,
                new_product: None,
                new_presentation: Some(NewPresentationInput {
                    id: None,
                    name: "Caja x10".to_string(),
                    units_per_pack: 10,
                    barcode: Some("7798881112223".to_string()),
                    sale_price_cents: 3_000,
                    product_barcode: Some("7798881110000".to_string()),
                }),
                pack_count: 2,
                pack_cost_cents: 2_000,
                expiry_date: None,
                cost_input_mode: None,
                cost_input_cents: None,
                discount_bps: None,
                iva_bps: None,
            },
        )
        .unwrap();

        // Valid: Product B gets box "7799991112223" with product_barcode: None
        add_draft_item_svc(
            &conn,
            &paths,
            &draft.id,
            AddDraftItemInput {
                barcode: "7799991112223".to_string(),
                product_id: Some(prod_with_bc.clone()),
                presentation_id: None,
                new_product: None,
                new_presentation: Some(NewPresentationInput {
                    id: None,
                    name: "Caja x12".to_string(),
                    units_per_pack: 12,
                    barcode: Some("7799991112223".to_string()),
                    sale_price_cents: 15_000,
                    product_barcode: None,
                }),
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

        confirm_purchase_svc(&mut conn, &paths, &draft.id, None).unwrap();

        let prod_a_bc: Option<String> = conn
            .query_row(
                "SELECT barcode FROM product WHERE id = ?1",
                [&prod_no_bc],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(prod_a_bc.as_deref(), Some("7798881110000"));

        let prod_b_bc: Option<String> = conn
            .query_row(
                "SELECT barcode FROM product WHERE id = ?1",
                [&prod_with_bc],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(prod_b_bc.as_deref(), Some("7791234560001"));

        // Second check: confirm_purchase_svc ALSO fails and rolls back if product_barcode is injected for Product B
        let draft2 = open_draft_svc(&conn, &paths).unwrap();
        update_draft_header_svc(
            &conn,
            &paths,
            &draft2.id,
            UpdateDraftHeaderInput {
                supplier_id: Some(sup.id),
                document_number: None,
                purchase_date: Some(today_plus(&conn, 0)),
                notes: None,
                default_iva_bps: None,
            },
        )
        .unwrap();
        let injected_json = serde_json::to_string(&NewPresentationInput {
            id: Some(db::new_id()),
            name: "Caja x6".to_string(),
            units_per_pack: 6,
            barcode: Some("7799991116666".to_string()),
            sale_price_cents: 8_000,
            product_barcode: Some("7790000000555".to_string()),
        })
        .unwrap();
        conn.execute(
            "INSERT INTO draft_purchase_item (
                id, draft_id, barcode, product_id, presentation_id, new_product_json,
                new_presentation_json, pack_count, pack_cost_cents,
                expiry_date, created_at
             ) VALUES (?1, ?2, '7799991116666', ?3, NULL, NULL, ?4, 1, 5000, NULL, ?5)",
            (db::new_id(), &draft2.id, &prod_with_bc, &injected_json, &now),
        )
        .unwrap();
        let err_confirm = confirm_purchase_svc(&mut conn, &paths, &draft2.id, None).unwrap_err();
        assert_eq!(err_confirm.code, "PRODUCT_BARCODE_EXISTS");

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn test_confirm_existing_product_new_codeless_box_with_scanned_unit_barcode() {
        let db = Db::open_in_memory().unwrap();
        let mut conn = db.0.lock().unwrap();
        let (root, paths) = test_paths("confirm_codeless_box_scanned_unit_bc");
        let sup = create_supplier_svc(
            &conn,
            CreateSupplierInput {
                name: "Mayorista Norte".to_string(),
                phone: None,
                notes: None,
            },
        )
        .unwrap();
        let unit = units::find_unit_by_code_svc(&conn, "UNIT").unwrap();
        let now = db::now_utc_iso(&conn).unwrap();

        // Seed existing product with NULL product.barcode and 1 coded box presentation
        let prod_id = db::new_id();
        let base_pres_id = db::new_id();
        let coded_box_id = db::new_id();
        conn.execute(
            "INSERT INTO product (id, name, barcode, unit_id, is_perishable, min_stock, is_deleted, created_at, updated_at)
             VALUES (?1, 'Bombón Surtido', NULL, ?2, 0, 0, 0, ?3, ?3)",
            (&prod_id, &unit.id, &now),
        )
        .unwrap();
        conn.execute(
            "INSERT INTO product_presentation (id, product_id, name, units_per_pack, barcode, is_base, is_deleted, created_at)
             VALUES (?1, ?2, 'Unidad', 1, NULL, 1, 0, ?3)",
            (&base_pres_id, &prod_id, &now),
        )
        .unwrap();
        conn.execute(
            "INSERT INTO sale_price (id, presentation_id, source, purchase_id, adjustment_id, price_cents, start_date, end_date)
             VALUES (?1, ?2, 'INITIAL', NULL, NULL, 200_000, ?3, NULL)",
            (db::new_id(), &base_pres_id, &now),
        )
        .unwrap();
        conn.execute(
            "INSERT INTO product_presentation (id, product_id, name, units_per_pack, barcode, is_base, is_deleted, created_at)
             VALUES (?1, ?2, 'Caja x 24', 24, '7791112223334', 0, 0, ?3)",
            (&coded_box_id, &prod_id, &now),
        )
        .unwrap();
        conn.execute(
            "INSERT INTO sale_price (id, presentation_id, source, purchase_id, adjustment_id, price_cents, start_date, end_date)
             VALUES (?1, ?2, 'INITIAL', NULL, NULL, 4_000_000, ?3, NULL)",
            (db::new_id(), &coded_box_id, &now),
        )
        .unwrap();

        let draft = open_draft_svc(&conn, &paths).unwrap();
        update_draft_header_svc(
            &conn,
            &paths,
            &draft.id,
            UpdateDraftHeaderInput {
                supplier_id: Some(sup.id),
                document_number: Some("C-300".to_string()),
                purchase_date: Some(today_plus(&conn, 0)),
                notes: None,
                default_iva_bps: None,
            },
        )
        .unwrap();

        let codeless_box_id = db::new_id();
        add_draft_item_svc(
            &conn,
            &paths,
            &draft.id,
            AddDraftItemInput {
                barcode: "7799887766554".to_string(),
                product_id: Some(prod_id.clone()),
                presentation_id: None,
                new_product: None,
                new_presentation: Some(NewPresentationInput {
                    id: Some(codeless_box_id.clone()),
                    name: "Caja x 12".to_string(),
                    units_per_pack: 12,
                    barcode: None,
                    sale_price_cents: 2_100_000,
                    product_barcode: Some("7799887766554".to_string()),
                }),
                pack_count: 2,
                pack_cost_cents: 1_500_000,
                expiry_date: None,
                cost_input_mode: None,
                cost_input_cents: None,
                discount_bps: None,
                iva_bps: None,
            },
        )
        .unwrap();

        confirm_purchase_svc(&mut conn, &paths, &draft.id, None).unwrap();

        let saved_prod_bc: Option<String> = conn
            .query_row(
                "SELECT barcode FROM product WHERE id = ?1",
                [&prod_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(saved_prod_bc.as_deref(), Some("7799887766554"));

        let (saved_box_bc, saved_box_price): (Option<String>, Option<i64>) = conn
            .query_row(
                "SELECT pp.barcode, sp.price_cents
                 FROM product_presentation pp
                 LEFT JOIN sale_price sp ON sp.presentation_id = pp.id AND sp.end_date IS NULL
                 WHERE pp.id = ?1",
                [&codeless_box_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(saved_box_bc, None);
        assert_eq!(saved_box_price, Some(2_100_000));

        match lookup_barcode_svc(&conn, &CatalogDb::unavailable(), &paths, "7799887766554")
            .unwrap()
        {
            LookupBarcodeResult::Existing {
                product_id: found_id,
                matched_presentation_id,
                presentations,
                ..
            } => {
                assert_eq!(found_id, prod_id);
                assert_eq!(matched_presentation_id, None);
                assert_eq!(presentations.len(), 3);
            }
            _ => panic!("expected Existing product lookup after assigning unit barcode"),
        }

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn confirm_purchase_preserves_subtotal_discount_and_iva_end_to_end() {
        let db = Db::open_in_memory().unwrap();
        let mut conn = db.0.lock().unwrap();
        let (root, paths) = test_paths("confirm_modes_disc_iva");
        let sup = create_supplier_svc(
            &conn,
            CreateSupplierInput {
                name: "GID SA".to_string(),
                phone: None,
                notes: None,
            },
        )
        .unwrap();
        let unit = units::find_unit_by_code_svc(&conn, "UNIT").unwrap();

        let draft = open_draft_svc(&conn, &paths).unwrap();
        update_draft_header_svc(
            &conn,
            &paths,
            &draft.id,
            UpdateDraftHeaderInput {
                supplier_id: Some(sup.id),
                document_number: Some("A 0001-00311233".to_string()),
                purchase_date: Some(today_plus(&conn, 0)),
                notes: None,
                default_iva_bps: Some(2100),
            },
        )
        .unwrap();

        // 1) Baggio: 2 x Caja x 8, SUBTOTAL = $41.416,03 exact
        let b1_base = db::new_id();
        let b1_box = db::new_id();
        add_draft_item_svc(
            &conn,
            &paths,
            &draft.id,
            AddDraftItemInput {
                barcode: "7791000000001".to_string(),
                product_id: None,
                presentation_id: Some(b1_box.clone()),
                new_product: Some(NewProductInput {
                    name: "Baggio Chocolatada".to_string(),
                    brand: None,
                    unit_id: unit.id.clone(),
                    is_perishable: false,
                    image_source_path: None,
                    unit_barcode_is_null: false,
                    barcode: None,
                    presentations: vec![
                        base_pres_input(Some(b1_base), 350_000),
                        NewProductPresentationInput {
                            id: Some(b1_box),
                            name: "Caja x 8".to_string(),
                            units_per_pack: 8,
                            barcode: Some("7791000000008".to_string()),
                            is_base: false,
                            sale_price_cents: 2_600_000,
                        },
                    ],
                }),
                new_presentation: None,
                pack_count: 2,
                pack_cost_cents: 0,
                cost_input_mode: Some("SUBTOTAL".to_string()),
                cost_input_cents: Some(4_141_603),
                discount_bps: Some(0),
                iva_bps: Some(0),
                expiry_date: None,
            },
        )
        .unwrap();

        // 2) Garrapinadas: 20 un, PACK = $599,70, DESC 14%
        let b2_base = db::new_id();
        add_draft_item_svc(
            &conn,
            &paths,
            &draft.id,
            AddDraftItemInput {
                barcode: "7792000000001".to_string(),
                product_id: None,
                presentation_id: Some(b2_base.clone()),
                new_product: Some(NewProductInput {
                    name: "Garrapiñadas Namur".to_string(),
                    brand: None,
                    unit_id: unit.id.clone(),
                    is_perishable: false,
                    image_source_path: None,
                    unit_barcode_is_null: false,
                    barcode: None,
                    presentations: vec![base_pres_input(Some(b2_base), 120_000)],
                }),
                new_presentation: None,
                pack_count: 20,
                pack_cost_cents: 0,
                cost_input_mode: Some("PACK".to_string()),
                cost_input_cents: Some(59_970),
                discount_bps: Some(1400),
                iva_bps: Some(0),
                expiry_date: None,
            },
        )
        .unwrap();

        // 3) Fetas Cheddar: 1 x Caja x 18, UNIT = $1.857,65, IVA +21%
        let b3_base = db::new_id();
        let b3_box = db::new_id();
        add_draft_item_svc(
            &conn,
            &paths,
            &draft.id,
            AddDraftItemInput {
                barcode: "7793000000001".to_string(),
                product_id: None,
                presentation_id: Some(b3_box.clone()),
                new_product: Some(NewProductInput {
                    name: "Fetas Tonadita Cheddar".to_string(),
                    brand: None,
                    unit_id: unit.id,
                    is_perishable: false,
                    image_source_path: None,
                    unit_barcode_is_null: false,
                    barcode: None,
                    presentations: vec![
                        base_pres_input(Some(b3_base), 350_000),
                        NewProductPresentationInput {
                            id: Some(b3_box),
                            name: "Caja x 18".to_string(),
                            units_per_pack: 18,
                            barcode: Some("7793000000018".to_string()),
                            is_base: false,
                            sale_price_cents: 6_000_000,
                        },
                    ],
                }),
                new_presentation: None,
                pack_count: 1,
                pack_cost_cents: 0,
                cost_input_mode: Some("UNIT".to_string()),
                cost_input_cents: Some(185_765),
                discount_bps: Some(0),
                iva_bps: Some(2100),
                expiry_date: None,
            },
        )
        .unwrap();

        let confirmed = confirm_purchase_svc(&mut conn, &paths, &draft.id, None).unwrap();
        // Line 1: 4_141_603
        // Line 2: 20 * 59_970 = 1_199_400 -> -14% = 1_031_484
        // Line 3: 18 * 185_765 = 3_343_770 -> +21% = 4_045_962
        assert_eq!(confirmed.total_cents, 4_141_603 + 1_031_484 + 4_045_962);

        let detail =
            crate::purchases::history::get_purchase_svc(&conn, &paths, &confirmed.purchase_id)
                .unwrap();
        let baggio = detail
            .items
            .iter()
            .find(|i| i.product_name == "Baggio Chocolatada")
            .unwrap();
        assert_eq!(baggio.line_total_cents, 4_141_603);
        assert_eq!(baggio.unit_cost_mcents, 258_850_188);
        assert_eq!(baggio.discount_bps, 0);
        assert_eq!(baggio.iva_bps, 0);

        let garra = detail
            .items
            .iter()
            .find(|i| i.product_name == "Garrapiñadas Namur")
            .unwrap();
        assert_eq!(garra.line_total_cents, 1_031_484);
        assert_eq!(garra.discount_bps, 1400);
        assert_eq!(garra.iva_bps, 0);

        let cheddar = detail
            .items
            .iter()
            .find(|i| i.product_name == "Fetas Tonadita Cheddar")
            .unwrap();
        assert_eq!(cheddar.line_total_cents, 4_045_962);
        assert_eq!(cheddar.discount_bps, 0);
        assert_eq!(cheddar.iva_bps, 2100);

        let cheddar_price_mcents: i64 = conn
            .query_row(
                "SELECT unit_cost_mcents FROM purchase_price WHERE product_id = ?1 AND end_date IS NULL",
                [&cheddar.product_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(cheddar_price_mcents, cheddar.unit_cost_mcents);

        let _ = std::fs::remove_dir_all(&root);
    }
}
