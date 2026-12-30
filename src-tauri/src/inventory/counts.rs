use rusqlite::{Connection, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::admin::AdminState;
use crate::db::{self, Db};
use crate::error::{AppError, AppResult};
use crate::util;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StockCountItemDto {
    pub id: String,
    pub count_id: String,
    pub batch_id: String,
    pub product_id: String,
    pub product_name: String,
    pub product_brand: Option<String>,
    pub product_barcode: Option<String>,
    pub unit_symbol: String,
    pub unit_scale: i64,
    pub expiry_date: Option<String>,
    pub expected_qty: i64,
    pub current_qty: i64,
    pub counted_qty: i64,
    pub diff_qty: i64,
    pub stock_changed_since_snapshot: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub diff_cost_cents: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StockCountDetailDto {
    pub id: String,
    pub status: String,
    pub note: Option<String>,
    pub started_at: String,
    pub closed_at: Option<String>,
    pub total_items: usize,
    pub items_with_diff: usize,
    pub surplus_items: usize,
    pub shortage_items: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub net_diff_cost_cents: Option<i64>,
    pub items: Vec<StockCountItemDto>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StockCountSummaryDto {
    pub id: String,
    pub status: String,
    pub note: Option<String>,
    pub started_at: String,
    pub closed_at: Option<String>,
    pub total_items: usize,
    pub items_with_diff: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub net_diff_cost_cents: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StockCountScanResultDto {
    pub detail: StockCountDetailDto,
    pub matched_product_id: String,
    pub matched_product_name: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenStockCountInput {
    /// `"ALL_WITH_STOCK"` | `"EMPTY"`
    pub scope: String,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddProductToStockCountInput {
    pub count_id: String,
    pub product_id: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanBarcodeToStockCountInput {
    pub count_id: String,
    pub barcode: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetStockCountItemInput {
    pub count_id: String,
    pub batch_id: String,
    pub counted_qty: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoveStockCountItemInput {
    pub count_id: String,
    pub batch_id: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateStockCountNoteInput {
    pub count_id: String,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CloseStockCountInput {
    pub count_id: String,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CancelStockCountInput {
    pub count_id: String,
}

fn load_count_detail(
    conn: &Connection,
    count_id: &str,
    admin_unlocked: bool,
) -> AppResult<StockCountDetailDto> {
    let header: Option<(String, String, Option<String>, String, Option<String>)> = conn
        .query_row(
            "SELECT id, status, note, started_at, closed_at
             FROM stock_count
             WHERE id = ?1",
            [count_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )
        .optional()
        .map_err(|e| AppError::db("Error al buscar conteo físico", e))?;

    let (id, status, note, started_at, closed_at) =
        header.ok_or_else(|| AppError::validation("El conteo físico indicado no existe."))?;

    let is_open = status == "OPEN";

    let mut stmt = conn
        .prepare(
            "SELECT sci.id,
                    sci.count_id,
                    sci.batch_id,
                    b.product_id,
                    p.name,
                    p.brand,
                    p.barcode,
                    u.symbol,
                    u.scale,
                    b.expiry_date,
                    sci.expected_qty,
                    b.quantity,
                    sci.counted_qty,
                    b.unit_cost_mcents
             FROM stock_count_item sci
             JOIN batch b ON b.id = sci.batch_id
             JOIN product p ON p.id = b.product_id
             JOIN unit u ON u.id = p.unit_id
             WHERE sci.count_id = ?1
             ORDER BY p.name ASC, b.expiry_date IS NULL ASC, b.expiry_date ASC, b.received_at ASC",
        )
        .map_err(|e| AppError::db("Error al consultar ítems del conteo físico", e))?;

    let rows = stmt
        .query_map([count_id], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, Option<String>>(5)?,
                r.get::<_, Option<String>>(6)?,
                r.get::<_, String>(7)?,
                r.get::<_, i64>(8)?,
                r.get::<_, Option<String>>(9)?,
                r.get::<_, i64>(10)?,
                r.get::<_, i64>(11)?,
                r.get::<_, i64>(12)?,
                r.get::<_, i64>(13)?,
            ))
        })
        .map_err(|e| AppError::db("Error al leer ítems del conteo físico", e))?;

    let mut items: Vec<StockCountItemDto> = Vec::new();
    let mut items_with_diff: usize = 0;
    let mut surplus_items: usize = 0;
    let mut shortage_items: usize = 0;
    let mut net_diff_cost: i64 = 0;

    for row in rows {
        let (
            item_id,
            cid,
            batch_id,
            product_id,
            product_name,
            product_brand,
            product_barcode,
            unit_symbol,
            unit_scale,
            expiry_date,
            expected_qty,
            current_qty,
            counted_qty,
            unit_cost_mcents,
        ) = row.map_err(|e| AppError::db("Error al mapear ítem de conteo", e))?;

        let reference_qty = if is_open { current_qty } else { expected_qty };
        let diff_qty = counted_qty - reference_qty;
        let stock_changed_since_snapshot = is_open && current_qty != expected_qty;

        if diff_qty != 0 {
            items_with_diff += 1;
            if diff_qty > 0 {
                surplus_items += 1;
            } else {
                shortage_items += 1;
            }
        }

        let diff_cost_cents = if admin_unlocked {
            let slice = util::compute_slice_cost_cents(diff_qty.saturating_abs(), unit_cost_mcents);
            let signed = if diff_qty >= 0 { slice } else { -slice };
            net_diff_cost = net_diff_cost.saturating_add(signed);
            Some(signed)
        } else {
            None
        };

        items.push(StockCountItemDto {
            id: item_id,
            count_id: cid,
            batch_id,
            product_id,
            product_name,
            product_brand,
            product_barcode,
            unit_symbol,
            unit_scale,
            expiry_date,
            expected_qty,
            current_qty,
            counted_qty,
            diff_qty,
            stock_changed_since_snapshot,
            diff_cost_cents,
        });
    }

    let total_items = items.len();
    Ok(StockCountDetailDto {
        id,
        status,
        note,
        started_at,
        closed_at,
        total_items,
        items_with_diff,
        surplus_items,
        shortage_items,
        net_diff_cost_cents: if admin_unlocked {
            Some(net_diff_cost)
        } else {
            None
        },
        items,
    })
}

fn ensure_count_is_open(conn: &Connection, count_id: &str) -> AppResult<()> {
    let status: Option<String> = conn
        .query_row(
            "SELECT status FROM stock_count WHERE id = ?1",
            [count_id],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| AppError::db("Error al verificar estado del conteo", e))?;
    match status.as_deref() {
        Some("OPEN") => Ok(()),
        Some(_) => Err(AppError::validation(
            "Este conteo físico ya fue cerrado o cancelado.",
        )),
        None => Err(AppError::validation("El conteo físico indicado no existe.")),
    }
}

pub fn stock_count_get_open_svc(
    conn: &Connection,
    admin_unlocked: bool,
) -> AppResult<Option<StockCountDetailDto>> {
    let open_id: Option<String> = conn
        .query_row(
            "SELECT id FROM stock_count WHERE status = 'OPEN' LIMIT 1",
            [],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| AppError::db("Error al buscar conteo abierto", e))?;
    match open_id {
        Some(id) => Ok(Some(load_count_detail(conn, &id, admin_unlocked)?)),
        None => Ok(None),
    }
}

pub fn stock_count_open_svc(
    conn: &mut Connection,
    input: OpenStockCountInput,
    admin_unlocked: bool,
) -> AppResult<StockCountDetailDto> {
    let scope = input.scope.trim().to_ascii_uppercase();
    if !matches!(scope.as_str(), "ALL_WITH_STOCK" | "EMPTY") {
        return Err(AppError::validation(
            "El alcance del conteo debe ser ALL_WITH_STOCK o EMPTY.",
        ));
    }

    let note = input
        .note
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    let now = db::now_utc_iso(conn).map_err(|e| AppError::db("Error al obtener fecha UTC", e))?;
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|e| AppError::db("Error al iniciar conteo físico", e))?;

    let existing_open: Option<String> = tx
        .query_row(
            "SELECT id FROM stock_count WHERE status = 'OPEN' LIMIT 1",
            [],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| AppError::db("Error al verificar conteo abierto", e))?;
    if existing_open.is_some() {
        return Err(AppError::validation(
            "Ya hay un conteo físico abierto. Cerralo o cancelalo antes de abrir otro.",
        ));
    }

    let count_id = db::new_id();
    tx.execute(
        "INSERT INTO stock_count (id, scanner_id, status, note, started_at, closed_at)
         VALUES (?1, NULL, 'OPEN', ?2, ?3, NULL)",
        (&count_id, &note, &now),
    )
    .map_err(|e| AppError::db("Error al crear conteo físico", e))?;

    if scope == "ALL_WITH_STOCK" {
        let batches: Vec<(String, i64)> = {
            let mut stmt = tx
                .prepare(
                    "SELECT b.id, b.quantity
                     FROM batch b
                     JOIN product p ON p.id = b.product_id
                     WHERE b.quantity > 0 AND p.is_deleted = 0",
                )
                .map_err(|e| AppError::db("Error al cargar lotes para conteo", e))?;
            stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
                .map_err(|e| AppError::db("Error al leer lotes para conteo", e))?
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| AppError::db("Error al mapear lotes para conteo", e))?
        };
        for (batch_id, qty) in batches {
            tx.execute(
                "INSERT INTO stock_count_item (id, count_id, batch_id, expected_qty, counted_qty)
                 VALUES (?1, ?2, ?3, ?4, ?4)",
                (db::new_id(), &count_id, &batch_id, qty),
            )
            .map_err(|e| AppError::db("Error al agregar lote al conteo", e))?;
        }
    }

    tx.commit()
        .map_err(|e| AppError::db("Error al confirmar apertura de conteo", e))?;

    load_count_detail(conn, &count_id, admin_unlocked)
}

pub fn stock_count_add_product_svc(
    conn: &mut Connection,
    input: AddProductToStockCountInput,
    admin_unlocked: bool,
) -> AppResult<StockCountDetailDto> {
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|e| AppError::db("Error al iniciar agregado al conteo", e))?;

    ensure_count_is_open(&tx, &input.count_id)?;

    let exists: Option<String> = tx
        .query_row(
            "SELECT id FROM product WHERE id = ?1 AND is_deleted = 0",
            [&input.product_id],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| AppError::db("Error al verificar producto", e))?;
    if exists.is_none() {
        return Err(AppError::validation("El producto indicado no existe."));
    }

    let mut batches: Vec<(String, i64)> = {
        let mut stmt = tx
            .prepare(
                "SELECT id, quantity
                 FROM batch
                 WHERE product_id = ?1 AND quantity > 0
                 ORDER BY expiry_date IS NULL ASC, expiry_date ASC, received_at ASC",
            )
            .map_err(|e| AppError::db("Error al consultar lotes del producto", e))?;
        stmt.query_map([&input.product_id], |r| Ok((r.get(0)?, r.get(1)?)))
            .map_err(|e| AppError::db("Error al leer lotes del producto", e))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| AppError::db("Error al mapear lotes del producto", e))?
    };

    if batches.is_empty() {
        let latest: Option<(String, i64)> = tx
            .query_row(
                "SELECT id, quantity
                 FROM batch
                 WHERE product_id = ?1
                 ORDER BY received_at DESC, id DESC
                 LIMIT 1",
                [&input.product_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(|e| AppError::db("Error al buscar último lote del producto", e))?;
        if let Some(b) = latest {
            batches.push(b);
        }
    }

    if batches.is_empty() {
        return Err(AppError::validation(
            "Este producto todavía no tiene lotes creados. Podés cargar stock encontrado desde 'Stock y lotes' con '+ Lote manual'.",
        ));
    }

    for (batch_id, qty) in batches {
        tx.execute(
            "INSERT OR IGNORE INTO stock_count_item (id, count_id, batch_id, expected_qty, counted_qty)
             VALUES (?1, ?2, ?3, ?4, ?4)",
            (db::new_id(), &input.count_id, &batch_id, qty),
        )
        .map_err(|e| AppError::db("Error al agregar lote al conteo", e))?;
    }

    tx.commit()
        .map_err(|e| AppError::db("Error al confirmar agregado al conteo", e))?;

    load_count_detail(conn, &input.count_id, admin_unlocked)
}

pub fn stock_count_scan_barcode_svc(
    conn: &mut Connection,
    input: ScanBarcodeToStockCountInput,
    admin_unlocked: bool,
) -> AppResult<StockCountScanResultDto> {
    let raw_bc = input.barcode.trim();
    if raw_bc.is_empty() {
        return Err(AppError::validation("Escaneá o ingresá un código de barras."));
    }
    let norm_bc = util::normalize_barcode(raw_bc);

    ensure_count_is_open(conn, &input.count_id)?;

    let found_prod: Option<(String, String)> = conn
        .query_row(
            "SELECT p.id, p.name
             FROM product p
             WHERE p.is_deleted = 0
               AND p.barcode IS NOT NULL
               AND (p.barcode = ?1 OR (?2 <> '' AND ltrim(p.barcode, '0') = ?2))
             LIMIT 1",
            (raw_bc, &norm_bc),
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(|e| AppError::db("Error al buscar producto por código", e))?;

    let (product_id, product_name) = match found_prod {
        Some(pair) => pair,
        None => conn
            .query_row(
                "SELECT p.id, p.name
                 FROM product_presentation pp
                 JOIN product p ON p.id = pp.product_id
                 WHERE pp.is_deleted = 0
                   AND p.is_deleted = 0
                   AND pp.barcode IS NOT NULL
                   AND (pp.barcode = ?1 OR (?2 <> '' AND ltrim(pp.barcode, '0') = ?2))
                 LIMIT 1",
                (raw_bc, &norm_bc),
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(|e| AppError::db("Error al buscar presentación por código", e))?
            .ok_or_else(|| {
                AppError::validation(format!(
                    "No se encontró ningún producto con el código '{raw_bc}'."
                ))
            })?,
    };

    let detail = stock_count_add_product_svc(
        conn,
        AddProductToStockCountInput {
            count_id: input.count_id,
            product_id: product_id.clone(),
        },
        admin_unlocked,
    )?;

    Ok(StockCountScanResultDto {
        detail,
        matched_product_id: product_id,
        matched_product_name: product_name,
    })
}

pub fn stock_count_set_item_svc(
    conn: &mut Connection,
    input: SetStockCountItemInput,
    admin_unlocked: bool,
) -> AppResult<StockCountDetailDto> {
    if input.counted_qty < 0 {
        return Err(AppError::invalid_quantity(
            "La cantidad contada no puede ser negativa.",
        ));
    }
    ensure_count_is_open(conn, &input.count_id)?;

    let updated = conn
        .execute(
            "UPDATE stock_count_item
             SET counted_qty = ?1
             WHERE count_id = ?2 AND batch_id = ?3",
            (input.counted_qty, &input.count_id, &input.batch_id),
        )
        .map_err(|e| AppError::db("Error al guardar cantidad contada", e))?;
    if updated == 0 {
        return Err(AppError::validation("El lote no forma parte de este conteo."));
    }

    load_count_detail(conn, &input.count_id, admin_unlocked)
}

pub fn stock_count_remove_item_svc(
    conn: &mut Connection,
    input: RemoveStockCountItemInput,
    admin_unlocked: bool,
) -> AppResult<StockCountDetailDto> {
    ensure_count_is_open(conn, &input.count_id)?;
    conn.execute(
        "DELETE FROM stock_count_item WHERE count_id = ?1 AND batch_id = ?2",
        (&input.count_id, &input.batch_id),
    )
    .map_err(|e| AppError::db("Error al quitar lote del conteo", e))?;

    load_count_detail(conn, &input.count_id, admin_unlocked)
}

pub fn stock_count_update_note_svc(
    conn: &mut Connection,
    input: UpdateStockCountNoteInput,
    admin_unlocked: bool,
) -> AppResult<StockCountDetailDto> {
    ensure_count_is_open(conn, &input.count_id)?;
    let note = input
        .note
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    conn.execute(
        "UPDATE stock_count SET note = ?1 WHERE id = ?2",
        (&note, &input.count_id),
    )
    .map_err(|e| AppError::db("Error al actualizar nota del conteo", e))?;

    load_count_detail(conn, &input.count_id, admin_unlocked)
}

pub fn stock_count_close_svc(
    conn: &mut Connection,
    input: CloseStockCountInput,
    admin_unlocked: bool,
) -> AppResult<StockCountDetailDto> {
    if !admin_unlocked {
        return Err(AppError::admin_required());
    }

    let now = db::now_utc_iso(conn).map_err(|e| AppError::db("Error al obtener fecha UTC", e))?;
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|e| AppError::db("Error al iniciar cierre de conteo físico", e))?;

    ensure_count_is_open(&tx, &input.count_id)?;

    let existing_note: Option<String> = tx
        .query_row(
            "SELECT note FROM stock_count WHERE id = ?1",
            [&input.count_id],
            |r| r.get(0),
        )
        .map_err(|e| AppError::db("Error al leer nota del conteo", e))?;

    let override_note = input
        .note
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let effective_note = override_note.clone().or(existing_note);

    let items: Vec<(String, String, String, i64, i64)> = {
        let mut stmt = tx
            .prepare(
                "SELECT sci.id, sci.batch_id, b.product_id, b.quantity, sci.counted_qty
                 FROM stock_count_item sci
                 JOIN batch b ON b.id = sci.batch_id
                 WHERE sci.count_id = ?1",
            )
            .map_err(|e| AppError::db("Error al leer ítems del conteo", e))?;
        stmt.query_map([&input.count_id], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
        })
        .map_err(|e| AppError::db("Error al consultar ítems del conteo", e))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| AppError::db("Error al mapear ítems del conteo", e))?
    };

    let mov_note = effective_note
        .as_deref()
        .unwrap_or("Ajuste por conteo físico");

    for (item_id, batch_id, product_id, current_qty, counted_qty) in items {
        tx.execute(
            "UPDATE stock_count_item SET expected_qty = ?1 WHERE id = ?2",
            (current_qty, &item_id),
        )
        .map_err(|e| AppError::db("Error al actualizar snapshot de conteo", e))?;

        let delta = counted_qty - current_qty;
        if delta != 0 {
            tx.execute(
                "UPDATE batch SET quantity = ?1 WHERE id = ?2",
                (counted_qty, &batch_id),
            )
            .map_err(|e| AppError::db("Error al aplicar ajuste de conteo al lote", e))?;

            tx.execute(
                "INSERT INTO stock_movement (
                    id, product_id, batch_id, quantity_delta, reason,
                    scanner_id, reference_type, reference_id, note, created_at
                 ) VALUES (?1, ?2, ?3, ?4, 'COUNT_ADJUSTMENT', NULL, 'STOCK_COUNT', ?5, ?6, ?7)",
                (
                    db::new_id(),
                    &product_id,
                    &batch_id,
                    delta,
                    &input.count_id,
                    mov_note,
                    &now,
                ),
            )
            .map_err(|e| AppError::db("Error al registrar movimiento de conteo", e))?;
        }
    }

    tx.execute(
        "UPDATE stock_count
         SET status = 'CLOSED',
             note = ?1,
             closed_at = ?2
         WHERE id = ?3",
        (&effective_note, &now, &input.count_id),
    )
    .map_err(|e| AppError::db("Error al cerrar conteo físico", e))?;

    tx.commit()
        .map_err(|e| AppError::db("Error al confirmar cierre de conteo físico", e))?;

    load_count_detail(conn, &input.count_id, admin_unlocked)
}

pub fn stock_count_cancel_svc(
    conn: &mut Connection,
    input: CancelStockCountInput,
    admin_unlocked: bool,
) -> AppResult<StockCountDetailDto> {
    let now = db::now_utc_iso(conn).map_err(|e| AppError::db("Error al obtener fecha UTC", e))?;
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|e| AppError::db("Error al iniciar cancelación de conteo", e))?;

    ensure_count_is_open(&tx, &input.count_id)?;
    tx.execute(
        "UPDATE stock_count SET status = 'CANCELLED', closed_at = ?1 WHERE id = ?2",
        (&now, &input.count_id),
    )
    .map_err(|e| AppError::db("Error al cancelar conteo físico", e))?;

    tx.commit()
        .map_err(|e| AppError::db("Error al confirmar cancelación de conteo", e))?;

    load_count_detail(conn, &input.count_id, admin_unlocked)
}

pub fn stock_count_list_svc(
    conn: &Connection,
    admin_unlocked: bool,
) -> AppResult<Vec<StockCountSummaryDto>> {
    let mut stmt = conn
        .prepare(
            "SELECT id
             FROM stock_count
             ORDER BY started_at DESC, id DESC",
        )
        .map_err(|e| AppError::db("Error al listar conteos físicos", e))?;
    let ids = stmt
        .query_map([], |r| r.get::<_, String>(0))
        .map_err(|e| AppError::db("Error al leer conteos físicos", e))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| AppError::db("Error al mapear conteos físicos", e))?;

    let mut out = Vec::with_capacity(ids.len());
    for id in ids {
        let d = load_count_detail(conn, &id, admin_unlocked)?;
        out.push(StockCountSummaryDto {
            id: d.id,
            status: d.status,
            note: d.note,
            started_at: d.started_at,
            closed_at: d.closed_at,
            total_items: d.total_items,
            items_with_diff: d.items_with_diff,
            net_diff_cost_cents: d.net_diff_cost_cents,
        });
    }
    Ok(out)
}

pub fn stock_count_get_svc(
    conn: &Connection,
    count_id: &str,
    admin_unlocked: bool,
) -> AppResult<StockCountDetailDto> {
    load_count_detail(conn, count_id, admin_unlocked)
}

#[tauri::command]
pub fn stock_count_get_open(
    db: State<'_, Db>,
    admin: State<'_, AdminState>,
) -> AppResult<Option<StockCountDetailDto>> {
    let conn = db
        .0
        .lock()
        .map_err(|_| AppError::new("DB_ERROR", "No se pudo bloquear la base de datos."))?;
    let unlocked = admin.is_unlocked();
    let res = stock_count_get_open_svc(&conn, unlocked)?;
    if unlocked {
        admin.touch_on_success(&conn);
    }
    Ok(res)
}

#[tauri::command]
pub fn stock_count_open(
    db: State<'_, Db>,
    admin: State<'_, AdminState>,
    input: OpenStockCountInput,
) -> AppResult<StockCountDetailDto> {
    let mut conn = db
        .0
        .lock()
        .map_err(|_| AppError::new("DB_ERROR", "No se pudo bloquear la base de datos."))?;
    let unlocked = admin.is_unlocked();
    let res = stock_count_open_svc(&mut conn, input, unlocked)?;
    if unlocked {
        admin.touch_on_success(&conn);
    }
    Ok(res)
}

#[tauri::command]
pub fn stock_count_add_product(
    db: State<'_, Db>,
    admin: State<'_, AdminState>,
    input: AddProductToStockCountInput,
) -> AppResult<StockCountDetailDto> {
    let mut conn = db
        .0
        .lock()
        .map_err(|_| AppError::new("DB_ERROR", "No se pudo bloquear la base de datos."))?;
    let unlocked = admin.is_unlocked();
    let res = stock_count_add_product_svc(&mut conn, input, unlocked)?;
    if unlocked {
        admin.touch_on_success(&conn);
    }
    Ok(res)
}

#[tauri::command]
pub fn stock_count_scan_barcode(
    db: State<'_, Db>,
    admin: State<'_, AdminState>,
    input: ScanBarcodeToStockCountInput,
) -> AppResult<StockCountScanResultDto> {
    let mut conn = db
        .0
        .lock()
        .map_err(|_| AppError::new("DB_ERROR", "No se pudo bloquear la base de datos."))?;
    let unlocked = admin.is_unlocked();
    let res = stock_count_scan_barcode_svc(&mut conn, input, unlocked)?;
    if unlocked {
        admin.touch_on_success(&conn);
    }
    Ok(res)
}

#[tauri::command]
pub fn stock_count_set_item(
    db: State<'_, Db>,
    admin: State<'_, AdminState>,
    input: SetStockCountItemInput,
) -> AppResult<StockCountDetailDto> {
    let mut conn = db
        .0
        .lock()
        .map_err(|_| AppError::new("DB_ERROR", "No se pudo bloquear la base de datos."))?;
    let unlocked = admin.is_unlocked();
    let res = stock_count_set_item_svc(&mut conn, input, unlocked)?;
    if unlocked {
        admin.touch_on_success(&conn);
    }
    Ok(res)
}

#[tauri::command]
pub fn stock_count_remove_item(
    db: State<'_, Db>,
    admin: State<'_, AdminState>,
    input: RemoveStockCountItemInput,
) -> AppResult<StockCountDetailDto> {
    let mut conn = db
        .0
        .lock()
        .map_err(|_| AppError::new("DB_ERROR", "No se pudo bloquear la base de datos."))?;
    let unlocked = admin.is_unlocked();
    let res = stock_count_remove_item_svc(&mut conn, input, unlocked)?;
    if unlocked {
        admin.touch_on_success(&conn);
    }
    Ok(res)
}

#[tauri::command]
pub fn stock_count_update_note(
    db: State<'_, Db>,
    admin: State<'_, AdminState>,
    input: UpdateStockCountNoteInput,
) -> AppResult<StockCountDetailDto> {
    let mut conn = db
        .0
        .lock()
        .map_err(|_| AppError::new("DB_ERROR", "No se pudo bloquear la base de datos."))?;
    let unlocked = admin.is_unlocked();
    let res = stock_count_update_note_svc(&mut conn, input, unlocked)?;
    if unlocked {
        admin.touch_on_success(&conn);
    }
    Ok(res)
}

#[tauri::command]
pub fn stock_count_close(
    db: State<'_, Db>,
    admin: State<'_, AdminState>,
    input: CloseStockCountInput,
) -> AppResult<StockCountDetailDto> {
    admin.require_unlocked()?;
    let mut conn = db
        .0
        .lock()
        .map_err(|_| AppError::new("DB_ERROR", "No se pudo bloquear la base de datos."))?;
    let res = stock_count_close_svc(&mut conn, input, true)?;
    admin.touch_on_success(&conn);
    Ok(res)
}

#[tauri::command]
pub fn stock_count_cancel(
    db: State<'_, Db>,
    admin: State<'_, AdminState>,
    input: CancelStockCountInput,
) -> AppResult<StockCountDetailDto> {
    let mut conn = db
        .0
        .lock()
        .map_err(|_| AppError::new("DB_ERROR", "No se pudo bloquear la base de datos."))?;
    let unlocked = admin.is_unlocked();
    let res = stock_count_cancel_svc(&mut conn, input, unlocked)?;
    if unlocked {
        admin.touch_on_success(&conn);
    }
    Ok(res)
}

#[tauri::command]
pub fn stock_count_list(
    db: State<'_, Db>,
    admin: State<'_, AdminState>,
) -> AppResult<Vec<StockCountSummaryDto>> {
    let conn = db
        .0
        .lock()
        .map_err(|_| AppError::new("DB_ERROR", "No se pudo bloquear la base de datos."))?;
    let unlocked = admin.is_unlocked();
    let res = stock_count_list_svc(&conn, unlocked)?;
    if unlocked {
        admin.touch_on_success(&conn);
    }
    Ok(res)
}

#[tauri::command]
pub fn stock_count_get(
    db: State<'_, Db>,
    admin: State<'_, AdminState>,
    count_id: String,
) -> AppResult<StockCountDetailDto> {
    let conn = db
        .0
        .lock()
        .map_err(|_| AppError::new("DB_ERROR", "No se pudo bloquear la base de datos."))?;
    let unlocked = admin.is_unlocked();
    let res = stock_count_get_svc(&conn, &count_id, unlocked)?;
    if unlocked {
        admin.touch_on_success(&conn);
    }
    Ok(res)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seed(conn: &Connection) {
        let uid: String = conn
            .query_row("SELECT id FROM unit WHERE code = 'UNIT'", [], |r| r.get(0))
            .unwrap();
        conn.execute(
            "INSERT INTO product (id, name, barcode, unit_id, is_perishable, min_stock, created_at, updated_at)
             VALUES ('p1', 'Fideos', '007790100', ?1, 0, 0, '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z')",
            [&uid],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO product_presentation (id, product_id, name, units_per_pack, is_base, created_at)
             VALUES ('pr1', 'p1', 'Unidad', 1, 1, '2026-01-01T00:00:00Z')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO product (id, name, barcode, unit_id, is_perishable, min_stock, created_at, updated_at)
             VALUES ('p2', 'Aceite', '7790200', ?1, 0, 0, '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z')",
            [&uid],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO product_presentation (id, product_id, name, units_per_pack, is_base, created_at)
             VALUES ('pr2', 'p2', 'Unidad', 1, 1, '2026-01-01T00:00:00Z')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO batch (id, product_id, expiry_date, quantity, unit_cost_mcents, received_at)
             VALUES ('b1', 'p1', NULL, 10, 100_000, '2026-01-01T00:00:00Z')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO batch (id, product_id, expiry_date, quantity, unit_cost_mcents, received_at)
             VALUES ('b2', 'p2', NULL, 5, 200_000, '2026-01-01T00:00:00Z')",
            [],
        )
        .unwrap();
    }

    #[test]
    fn full_stock_count_lifecycle_handles_live_stock_change_and_admin_gate() {
        let db = Db::open_in_memory().unwrap();
        let mut conn = db.0.lock().unwrap();
        seed(&conn);

        let opened = stock_count_open_svc(
            &mut conn,
            OpenStockCountInput {
                scope: "ALL_WITH_STOCK".into(),
                note: Some("Cierre mensual".into()),
            },
            false,
        )
        .unwrap();
        assert_eq!(opened.total_items, 2);
        assert_eq!(opened.net_diff_cost_cents, None);

        // Duplicate open rejected
        assert_eq!(
            stock_count_open_svc(
                &mut conn,
                OpenStockCountInput {
                    scope: "EMPTY".into(),
                    note: None,
                },
                false,
            )
            .unwrap_err()
            .code,
            "VALIDATION_ERROR"
        );

        // Count p1 as 12 (+2 surplus) and p2 as 4 (-1 shortage)
        stock_count_set_item_svc(
            &mut conn,
            SetStockCountItemInput {
                count_id: opened.id.clone(),
                batch_id: "b1".into(),
                counted_qty: 12,
            },
            false,
        )
        .unwrap();
        stock_count_set_item_svc(
            &mut conn,
            SetStockCountItemInput {
                count_id: opened.id.clone(),
                batch_id: "b2".into(),
                counted_qty: 4,
            },
            false,
        )
        .unwrap();

        // Simulate a sale of 1 unit of p1 while count is open (live qty becomes 9)
        conn.execute("UPDATE batch SET quantity = 9 WHERE id = 'b1'", [])
            .unwrap();

        let refreshed = stock_count_get_open_svc(&conn, true).unwrap().unwrap();
        let b1 = refreshed.items.iter().find(|i| i.batch_id == "b1").unwrap();
        assert!(b1.stock_changed_since_snapshot);
        assert_eq!(b1.expected_qty, 10);
        assert_eq!(b1.current_qty, 9);
        assert_eq!(b1.diff_qty, 3); // 12 - 9

        // Close requires admin
        assert_eq!(
            stock_count_close_svc(
                &mut conn,
                CloseStockCountInput {
                    count_id: opened.id.clone(),
                    note: None,
                },
                false,
            )
            .unwrap_err()
            .code,
            "ADMIN_REQUIRED"
        );

        // Close with admin applies delta vs live current_qty
        let closed = stock_count_close_svc(
            &mut conn,
            CloseStockCountInput {
                count_id: opened.id.clone(),
                note: None,
            },
            true,
        )
        .unwrap();
        assert_eq!(closed.status, "CLOSED");
        // p1: +3 * $1 = +$3 (300); p2: -1 * $2 = -$2 (-200) -> net +100
        assert_eq!(closed.net_diff_cost_cents, Some(100));

        let q1: i64 = conn
            .query_row("SELECT quantity FROM batch WHERE id = 'b1'", [], |r| r.get(0))
            .unwrap();
        let q2: i64 = conn
            .query_row("SELECT quantity FROM batch WHERE id = 'b2'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(q1, 12);
        assert_eq!(q2, 4);

        let movs: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM stock_movement WHERE reason = 'COUNT_ADJUSTMENT' AND reference_id = ?1",
                [&opened.id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(movs, 2);
    }

    #[test]
    fn empty_count_scan_remove_and_cancel_leave_stock_untouched() {
        let db = Db::open_in_memory().unwrap();
        let mut conn = db.0.lock().unwrap();
        seed(&conn);

        let opened = stock_count_open_svc(
            &mut conn,
            OpenStockCountInput {
                scope: "EMPTY".into(),
                note: None,
            },
            false,
        )
        .unwrap();
        assert_eq!(opened.total_items, 0);

        // Scan without leading zeros matches '007790100'
        let scanned = stock_count_scan_barcode_svc(
            &mut conn,
            ScanBarcodeToStockCountInput {
                count_id: opened.id.clone(),
                barcode: "7790100".into(),
            },
            false,
        )
        .unwrap();
        assert_eq!(scanned.matched_product_id, "p1");
        assert_eq!(scanned.detail.total_items, 1);

        stock_count_set_item_svc(
            &mut conn,
            SetStockCountItemInput {
                count_id: opened.id.clone(),
                batch_id: "b1".into(),
                counted_qty: 2,
            },
            false,
        )
        .unwrap();

        // Re-scanning keeps entered counted_qty (INSERT OR IGNORE)
        let rescan = stock_count_scan_barcode_svc(
            &mut conn,
            ScanBarcodeToStockCountInput {
                count_id: opened.id.clone(),
                barcode: "007790100".into(),
            },
            false,
        )
        .unwrap();
        assert_eq!(rescan.detail.items[0].counted_qty, 2);

        let removed = stock_count_remove_item_svc(
            &mut conn,
            RemoveStockCountItemInput {
                count_id: opened.id.clone(),
                batch_id: "b1".into(),
            },
            false,
        )
        .unwrap();
        assert_eq!(removed.total_items, 0);

        let cancelled = stock_count_cancel_svc(
            &mut conn,
            CancelStockCountInput {
                count_id: opened.id,
            },
            false,
        )
        .unwrap();
        assert_eq!(cancelled.status, "CANCELLED");

        let q1: i64 = conn
            .query_row("SELECT quantity FROM batch WHERE id = 'b1'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(q1, 10);
    }
}
