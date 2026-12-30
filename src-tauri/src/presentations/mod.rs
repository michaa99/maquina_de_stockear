use rusqlite::{Connection, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::db::{self, Db};
use crate::error::{AppError, AppResult};
use crate::util;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PresentationDto {
    pub id: String,
    pub product_id: String,
    pub name: String,
    pub units_per_pack: i64,
    pub barcode: Option<String>,
    pub is_base: bool,
    pub sale_price_cents: Option<i64>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreatePresentationInput {
    pub product_id: String,
    pub name: String,
    pub units_per_pack: i64,
    pub barcode: Option<String>,
    pub sale_price_cents: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdatePresentationInput {
    pub name: String,
    pub units_per_pack: i64,
    pub barcode: Option<String>,
    pub sale_price_cents: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProductForPresentationSearchDto {
    pub id: String,
    pub name: String,
    pub brand: Option<String>,
    pub barcode: Option<String>,
    pub unit_code: String,
    pub unit_symbol: String,
    pub unit_scale: i64,
    pub is_perishable: bool,
    pub stock_quantity: i64,
    pub unit_price_cents: Option<i64>,
    pub has_unit_barcode: bool,
    pub presentations: Vec<PresentationDto>,
}

pub fn normalize_optional_barcode(raw: Option<&str>) -> Option<String> {
    raw.map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

pub fn validate_presentation_for_unit_scale(
    unit_scale: i64,
    is_base: bool,
    units_per_pack: i64,
    barcode: Option<&str>,
) -> AppResult<()> {
    if units_per_pack < 1 {
        return Err(AppError::invalid_quantity(
            "Las unidades por presentación deben ser al menos 1.",
        ));
    }
    if is_base {
        if units_per_pack != 1 || barcode.is_some() {
            return Err(AppError::validation(
                "La presentación base debe tener factor 1 y no tener código de barras propio.",
            ));
        }
    } else if unit_scale > 1 {
        return Err(AppError::validation(
            "Solo los productos por unidad (escala 1) pueden tener presentaciones adicionales.",
        ));
    }
    Ok(())
}

/// Checks that `raw_barcode` is not used by any active `product` OR `product_presentation`
/// (comparing trimmed and without leading zeros), optionally excluding a specific `product` or
/// `product_presentation` id when editing.
pub fn check_barcode_available_excluding(
    conn: &Connection,
    raw_barcode: &str,
    exclude_product_id: Option<&str>,
    exclude_presentation_id: Option<&str>,
) -> AppResult<()> {
    let trimmed = raw_barcode.trim();
    if trimmed.is_empty() {
        return Ok(());
    }
    let norm = util::normalize_barcode(trimmed);

    let existing_prod: Option<String> = conn
        .query_row(
            "SELECT name FROM product
             WHERE is_deleted = 0
               AND barcode IS NOT NULL
               AND (?3 IS NULL OR id <> ?3)
               AND (barcode = ?1 OR (?2 <> '' AND ltrim(barcode, '0') = ?2))
             LIMIT 1",
            (trimmed, &norm, &exclude_product_id),
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| AppError::db("Error al verificar código en productos", e))?;

    if let Some(prod_name) = existing_prod {
        return Err(AppError::barcode_duplicate(&prod_name, trimmed));
    }

    let existing_pres: Option<(String, String)> = conn
        .query_row(
            "SELECT p.name, pp.name
             FROM product_presentation pp
             JOIN product p ON p.id = pp.product_id
             WHERE pp.is_deleted = 0
               AND p.is_deleted = 0
               AND pp.barcode IS NOT NULL
               AND (?3 IS NULL OR pp.id <> ?3)
               AND (pp.barcode = ?1 OR (?2 <> '' AND ltrim(pp.barcode, '0') = ?2))
             LIMIT 1",
            (trimmed, &norm, &exclude_presentation_id),
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(|e| AppError::db("Error al verificar código en presentaciones", e))?;

    if let Some((prod_name, pres_name)) = existing_pres {
        return Err(AppError::barcode_duplicate(
            &format!("{prod_name} ({pres_name})"),
            trimmed,
        ));
    }

    Ok(())
}

/// Checks that `raw_barcode` is not used by any active `product` OR `product_presentation`
/// (comparing trimmed and without leading zeros).
pub fn check_barcode_available_across_tables(
    conn: &Connection,
    raw_barcode: &str,
) -> AppResult<()> {
    check_barcode_available_excluding(conn, raw_barcode, None, None)
}

pub fn list_presentations_svc(
    conn: &Connection,
    product_id: &str,
) -> AppResult<Vec<PresentationDto>> {
    let mut stmt = conn
        .prepare(
            "SELECT pp.id, pp.product_id, pp.name, pp.units_per_pack, pp.barcode, pp.is_base, sp.price_cents
             FROM product_presentation pp
             LEFT JOIN sale_price sp ON sp.presentation_id = pp.id AND sp.end_date IS NULL
             WHERE pp.product_id = ?1 AND pp.is_deleted = 0
             ORDER BY pp.is_base DESC, pp.units_per_pack ASC, pp.name ASC",
        )
        .map_err(|e| AppError::db("Error al preparar consulta de presentaciones", e))?;

    let rows = stmt
        .query_map([product_id], |r| {
            let is_base_int: i64 = r.get(5)?;
            Ok(PresentationDto {
                id: r.get(0)?,
                product_id: r.get(1)?,
                name: r.get(2)?,
                units_per_pack: r.get(3)?,
                barcode: r.get(4)?,
                is_base: is_base_int == 1,
                sale_price_cents: r.get(6)?,
            })
        })
        .map_err(|e| AppError::db("Error al leer presentaciones", e))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| AppError::db("Error al mapear presentaciones", e))?;

    Ok(rows)
}

pub fn search_unit_products_for_presentation_svc(
    conn: &Connection,
    query: &str,
) -> AppResult<Vec<ProductForPresentationSearchDto>> {
    let q = query.trim();
    if q.chars().count() < 2 {
        return Ok(Vec::new());
    }

    let q_text = util::normalize_search_text(q);
    let q_barcode_norm = util::normalize_barcode(q);

    let mut stmt = conn
        .prepare(
            "SELECT p.id,
                    p.name,
                    p.brand,
                    p.barcode,
                    u.code,
                    u.symbol,
                    u.scale,
                    p.is_perishable,
                    COALESCE(s.quantity, 0) AS stock
             FROM product p
             JOIN unit u ON u.id = p.unit_id
             LEFT JOIN v_stock s ON s.product_id = p.id
             WHERE p.is_deleted = 0
               AND u.scale = 1
             ORDER BY p.name ASC",
        )
        .map_err(|e| AppError::db("Error al preparar búsqueda de productos por unidad", e))?;

    let products: Vec<(
        String,
        String,
        Option<String>,
        Option<String>,
        String,
        String,
        i64,
        bool,
        i64,
    )> = stmt
        .query_map([], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
                r.get(6)?,
                r.get::<_, i64>(7)? == 1,
                r.get(8)?,
            ))
        })
        .map_err(|e| AppError::db("Error al buscar productos por unidad", e))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| AppError::db("Error al mapear productos por unidad", e))?;

    let matches_barcode = |candidate: Option<&str>| -> bool {
        let Some(raw) = candidate else {
            return false;
        };
        let trimmed = raw.trim();
        if trimmed == q {
            return true;
        }
        !q_barcode_norm.is_empty() && util::normalize_barcode(trimmed) == q_barcode_norm
    };

    let mut out = Vec::new();
    for (
        id,
        name,
        brand,
        barcode,
        unit_code,
        unit_symbol,
        unit_scale,
        is_perishable,
        stock_quantity,
    ) in products
    {
        let presentations = list_presentations_svc(conn, &id)?;
        let text_match = util::normalize_search_text(&name).contains(&q_text)
            || brand
                .as_deref()
                .map(util::normalize_search_text)
                .is_some_and(|b| b.contains(&q_text));
        let barcode_match = matches_barcode(barcode.as_deref())
            || presentations
                .iter()
                .any(|pr| matches_barcode(pr.barcode.as_deref()));

        if !text_match && !barcode_match {
            continue;
        }

        let unit_price_cents = presentations
            .iter()
            .find(|pr| pr.is_base)
            .and_then(|pr| pr.sale_price_cents);
        let has_unit_barcode = barcode
            .as_deref()
            .map(str::trim)
            .is_some_and(|s| !s.is_empty());

        out.push(ProductForPresentationSearchDto {
            id,
            name,
            brand,
            barcode,
            unit_code,
            unit_symbol,
            unit_scale,
            is_perishable,
            stock_quantity,
            unit_price_cents,
            has_unit_barcode,
            presentations,
        });
        if out.len() >= 25 {
            break;
        }
    }

    Ok(out)
}

pub fn create_presentation_svc(
    conn: &mut Connection,
    input: CreatePresentationInput,
) -> AppResult<PresentationDto> {
    let name = input.name.trim().to_string();
    if name.is_empty() {
        return Err(AppError::validation(
            "El nombre de la presentación es obligatorio.",
        ));
    }
    if input.sale_price_cents < 0 || input.sale_price_cents >= 10_000_000_000 {
        return Err(AppError::invalid_price(
            "El precio de venta debe estar entre $0 y $100.000.000.",
        ));
    }
    if input.units_per_pack < 2 {
        return Err(AppError::invalid_quantity(
            "Una presentación adicional debe tener al menos 2 unidades.",
        ));
    }
    let barcode = normalize_optional_barcode(input.barcode.as_deref());

    let unit_scale: i64 = conn
        .query_row(
            "SELECT u.scale
             FROM product p
             JOIN unit u ON u.id = p.unit_id
             WHERE p.id = ?1 AND p.is_deleted = 0",
            [&input.product_id],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| AppError::db("Error al consultar unidad del producto", e))?
        .ok_or_else(|| AppError::validation("El producto indicado no existe."))?;

    validate_presentation_for_unit_scale(unit_scale, false, input.units_per_pack, barcode.as_deref())?;
    if let Some(ref bc) = barcode {
        check_barcode_available_excluding(conn, bc, None, None)?;
    }

    let now = db::now_utc_iso(conn).map_err(|e| AppError::db("Error al obtener fecha UTC", e))?;
    let pres_id = db::new_id();
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|e| AppError::db("Error al iniciar transacción de presentación", e))?;

    tx.execute(
        "INSERT INTO product_presentation (
            id, product_id, name, units_per_pack, barcode, is_base, is_deleted, created_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, 0, 0, ?6)",
        (
            &pres_id,
            &input.product_id,
            &name,
            input.units_per_pack,
            &barcode,
            &now,
        ),
    )
    .map_err(|e| AppError::db("Error al crear presentación", e))?;

    tx.execute(
        "INSERT INTO sale_price (id, presentation_id, source, purchase_id, adjustment_id, price_cents, start_date, end_date)
         VALUES (?1, ?2, 'INITIAL', NULL, NULL, ?3, ?4, NULL)",
        (db::new_id(), &pres_id, input.sale_price_cents, &now),
    )
    .map_err(|e| AppError::db("Error al registrar precio de venta", e))?;

    tx.commit()
        .map_err(|e| AppError::db("Error al confirmar creación de presentación", e))?;

    Ok(PresentationDto {
        id: pres_id,
        product_id: input.product_id,
        name,
        units_per_pack: input.units_per_pack,
        barcode,
        is_base: false,
        sale_price_cents: Some(input.sale_price_cents),
    })
}

pub fn update_presentation_svc(
    conn: &mut Connection,
    presentation_id: &str,
    input: UpdatePresentationInput,
) -> AppResult<PresentationDto> {
    let name = input.name.trim().to_string();
    if name.is_empty() {
        return Err(AppError::validation(
            "El nombre de la presentación es obligatorio.",
        ));
    }
    if input.sale_price_cents < 0 || input.sale_price_cents >= 10_000_000_000 {
        return Err(AppError::invalid_price(
            "El precio de venta debe estar entre $0 y $100.000.000.",
        ));
    }
    let barcode = normalize_optional_barcode(input.barcode.as_deref());

    let current = conn
        .query_row(
            "SELECT pp.product_id, pp.units_per_pack, pp.is_base, u.scale
             FROM product_presentation pp
             JOIN product p ON p.id = pp.product_id
             JOIN unit u ON u.id = p.unit_id
             WHERE pp.id = ?1 AND pp.is_deleted = 0 AND p.is_deleted = 0",
            [presentation_id],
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
        .map_err(|e| AppError::db("Error al cargar presentación", e))?
        .ok_or_else(|| AppError::validation("La presentación indicada no existe."))?;

    let (product_id, current_units_per_pack, is_base, unit_scale) = current;

    if is_base {
        if input.units_per_pack != 1 || barcode.is_some() {
            return Err(AppError::base_presentation_protected());
        }
    } else {
        if input.units_per_pack < 2 {
            return Err(AppError::invalid_quantity(
                "Una presentación adicional debe tener al menos 2 unidades.",
            ));
        }
        validate_presentation_for_unit_scale(
            unit_scale,
            false,
            input.units_per_pack,
            barcode.as_deref(),
        )?;

        if input.units_per_pack != current_units_per_pack {
            let is_used: bool = conn
                .query_row(
                    "SELECT (
                        EXISTS(SELECT 1 FROM purchase_item WHERE presentation_id = ?1)
                        OR EXISTS(SELECT 1 FROM sale_item WHERE presentation_id = ?1)
                    )",
                    [presentation_id],
                    |r| r.get(0),
                )
                .map_err(|e| AppError::db("Error al verificar uso de presentación", e))?;
            if is_used {
                return Err(AppError::presentation_locked(
                    "No se puede cambiar el factor de unidades porque esta presentación ya fue usada en compras o ventas.",
                ));
            }
        }

        if let Some(ref bc) = barcode {
            check_barcode_available_excluding(conn, bc, None, Some(presentation_id))?;
        }
    }

    let now = db::now_utc_iso(conn).map_err(|e| AppError::db("Error al obtener fecha UTC", e))?;
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|e| AppError::db("Error al iniciar transacción de actualización", e))?;

    tx.execute(
        "UPDATE product_presentation
         SET name = ?1, units_per_pack = ?2, barcode = ?3
         WHERE id = ?4",
        (&name, input.units_per_pack, &barcode, presentation_id),
    )
    .map_err(|e| AppError::db("Error al actualizar presentación", e))?;

    let current_price: Option<(String, i64)> = tx
        .query_row(
            "SELECT id, price_cents FROM sale_price WHERE presentation_id = ?1 AND end_date IS NULL",
            [presentation_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(|e| AppError::db("Error al consultar precio vigente", e))?;

    match current_price {
        Some((_, cur_cents)) if cur_cents == input.sale_price_cents => {}
        Some((cur_sp_id, _)) => {
            tx.execute(
                "UPDATE sale_price SET end_date = ?1 WHERE id = ?2",
                (&now, &cur_sp_id),
            )
            .map_err(|e| AppError::db("Error al cerrar precio anterior", e))?;
            tx.execute(
                "INSERT INTO sale_price (id, presentation_id, source, purchase_id, adjustment_id, price_cents, start_date, end_date)
                 VALUES (?1, ?2, 'MANUAL', NULL, NULL, ?3, ?4, NULL)",
                (db::new_id(), presentation_id, input.sale_price_cents, &now),
            )
            .map_err(|e| AppError::db("Error al registrar nuevo precio", e))?;
        }
        None => {
            tx.execute(
                "INSERT INTO sale_price (id, presentation_id, source, purchase_id, adjustment_id, price_cents, start_date, end_date)
                 VALUES (?1, ?2, 'MANUAL', NULL, NULL, ?3, ?4, NULL)",
                (db::new_id(), presentation_id, input.sale_price_cents, &now),
            )
            .map_err(|e| AppError::db("Error al registrar precio vigente", e))?;
        }
    }

    tx.commit()
        .map_err(|e| AppError::db("Error al confirmar actualización de presentación", e))?;

    Ok(PresentationDto {
        id: presentation_id.to_string(),
        product_id,
        name,
        units_per_pack: input.units_per_pack,
        barcode,
        is_base,
        sale_price_cents: Some(input.sale_price_cents),
    })
}

pub fn archive_presentation_svc(conn: &Connection, presentation_id: &str) -> AppResult<()> {
    let is_base: Option<bool> = conn
        .query_row(
            "SELECT is_base FROM product_presentation WHERE id = ?1 AND is_deleted = 0",
            [presentation_id],
            |r| Ok(r.get::<_, i64>(0)? == 1),
        )
        .optional()
        .map_err(|e| AppError::db("Error al consultar presentación", e))?;

    match is_base {
        None => return Err(AppError::validation("La presentación indicada no existe.")),
        Some(true) => return Err(AppError::base_presentation_protected()),
        Some(false) => {}
    }

    conn.execute(
        "UPDATE product_presentation SET is_deleted = 1 WHERE id = ?1",
        [presentation_id],
    )
    .map_err(|e| AppError::db("Error al archivar presentación", e))?;
    Ok(())
}

#[tauri::command]
pub fn presentation_list(
    db: State<'_, Db>,
    product_id: String,
) -> AppResult<Vec<PresentationDto>> {
    let conn = db
        .0
        .lock()
        .map_err(|_| AppError::new("DB_ERROR", "No se pudo bloquear la base de datos."))?;
    list_presentations_svc(&conn, &product_id)
}

#[tauri::command]
pub fn presentation_create(
    db: State<'_, Db>,
    input: CreatePresentationInput,
) -> AppResult<PresentationDto> {
    let mut conn = db
        .0
        .lock()
        .map_err(|_| AppError::new("DB_ERROR", "No se pudo bloquear la base de datos."))?;
    create_presentation_svc(&mut conn, input)
}

#[tauri::command]
pub fn presentation_update(
    db: State<'_, Db>,
    presentation_id: String,
    input: UpdatePresentationInput,
) -> AppResult<PresentationDto> {
    let mut conn = db
        .0
        .lock()
        .map_err(|_| AppError::new("DB_ERROR", "No se pudo bloquear la base de datos."))?;
    update_presentation_svc(&mut conn, &presentation_id, input)
}

#[tauri::command]
pub fn presentation_archive(db: State<'_, Db>, presentation_id: String) -> AppResult<()> {
    let conn = db
        .0
        .lock()
        .map_err(|_| AppError::new("DB_ERROR", "No se pudo bloquear la base de datos."))?;
    archive_presentation_svc(&conn, &presentation_id)
}

#[tauri::command]
pub fn product_search_unit_only(
    db: State<'_, Db>,
    query: String,
) -> AppResult<Vec<ProductForPresentationSearchDto>> {
    let conn = db
        .0
        .lock()
        .map_err(|_| AppError::new("DB_ERROR", "No se pudo bloquear la base de datos."))?;
    search_unit_products_for_presentation_svc(&conn, &query)
}

#[tauri::command]
pub fn product_search_for_box(
    db: State<'_, Db>,
    query: String,
) -> AppResult<Vec<ProductForPresentationSearchDto>> {
    let conn = db
        .0
        .lock()
        .map_err(|_| AppError::new("DB_ERROR", "No se pudo bloquear la base de datos."))?;
    search_unit_products_for_presentation_svc(&conn, &query)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{self, Db};

    #[test]
    fn scale_gt_1_rejects_extra_presentations_and_cross_table_duplicates_fail() {
        let err = validate_presentation_for_unit_scale(1000, false, 12, None).unwrap_err();
        assert_eq!(err.code, "VALIDATION_ERROR");

        assert!(validate_presentation_for_unit_scale(1000, true, 1, None).is_ok());

        let db = Db::open_in_memory().unwrap();
        let conn = db.0.lock().unwrap();
        let now = db::now_utc_iso(&conn).unwrap();
        let unit_id: String = conn
            .query_row("SELECT id FROM unit WHERE code = 'UNIT'", [], |r| r.get(0))
            .unwrap();

        let prod_id = db::new_id();
        conn.execute(
            "INSERT INTO product (id, name, barcode, unit_id, is_perishable, min_stock, is_deleted, created_at, updated_at)
             VALUES (?1, 'Gaseosa', '779000111222', ?2, 0, 0, 0, ?3, ?3)",
            (&prod_id, &unit_id, &now),
        )
        .unwrap();
        conn.execute(
            "INSERT INTO product_presentation (id, product_id, name, units_per_pack, barcode, is_base, is_deleted, created_at)
             VALUES (?1, ?2, 'Unidad', 1, NULL, 1, 0, ?3)",
            (db::new_id(), &prod_id, &now),
        )
        .unwrap();
        conn.execute(
            "INSERT INTO product_presentation (id, product_id, name, units_per_pack, barcode, is_base, is_deleted, created_at)
             VALUES (?1, ?2, 'Pack x6', 6, '1779000111222', 0, 0, ?3)",
            (db::new_id(), &prod_id, &now),
        )
        .unwrap();

        let err_prod = check_barcode_available_across_tables(&conn, "00779000111222").unwrap_err();
        assert_eq!(err_prod.code, "BARCODE_DUPLICATE");

        let err_pres = check_barcode_available_across_tables(&conn, "1779000111222").unwrap_err();
        assert_eq!(err_pres.code, "BARCODE_DUPLICATE");
        assert!(err_pres.message.contains("Pack x6"));
    }

    #[test]
    fn test_search_unit_products_empty_and_short_query_returns_no_suggestions() {
        let db = Db::open_in_memory().unwrap();
        let conn = db.0.lock().unwrap();
        let now = db::now_utc_iso(&conn).unwrap();
        let unit_id: String = conn
            .query_row("SELECT id FROM unit WHERE code = 'UNIT'", [], |r| r.get(0))
            .unwrap();
        let kg_id: String = conn
            .query_row("SELECT id FROM unit WHERE code = 'KG'", [], |r| r.get(0))
            .unwrap();

        let p1 = db::new_id();
        conn.execute(
            "INSERT INTO product (id, name, brand, barcode, unit_id, is_perishable, min_stock, is_deleted, created_at, updated_at)
             VALUES (?1, 'Azúcar Molida', 'Ledesma', '0779000111222', ?2, 0, 0, 0, ?3, ?3)",
            (&p1, &unit_id, &now),
        )
        .unwrap();
        let base_p1 = db::new_id();
        conn.execute(
            "INSERT INTO product_presentation (id, product_id, name, units_per_pack, barcode, is_base, is_deleted, created_at)
             VALUES (?1, ?2, 'Unidad', 1, NULL, 1, 0, ?3)",
            (&base_p1, &p1, &now),
        )
        .unwrap();
        conn.execute(
            "INSERT INTO sale_price (id, presentation_id, source, purchase_id, adjustment_id, price_cents, start_date, end_date)
             VALUES (?1, ?2, 'INITIAL', NULL, NULL, 125_000, ?3, NULL)",
            (db::new_id(), &base_p1, &now),
        )
        .unwrap();
        conn.execute(
            "INSERT INTO product_presentation (id, product_id, name, units_per_pack, barcode, is_base, is_deleted, created_at)
             VALUES (?1, ?2, 'Caja x10', 10, '9779000111222', 0, 0, ?3)",
            (db::new_id(), &p1, &now),
        )
        .unwrap();

        // Product without unit barcode (NULL)
        let p2 = db::new_id();
        let base_p2 = db::new_id();
        conn.execute(
            "INSERT INTO product (id, name, brand, barcode, unit_id, is_perishable, min_stock, is_deleted, created_at, updated_at)
             VALUES (?1, 'Bombón Surtido', 'Bon o Bon', NULL, ?2, 0, 0, 0, ?3, ?3)",
            (&p2, &unit_id, &now),
        )
        .unwrap();
        conn.execute(
            "INSERT INTO product_presentation (id, product_id, name, units_per_pack, barcode, is_base, is_deleted, created_at)
             VALUES (?1, ?2, 'Unidad', 1, NULL, 1, 0, ?3)",
            (&base_p2, &p2, &now),
        )
        .unwrap();
        conn.execute(
            "INSERT INTO sale_price (id, presentation_id, source, purchase_id, adjustment_id, price_cents, start_date, end_date)
             VALUES (?1, ?2, 'INITIAL', NULL, NULL, 50_000, ?3, NULL)",
            (db::new_id(), &base_p2, &now),
        )
        .unwrap();

        // Product by weight (scale > 1) must be excluded even if it matches by name
        let p_kg = db::new_id();
        conn.execute(
            "INSERT INTO product (id, name, brand, barcode, unit_id, is_perishable, min_stock, is_deleted, created_at, updated_at)
             VALUES (?1, 'Azúcar Suelta', 'Granel', '7790003334445', ?2, 0, 0, 0, ?3, ?3)",
            (&p_kg, &kg_id, &now),
        )
        .unwrap();

        assert!(search_unit_products_for_presentation_svc(&conn, "")
            .unwrap()
            .is_empty());
        assert!(search_unit_products_for_presentation_svc(&conn, "   ")
            .unwrap()
            .is_empty());
        assert!(search_unit_products_for_presentation_svc(&conn, "a")
            .unwrap()
            .is_empty());

        // Accent-insensitive and case-insensitive match by name (>= 2 chars)
        let by_name = search_unit_products_for_presentation_svc(&conn, "azucar").unwrap();
        assert_eq!(by_name.len(), 1);
        assert_eq!(by_name[0].id, p1);
        assert_eq!(by_name[0].unit_price_cents, Some(125_000));
        assert!(by_name[0].has_unit_barcode);
        assert_eq!(by_name[0].brand.as_deref(), Some("Ledesma"));

        // Match by brand
        let by_brand = search_unit_products_for_presentation_svc(&conn, "ledesma").unwrap();
        assert_eq!(by_brand.len(), 1);
        assert_eq!(by_brand[0].id, p1);

        // Match by unit barcode ignoring leading zeros
        let by_barcode =
            search_unit_products_for_presentation_svc(&conn, "779000111222").unwrap();
        assert_eq!(by_barcode.len(), 1);
        assert_eq!(by_barcode[0].id, p1);

        // Match by presentation barcode
        let by_box_barcode =
            search_unit_products_for_presentation_svc(&conn, "9779000111222").unwrap();
        assert_eq!(by_box_barcode.len(), 1);
        assert_eq!(by_box_barcode[0].id, p1);

        // Product without unit barcode reports has_unit_barcode = false
        let by_bombon = search_unit_products_for_presentation_svc(&conn, "bombon").unwrap();
        assert_eq!(by_bombon.len(), 1);
        assert_eq!(by_bombon[0].id, p2);
        assert!(!by_bombon[0].has_unit_barcode);
        assert_eq!(by_bombon[0].unit_price_cents, Some(50_000));
    }
}
