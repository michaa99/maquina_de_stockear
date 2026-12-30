pub mod pricing;

use rusqlite::{Connection, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::admin::AdminState;
use crate::db::{self, AppPaths, Db};
use crate::error::{AppError, AppResult};
use crate::presentations;
use crate::units;
use crate::util;

pub const MAX_SALE_PRICE_CENTS: i64 = 10_000_000_000;

pub fn get_expiry_alert_days(conn: &Connection) -> i64 {
    conn.query_row(
        "SELECT value FROM app_config WHERE key = 'expiry_alert_days'",
        [],
        |r| r.get::<_, String>(0),
    )
    .optional()
    .ok()
    .flatten()
    .and_then(|v| v.trim().parse::<i64>().ok())
    .filter(|&d| (1..=365).contains(&d))
    .unwrap_or(14)
}

pub fn get_low_margin_pct(conn: &Connection) -> f64 {
    conn.query_row(
        "SELECT value FROM app_config WHERE key = 'low_margin_pct'",
        [],
        |r| r.get::<_, String>(0),
    )
    .optional()
    .ok()
    .flatten()
    .and_then(|v| v.trim().parse::<f64>().ok())
    .filter(|v| v.is_finite() && *v >= 0.0)
    .unwrap_or(10.0)
}

pub fn compute_presentation_cost_cents(
    unit_cost_mcents: i64,
    unit_scale: i64,
    units_per_pack: i64,
) -> i64 {
    let base_units = if unit_scale > 1 {
        unit_scale.max(1)
    } else {
        units_per_pack.max(1)
    };
    util::compute_slice_cost_cents(base_units, unit_cost_mcents)
}

pub fn compute_margin_pct(sale_price_cents: i64, cost_cents: i64) -> Option<f64> {
    if sale_price_cents <= 0 {
        return None;
    }
    let raw = ((sale_price_cents - cost_cents) as f64 / (sale_price_cents as f64)) * 100.0;
    Some((raw * 10.0).round() / 10.0)
}

pub fn margin_status(margin_pct: f64, low_margin_pct: f64) -> String {
    if margin_pct < 0.0 {
        "NEGATIVE".to_string()
    } else if margin_pct < low_margin_pct {
        "LOW".to_string()
    } else {
        "OK".to_string()
    }
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ProductListFilter {
    pub query: Option<String>,
    /// `"ALL"` | `"LOW_STOCK"` | `"OUT_OF_STOCK"` | `"PERISHABLE"` | `"EXPIRING_SOON"`
    pub stock_filter: Option<String>,
    /// `"NAME_ASC"` | `"NAME_DESC"` | `"STOCK_ASC"` | `"STOCK_DESC"` | `"PRICE_ASC"` | `"PRICE_DESC"` | `"MARGIN_ASC"` | `"MARGIN_DESC"`
    pub sort: Option<String>,
    pub page: Option<u32>,
    pub page_size: Option<u32>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProductPresentationListDto {
    pub id: String,
    pub name: String,
    pub units_per_pack: i64,
    pub barcode: Option<String>,
    pub is_base: bool,
    pub sale_price_cents: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost_cents: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub margin_pct: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub margin_status: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProductListItemDto {
    pub id: String,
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
    pub base_sale_price_cents: Option<i64>,
    pub presentations_count: i64,
    pub image_preview_path: Option<String>,
    pub is_low_stock: bool,
    pub is_out_of_stock: bool,
    pub is_expiring_soon: bool,
    pub nearest_expiry_date: Option<String>,
    pub matched_presentation_id: Option<String>,
    pub presentations: Vec<ProductPresentationListDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base_cost_cents: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base_margin_pct: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base_margin_status: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost_is_estimated: Option<bool>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProductListResultDto {
    pub items: Vec<ProductListItemDto>,
    pub total_count: usize,
    pub page: u32,
    pub page_size: u32,
    pub matched_presentation_id: Option<String>,
    pub expiry_alert_days: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub low_margin_pct: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SalePriceHistoryDto {
    pub id: String,
    pub price_cents: i64,
    pub start_date: String,
    pub end_date: Option<String>,
    pub purchase_id: Option<String>,
    pub purchase_date: Option<String>,
    pub document_number: Option<String>,
    pub adjustment_id: Option<String>,
    pub adjustment_description: Option<String>,
    /// `"INITIAL"` | `"PURCHASE"` | `"MANUAL"` | `"BULK"`
    pub origin_kind: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProductPresentationDetailDto {
    pub id: String,
    pub product_id: String,
    pub name: String,
    pub units_per_pack: i64,
    pub barcode: Option<String>,
    pub is_base: bool,
    pub sale_price_cents: Option<i64>,
    pub is_used: bool,
    pub sale_price_history: Vec<SalePriceHistoryDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost_cents: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub margin_pct: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub margin_status: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProductBatchDto {
    pub id: String,
    pub expiry_date: Option<String>,
    pub quantity: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unit_cost_mcents: Option<i64>,
    pub received_at: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProductCostHistoryDto {
    pub id: String,
    pub unit_cost_mcents: i64,
    pub start_date: String,
    pub end_date: Option<String>,
    pub purchase_id: Option<String>,
    pub purchase_date: Option<String>,
    pub document_number: Option<String>,
    pub supplier_name: Option<String>,
    pub is_system_supplier: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProductDetailDto {
    pub id: String,
    pub name: String,
    pub brand: Option<String>,
    pub description: Option<String>,
    pub barcode: Option<String>,
    pub unit_id: String,
    pub unit_code: String,
    pub unit_name: String,
    pub unit_symbol: String,
    pub unit_scale: i64,
    pub is_perishable: bool,
    pub min_stock: i64,
    pub stock_quantity: i64,
    pub image_preview_path: Option<String>,
    pub has_stock_movements: bool,
    pub has_batches: bool,
    pub can_edit_unit: bool,
    pub can_edit_perishable: bool,
    pub can_archive: bool,
    pub presentations: Vec<ProductPresentationDetailDto>,
    pub batches: Vec<ProductBatchDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unit_cost_mcents: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost_is_estimated: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub low_margin_pct: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost_history: Option<Vec<ProductCostHistoryDto>>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateProductInput {
    pub name: String,
    #[serde(default)]
    pub brand: Option<String>,
    pub description: Option<String>,
    pub min_stock: i64,
    pub barcode: Option<String>,
    pub unit_id: String,
    pub is_perishable: bool,
}

pub fn list_products_svc(
    conn: &Connection,
    app_paths: &AppPaths,
    filter: ProductListFilter,
    admin_unlocked: bool,
) -> AppResult<ProductListResultDto> {
    let sort_key = filter.sort.as_deref().unwrap_or("NAME_ASC").trim();
    if matches!(sort_key, "MARGIN_ASC" | "MARGIN_DESC") && !admin_unlocked {
        return Err(AppError::admin_required());
    }

    let stock_filter_key = filter.stock_filter.as_deref().unwrap_or("ALL").trim();
    let q_trimmed = filter.query.as_deref().unwrap_or("").trim();
    let q_text = util::normalize_search_text(q_trimmed);
    let q_norm_bc = util::normalize_barcode(q_trimmed);

    let page = filter.page.unwrap_or(1).max(1);
    let page_size = filter.page_size.unwrap_or(50).clamp(1, 100_000);

    let expiry_alert_days = get_expiry_alert_days(conn);
    let low_margin_pct = get_low_margin_pct(conn);
    let expiry_cutoff: String = conn
        .query_row(
            "SELECT date('now', 'localtime', ?1)",
            [format!("+{expiry_alert_days} days")],
            |r| r.get(0),
        )
        .map_err(|e| AppError::db("Error al calcular fecha límite de vencimiento", e))?;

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
                    COALESCE(vs.quantity, 0) AS stock_quantity,
                    p.image_path,
                    (
                        SELECT MIN(b.expiry_date)
                        FROM batch b
                        WHERE b.product_id = p.id
                          AND b.quantity > 0
                          AND b.expiry_date IS NOT NULL
                    ) AS nearest_expiry_date
             FROM product p
             JOIN unit u ON u.id = p.unit_id
             LEFT JOIN v_stock vs ON vs.product_id = p.id
             WHERE p.is_deleted = 0
             ORDER BY p.name ASC",
        )
        .map_err(|e| AppError::db("Error al listar productos", e))?;

    struct RawProd {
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
        stock_quantity: i64,
        image_path: Option<String>,
        nearest_expiry_date: Option<String>,
    }

    let raw_products = prod_stmt
        .query_map([], |r| {
            Ok(RawProd {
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
                stock_quantity: r.get(10)?,
                image_path: r.get(11)?,
                nearest_expiry_date: r.get(12)?,
            })
        })
        .map_err(|e| AppError::db("Error al leer productos", e))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| AppError::db("Error al mapear productos", e))?;

    let mut pres_stmt = conn
        .prepare(
            "SELECT pp.id,
                    pp.product_id,
                    pp.name,
                    pp.units_per_pack,
                    pp.barcode,
                    pp.is_base,
                    sp.price_cents
             FROM product_presentation pp
             JOIN product p ON p.id = pp.product_id
             LEFT JOIN sale_price sp ON sp.presentation_id = pp.id AND sp.end_date IS NULL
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
        sale_price_cents: Option<i64>,
    }

    let all_pres = pres_stmt
        .query_map([], |r| {
            Ok(RawPres {
                id: r.get(0)?,
                product_id: r.get(1)?,
                name: r.get(2)?,
                units_per_pack: r.get(3)?,
                barcode: r.get(4)?,
                is_base: r.get::<_, i64>(5)? == 1,
                sale_price_cents: r.get(6)?,
            })
        })
        .map_err(|e| AppError::db("Error al leer presentaciones", e))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| AppError::db("Error al mapear presentaciones", e))?;

    let mut pres_by_product: std::collections::HashMap<String, Vec<RawPres>> =
        std::collections::HashMap::new();
    for pr in all_pres {
        pres_by_product
            .entry(pr.product_id.clone())
            .or_default()
            .push(pr);
    }

    // Load active purchase_price ONLY when admin_unlocked is true.
    let mut cost_by_product: std::collections::HashMap<String, (i64, bool)> =
        std::collections::HashMap::new();
    if admin_unlocked {
        let mut cost_stmt = conn
            .prepare(
                "SELECT pp.product_id, pp.unit_cost_mcents, COALESCE(sup.is_system, 0)
                 FROM purchase_price pp
                 LEFT JOIN purchase pur ON pur.id = pp.purchase_id
                 LEFT JOIN supplier sup ON sup.id = pur.supplier_id
                 WHERE pp.end_date IS NULL",
            )
            .map_err(|e| AppError::db("Error al consultar costos vigentes", e))?;
        let cost_rows = cost_stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, i64>(2)? == 1,
                ))
            })
            .map_err(|e| AppError::db("Error al leer costos vigentes", e))?;
        for row in cost_rows {
            let (pid, mcents, from_sys) =
                row.map_err(|e| AppError::db("Error al mapear costo vigente", e))?;
            cost_by_product.insert(pid, (mcents, from_sys));
        }
    }

    let mut filtered_items = Vec::new();
    for p in raw_products {
        let prod_presentations = pres_by_product.remove(&p.id).unwrap_or_default();

        // Check query match (name, brand, product barcode, or presentation barcode)
        let mut matched_pres_id: Option<String> = None;
        if !q_trimmed.is_empty() {
            let name_match = util::normalize_search_text(&p.name).contains(&q_text);
            let brand_match = p
                .brand
                .as_deref()
                .is_some_and(|b| util::normalize_search_text(b).contains(&q_text));
            let prod_bc_match = p.barcode.as_deref().is_some_and(|bc| {
                let bt = bc.trim();
                let bn = util::normalize_barcode(bt);
                bt.contains(q_trimmed) || (!q_norm_bc.is_empty() && bn == q_norm_bc)
            });

            // Check presentation barcodes even if name/brand matched, so exact scan highlights pres
            let mut exact_pres_match: Option<String> = None;
            let mut partial_pres_match: Option<String> = None;
            for pr in &prod_presentations {
                if let Some(ref pbc) = pr.barcode {
                    let pt = pbc.trim();
                    let pn = util::normalize_barcode(pt);
                    if pt == q_trimmed || (!q_norm_bc.is_empty() && pn == q_norm_bc) {
                        exact_pres_match = Some(pr.id.clone());
                        break;
                    } else if pt.contains(q_trimmed) && partial_pres_match.is_none() {
                        partial_pres_match = Some(pr.id.clone());
                    }
                }
            }
            matched_pres_id = exact_pres_match.or(partial_pres_match);

            if !name_match && !brand_match && !prod_bc_match && matched_pres_id.is_none() {
                continue;
            }
        }

        let is_out_of_stock = p.stock_quantity == 0;
        let is_low_stock = p.min_stock > 0 && p.stock_quantity <= p.min_stock;
        let is_expiring_soon = p.is_perishable
            && p.nearest_expiry_date
                .as_deref()
                .is_some_and(|d| d <= expiry_cutoff.as_str());

        let passes_stock_filter = match stock_filter_key {
            "OUT_OF_STOCK" => is_out_of_stock,
            "LOW_STOCK" => is_low_stock,
            "PERISHABLE" => p.is_perishable,
            "EXPIRING_SOON" => is_expiring_soon,
            _ => true,
        };
        if !passes_stock_filter {
            continue;
        }

        let active_cost = if admin_unlocked {
            cost_by_product.get(&p.id).copied()
        } else {
            None
        };

        let mut pres_dtos = Vec::with_capacity(prod_presentations.len());
        let mut base_sale_price_cents: Option<i64> = None;
        let mut base_cost_cents: Option<i64> = None;
        let mut base_margin_pct: Option<f64> = None;
        let mut base_margin_status: Option<String> = None;

        for pr in prod_presentations {
            let (cc, mp, ms) = if admin_unlocked {
                if let Some((mcents, _)) = active_cost {
                    let pres_cost =
                        compute_presentation_cost_cents(mcents, p.unit_scale, pr.units_per_pack);
                    let pres_margin = pr
                        .sale_price_cents
                        .and_then(|sp| compute_margin_pct(sp, pres_cost));
                    let pres_status = pres_margin.map(|m| margin_status(m, low_margin_pct));
                    (Some(pres_cost), pres_margin, pres_status)
                } else {
                    (None, None, None)
                }
            } else {
                (None, None, None)
            };

            if pr.is_base {
                base_sale_price_cents = pr.sale_price_cents;
                if admin_unlocked {
                    base_cost_cents = cc;
                    base_margin_pct = mp;
                    base_margin_status = ms.clone();
                }
            }

            pres_dtos.push(ProductPresentationListDto {
                id: pr.id,
                name: pr.name,
                units_per_pack: pr.units_per_pack,
                barcode: pr.barcode,
                is_base: pr.is_base,
                sale_price_cents: pr.sale_price_cents,
                cost_cents: cc,
                margin_pct: mp,
                margin_status: ms,
            });
        }

        let presentations_count = pres_dtos.len() as i64;
        filtered_items.push(ProductListItemDto {
            id: p.id,
            name: p.name,
            brand: p.brand,
            barcode: p.barcode,
            unit_id: p.unit_id,
            unit_code: p.unit_code,
            unit_symbol: p.unit_symbol,
            unit_scale: p.unit_scale,
            is_perishable: p.is_perishable,
            min_stock: p.min_stock,
            stock_quantity: p.stock_quantity,
            base_sale_price_cents,
            presentations_count,
            image_preview_path: app_paths.resolve_product_image(p.image_path.as_deref()),
            is_low_stock,
            is_out_of_stock,
            is_expiring_soon,
            nearest_expiry_date: p.nearest_expiry_date,
            matched_presentation_id: matched_pres_id,
            presentations: pres_dtos,
            base_cost_cents,
            base_margin_pct,
            base_margin_status,
            cost_is_estimated: if admin_unlocked {
                active_cost.map(|(_, from_sys)| from_sys)
            } else {
                None
            },
        });
    }

    // Sort results
    match sort_key {
        "NAME_DESC" => filtered_items.sort_by(|a, b| {
            b.name
                .to_lowercase()
                .cmp(&a.name.to_lowercase())
                .then_with(|| a.id.cmp(&b.id))
        }),
        "STOCK_ASC" => filtered_items.sort_by(|a, b| {
            a.stock_quantity
                .cmp(&b.stock_quantity)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        }),
        "STOCK_DESC" => filtered_items.sort_by(|a, b| {
            b.stock_quantity
                .cmp(&a.stock_quantity)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        }),
        "PRICE_ASC" => filtered_items.sort_by(|a, b| {
            match (a.base_sale_price_cents, b.base_sale_price_cents) {
                (Some(pa), Some(pb)) => pa.cmp(&pb),
                (Some(_), None) => std::cmp::Ordering::Less,
                (None, Some(_)) => std::cmp::Ordering::Greater,
                (None, None) => std::cmp::Ordering::Equal,
            }
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        }),
        "PRICE_DESC" => filtered_items.sort_by(|a, b| {
            match (a.base_sale_price_cents, b.base_sale_price_cents) {
                (Some(pa), Some(pb)) => pb.cmp(&pa),
                (Some(_), None) => std::cmp::Ordering::Less,
                (None, Some(_)) => std::cmp::Ordering::Greater,
                (None, None) => std::cmp::Ordering::Equal,
            }
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        }),
        "MARGIN_ASC" => filtered_items.sort_by(|a, b| {
            match (a.base_margin_pct, b.base_margin_pct) {
                (Some(ma), Some(mb)) => ma.total_cmp(&mb),
                (Some(_), None) => std::cmp::Ordering::Less,
                (None, Some(_)) => std::cmp::Ordering::Greater,
                (None, None) => std::cmp::Ordering::Equal,
            }
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        }),
        "MARGIN_DESC" => filtered_items.sort_by(|a, b| {
            match (a.base_margin_pct, b.base_margin_pct) {
                (Some(ma), Some(mb)) => mb.total_cmp(&ma),
                (Some(_), None) => std::cmp::Ordering::Less,
                (None, Some(_)) => std::cmp::Ordering::Greater,
                (None, None) => std::cmp::Ordering::Equal,
            }
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        }),
        _ => filtered_items.sort_by(|a, b| {
            a.name
                .to_lowercase()
                .cmp(&b.name.to_lowercase())
                .then_with(|| a.id.cmp(&b.id))
        }),
    }

    let matched_presentation_id = if filtered_items.len() == 1 {
        filtered_items[0].matched_presentation_id.clone()
    } else {
        None
    };

    let total_count = filtered_items.len();
    let start = ((page - 1) as usize).saturating_mul(page_size as usize);
    let items = if start >= total_count {
        Vec::new()
    } else {
        let end = (start + page_size as usize).min(total_count);
        filtered_items[start..end].to_vec()
    };

    Ok(ProductListResultDto {
        items,
        total_count,
        page,
        page_size,
        matched_presentation_id,
        expiry_alert_days,
        low_margin_pct: if admin_unlocked {
            Some(low_margin_pct)
        } else {
            None
        },
    })
}

pub fn get_product_cost_history_svc(
    conn: &Connection,
    product_id: &str,
    admin_unlocked: bool,
) -> AppResult<Vec<ProductCostHistoryDto>> {
    if !admin_unlocked {
        return Err(AppError::admin_required());
    }
    let exists: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM product WHERE id = ?1 AND is_deleted = 0)",
            [product_id],
            |r| r.get(0),
        )
        .map_err(|e| AppError::db("Error al verificar producto", e))?;
    if !exists {
        return Err(AppError::validation("El producto indicado no existe."));
    }

    let mut cost_stmt = conn
        .prepare(
            "SELECT pp.id, pp.unit_cost_mcents, pp.start_date, pp.end_date,
                    pp.purchase_id, pur.purchase_date, pur.document_number,
                    sup.name, COALESCE(sup.is_system, 0)
             FROM purchase_price pp
             LEFT JOIN purchase pur ON pur.id = pp.purchase_id
             LEFT JOIN supplier sup ON sup.id = pur.supplier_id
             WHERE pp.product_id = ?1
             ORDER BY pp.start_date DESC, pp.rowid DESC",
        )
        .map_err(|e| AppError::db("Error al consultar historial de costos", e))?;

    let rows = cost_stmt
        .query_map([product_id], |r| {
            Ok(ProductCostHistoryDto {
                id: r.get(0)?,
                unit_cost_mcents: r.get(1)?,
                start_date: r.get(2)?,
                end_date: r.get(3)?,
                purchase_id: r.get(4)?,
                purchase_date: r.get(5)?,
                document_number: r.get(6)?,
                supplier_name: r.get(7)?,
                is_system_supplier: r.get::<_, i64>(8)? == 1,
            })
        })
        .map_err(|e| AppError::db("Error al leer historial de costos", e))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| AppError::db("Error al mapear historial de costos", e))?;

    Ok(rows)
}

pub fn get_product_svc(
    conn: &Connection,
    app_paths: &AppPaths,
    product_id: &str,
    admin_unlocked: bool,
) -> AppResult<ProductDetailDto> {
    let row = conn
        .query_row(
            "SELECT p.id, p.name, p.brand, p.description, p.barcode, p.unit_id,
                    u.code, u.name, u.symbol, u.scale,
                    p.is_perishable, p.min_stock, p.image_path,
                    COALESCE((SELECT SUM(b.quantity) FROM batch b WHERE b.product_id = p.id), 0),
                    EXISTS(SELECT 1 FROM stock_movement sm WHERE sm.product_id = p.id),
                    EXISTS(SELECT 1 FROM batch b2 WHERE b2.product_id = p.id)
             FROM product p
             JOIN unit u ON u.id = p.unit_id
             WHERE p.id = ?1 AND p.is_deleted = 0",
            [product_id],
            |r| {
                let rel_img: Option<String> = r.get(12)?;
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, Option<String>>(2)?,
                    r.get::<_, Option<String>>(3)?,
                    r.get::<_, Option<String>>(4)?,
                    r.get::<_, String>(5)?,
                    r.get::<_, String>(6)?,
                    r.get::<_, String>(7)?,
                    r.get::<_, String>(8)?,
                    r.get::<_, i64>(9)?,
                    r.get::<_, i64>(10)? == 1,
                    r.get::<_, i64>(11)?,
                    app_paths.resolve_product_image(rel_img.as_deref()),
                    r.get::<_, i64>(13)?,
                    r.get::<_, i64>(14)? == 1,
                    r.get::<_, i64>(15)? == 1,
                ))
            },
        )
        .optional()
        .map_err(|e| AppError::db("Error al cargar producto", e))?
        .ok_or_else(|| AppError::validation("El producto indicado no existe."))?;

    let unit_scale = row.9;

    // Fetch current cost and full cost history ONLY when admin_unlocked is true.
    let (active_cost_info, cost_history, low_margin_pct_opt) = if admin_unlocked {
        let active: Option<(i64, bool)> = conn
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
        let hist = get_product_cost_history_svc(conn, product_id, true)?;
        (active, Some(hist), Some(get_low_margin_pct(conn)))
    } else {
        (None, None, None)
    };

    let mut pres_stmt = conn
        .prepare(
            "SELECT pp.id,
                    pp.product_id,
                    pp.name,
                    pp.units_per_pack,
                    pp.barcode,
                    pp.is_base,
                    sp.price_cents,
                    (
                        EXISTS(SELECT 1 FROM purchase_item pi WHERE pi.presentation_id = pp.id)
                        OR EXISTS(SELECT 1 FROM sale_item si WHERE si.presentation_id = pp.id)
                    ) AS is_used
             FROM product_presentation pp
             LEFT JOIN sale_price sp ON sp.presentation_id = pp.id AND sp.end_date IS NULL
             WHERE pp.product_id = ?1 AND pp.is_deleted = 0
             ORDER BY pp.is_base DESC, pp.units_per_pack ASC, pp.name ASC",
        )
        .map_err(|e| AppError::db("Error al consultar presentaciones del producto", e))?;

    let raw_presentations = pres_stmt
        .query_map([product_id], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, i64>(3)?,
                r.get::<_, Option<String>>(4)?,
                r.get::<_, i64>(5)? == 1,
                r.get::<_, Option<i64>>(6)?,
                r.get::<_, i64>(7)? == 1,
            ))
        })
        .map_err(|e| AppError::db("Error al leer presentaciones del producto", e))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| AppError::db("Error al mapear presentaciones del producto", e))?;

    let mut sp_hist_stmt = conn
        .prepare(
            "SELECT sp.id, sp.price_cents, sp.start_date, sp.end_date,
                    sp.purchase_id, pur.purchase_date, pur.document_number,
                    sp.adjustment_id, pa.description, sp.source
             FROM sale_price sp
             LEFT JOIN purchase pur ON pur.id = sp.purchase_id
             LEFT JOIN price_adjustment pa ON pa.id = sp.adjustment_id
             WHERE sp.presentation_id = ?1
             ORDER BY sp.start_date DESC, sp.rowid DESC",
        )
        .map_err(|e| AppError::db("Error al consultar historial de precios de venta", e))?;

    let mut presentations = Vec::with_capacity(raw_presentations.len());
    for (id, pid, pname, upp, pbc, is_base, sp_cents, is_used) in raw_presentations {
        let history = sp_hist_stmt
            .query_map([&id], |r| {
                let pur_id: Option<String> = r.get(4)?;
                let adj_id: Option<String> = r.get(7)?;
                let src: String = r.get(9)?;
                Ok(SalePriceHistoryDto {
                    id: r.get(0)?,
                    price_cents: r.get(1)?,
                    start_date: r.get(2)?,
                    end_date: r.get(3)?,
                    purchase_id: pur_id,
                    purchase_date: r.get(5)?,
                    document_number: r.get(6)?,
                    adjustment_id: adj_id,
                    adjustment_description: r.get(8)?,
                    origin_kind: src,
                })
            })
            .map_err(|e| AppError::db("Error al leer historial de precios de venta", e))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| AppError::db("Error al mapear historial de precios de venta", e))?;

        let (cost_cents, margin_pct, margin_status_val) = if admin_unlocked {
            if let (Some((mcents, _)), Some(low_pct)) = (active_cost_info, low_margin_pct_opt) {
                let cc = compute_presentation_cost_cents(mcents, unit_scale, upp);
                let mp = sp_cents.and_then(|sp| compute_margin_pct(sp, cc));
                let ms = mp.map(|m| margin_status(m, low_pct));
                (Some(cc), mp, ms)
            } else {
                (None, None, None)
            }
        } else {
            (None, None, None)
        };

        presentations.push(ProductPresentationDetailDto {
            id,
            product_id: pid,
            name: pname,
            units_per_pack: upp,
            barcode: pbc,
            is_base,
            sale_price_cents: sp_cents,
            is_used,
            sale_price_history: history,
            cost_cents,
            margin_pct,
            margin_status: margin_status_val,
        });
    }

    let mut batch_stmt = conn
        .prepare(
            "SELECT id, expiry_date, quantity, unit_cost_mcents, received_at
             FROM batch
             WHERE product_id = ?1 AND quantity > 0
             ORDER BY expiry_date IS NULL ASC, expiry_date ASC, received_at ASC",
        )
        .map_err(|e| AppError::db("Error al consultar lotes del producto", e))?;

    let batches = batch_stmt
        .query_map([product_id], |r| {
            let raw_mcents: i64 = r.get(3)?;
            Ok(ProductBatchDto {
                id: r.get(0)?,
                expiry_date: r.get(1)?,
                quantity: r.get(2)?,
                unit_cost_mcents: if admin_unlocked {
                    Some(raw_mcents)
                } else {
                    None
                },
                received_at: r.get(4)?,
            })
        })
        .map_err(|e| AppError::db("Error al leer lotes del producto", e))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| AppError::db("Error al mapear lotes del producto", e))?;

    let has_stock_movements = row.14;
    let has_batches = row.15;
    let stock_quantity = row.13;

    Ok(ProductDetailDto {
        id: row.0,
        name: row.1,
        brand: row.2,
        description: row.3,
        barcode: row.4,
        unit_id: row.5,
        unit_code: row.6,
        unit_name: row.7,
        unit_symbol: row.8,
        unit_scale: row.9,
        is_perishable: row.10,
        min_stock: row.11,
        stock_quantity,
        image_preview_path: row.12,
        has_stock_movements,
        has_batches,
        can_edit_unit: !has_stock_movements,
        can_edit_perishable: !has_batches,
        can_archive: stock_quantity == 0,
        presentations,
        batches,
        unit_cost_mcents: active_cost_info.map(|(m, _)| m),
        cost_is_estimated: active_cost_info.map(|(_, sys)| sys),
        low_margin_pct: low_margin_pct_opt,
        cost_history,
    })
}

pub fn update_product_svc(
    conn: &mut Connection,
    app_paths: &AppPaths,
    product_id: &str,
    input: UpdateProductInput,
    admin_unlocked: bool,
) -> AppResult<ProductDetailDto> {
    let name = input.name.trim().to_string();
    if name.is_empty() {
        return Err(AppError::validation(
            "El nombre del producto es obligatorio.",
        ));
    }
    if input.min_stock < 0 {
        return Err(AppError::invalid_quantity(
            "El stock mínimo no puede ser negativo.",
        ));
    }
    let brand = input
        .brand
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let description = input
        .description
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let barcode = presentations::normalize_optional_barcode(input.barcode.as_deref());

    let current: Option<(String, bool, bool, bool)> = conn
        .query_row(
            "SELECT p.unit_id,
                    p.is_perishable,
                    EXISTS(SELECT 1 FROM stock_movement sm WHERE sm.product_id = p.id),
                    EXISTS(SELECT 1 FROM batch b WHERE b.product_id = p.id)
             FROM product p
             WHERE p.id = ?1 AND p.is_deleted = 0",
            [product_id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, i64>(1)? == 1,
                    r.get::<_, i64>(2)? == 1,
                    r.get::<_, i64>(3)? == 1,
                ))
            },
        )
        .optional()
        .map_err(|e| AppError::db("Error al verificar producto", e))?;

    let (cur_unit_id, cur_perishable, has_movements, has_batches) =
        current.ok_or_else(|| AppError::validation("El producto indicado no existe."))?;

    let target_unit = units::find_unit_by_id_svc(conn, &input.unit_id)?;
    if target_unit.id != cur_unit_id {
        if has_movements {
            return Err(AppError::validation(
                "No se puede cambiar la unidad de medida porque el producto ya tiene movimientos de stock.",
            ));
        }
        if target_unit.scale > 1 {
            let has_extra_pres: bool = conn
                .query_row(
                    "SELECT EXISTS(
                        SELECT 1 FROM product_presentation
                        WHERE product_id = ?1 AND is_base = 0 AND is_deleted = 0
                     )",
                    [product_id],
                    |r| r.get(0),
                )
                .map_err(|e| AppError::db("Error al verificar presentaciones", e))?;
            if has_extra_pres {
                return Err(AppError::validation(
                    "No se puede cambiar a kg/litro mientras tenga presentaciones adicionales activas.",
                ));
            }
        }
    }

    if input.is_perishable != cur_perishable && has_batches {
        return Err(AppError::perishable_locked());
    }

    if let Some(ref bc) = barcode {
        presentations::check_barcode_available_excluding(conn, bc, Some(product_id), None)?;
    }

    let now = db::now_utc_iso(conn).map_err(|e| AppError::db("Error al obtener fecha UTC", e))?;
    conn.execute(
        "UPDATE product
         SET name = ?1,
             brand = ?2,
             description = ?3,
             min_stock = ?4,
             barcode = ?5,
             unit_id = ?6,
             is_perishable = ?7,
             updated_at = ?8
         WHERE id = ?9",
        (
            &name,
            &brand,
            &description,
            input.min_stock,
            &barcode,
            &target_unit.id,
            if input.is_perishable { 1 } else { 0 },
            &now,
            product_id,
        ),
    )
    .map_err(|e| AppError::db("Error al actualizar producto", e))?;

    get_product_svc(conn, app_paths, product_id, admin_unlocked)
}

pub fn archive_product_svc(conn: &mut Connection, product_id: &str) -> AppResult<()> {
    let exists: Option<i64> = conn
        .query_row(
            "SELECT COALESCE((SELECT SUM(b.quantity) FROM batch b WHERE b.product_id = p.id), 0)
             FROM product p
             WHERE p.id = ?1 AND p.is_deleted = 0",
            [product_id],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| AppError::db("Error al consultar stock del producto", e))?;

    let stock = exists.ok_or_else(|| AppError::validation("El producto indicado no existe."))?;
    if stock > 0 {
        return Err(AppError::product_has_stock(stock));
    }

    let now = db::now_utc_iso(conn).map_err(|e| AppError::db("Error al obtener fecha UTC", e))?;
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|e| AppError::db("Error al iniciar transacción de archivado", e))?;

    tx.execute(
        "UPDATE product_presentation SET is_deleted = 1 WHERE product_id = ?1 AND is_deleted = 0",
        [product_id],
    )
    .map_err(|e| AppError::db("Error al archivar presentaciones del producto", e))?;

    tx.execute(
        "UPDATE product SET is_deleted = 1, updated_at = ?1 WHERE id = ?2",
        (&now, product_id),
    )
    .map_err(|e| AppError::db("Error al archivar producto", e))?;

    tx.commit()
        .map_err(|e| AppError::db("Error al confirmar archivado de producto", e))?;
    Ok(())
}

#[tauri::command]
pub fn product_list(
    db: State<'_, Db>,
    app_paths: State<'_, AppPaths>,
    admin: State<'_, AdminState>,
    filter: ProductListFilter,
) -> AppResult<ProductListResultDto> {
    let conn = db
        .0
        .lock()
        .map_err(|_| AppError::new("DB_ERROR", "No se pudo bloquear la base de datos."))?;
    let unlocked = admin.is_unlocked();
    let res = list_products_svc(&conn, &app_paths, filter, unlocked)?;
    if unlocked {
        admin.touch_on_success(&conn);
    }
    Ok(res)
}

#[tauri::command]
pub fn product_get(
    db: State<'_, Db>,
    app_paths: State<'_, AppPaths>,
    admin: State<'_, AdminState>,
    product_id: String,
) -> AppResult<ProductDetailDto> {
    let conn = db
        .0
        .lock()
        .map_err(|_| AppError::new("DB_ERROR", "No se pudo bloquear la base de datos."))?;
    let unlocked = admin.is_unlocked();
    let res = get_product_svc(&conn, &app_paths, &product_id, unlocked)?;
    if unlocked {
        admin.touch_on_success(&conn);
    }
    Ok(res)
}

#[tauri::command]
pub fn product_cost_history(
    db: State<'_, Db>,
    admin: State<'_, AdminState>,
    product_id: String,
) -> AppResult<Vec<ProductCostHistoryDto>> {
    admin.require_unlocked()?;
    let conn = db
        .0
        .lock()
        .map_err(|_| AppError::new("DB_ERROR", "No se pudo bloquear la base de datos."))?;
    let res = get_product_cost_history_svc(&conn, &product_id, true)?;
    admin.touch_on_success(&conn);
    Ok(res)
}

#[tauri::command]
pub fn product_update(
    db: State<'_, Db>,
    app_paths: State<'_, AppPaths>,
    admin: State<'_, AdminState>,
    product_id: String,
    input: UpdateProductInput,
) -> AppResult<ProductDetailDto> {
    let mut conn = db
        .0
        .lock()
        .map_err(|_| AppError::new("DB_ERROR", "No se pudo bloquear la base de datos."))?;
    let unlocked = admin.is_unlocked();
    let res = update_product_svc(&mut conn, &app_paths, &product_id, input, unlocked)?;
    if unlocked {
        admin.touch_on_success(&conn);
    }
    Ok(res)
}

#[tauri::command]
pub fn product_archive(db: State<'_, Db>, product_id: String) -> AppResult<()> {
    let mut conn = db
        .0
        .lock()
        .map_err(|_| AppError::new("DB_ERROR", "No se pudo bloquear la base de datos."))?;
    archive_product_svc(&mut conn, &product_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::{self, CatalogDb};
    use crate::db::{self, Db};
    use crate::presentations::{
        archive_presentation_svc, create_presentation_svc, update_presentation_svc,
        CreatePresentationInput, UpdatePresentationInput,
    };
    use crate::products::pricing::{
        compute_adjusted_price_cents, price_adjust_apply_svc, price_adjust_list_svc,
        price_adjust_preview_svc, price_adjust_undo_svc, price_update_svc, BulkScopeInput,
        RoundingInput,
    };
    use crate::purchases::confirm::confirm_purchase_svc;
    use crate::purchases::draft::{
        add_draft_item_svc, open_draft_svc, update_draft_header_svc, AddDraftItemInput,
        NewProductInput, NewProductPresentationInput, UpdateDraftHeaderInput,
    };
    use crate::purchases::history::cancel_purchase_svc;
    use crate::suppliers::{create_supplier_svc, list_suppliers_svc, CreateSupplierInput};
    use crate::units;

    fn test_paths(tag: &str) -> (std::path::PathBuf, AppPaths) {
        let root = std::env::temp_dir().join(format!("ms_prod_{tag}_{}", db::new_id()));
        (root.clone(), AppPaths::from_app_data_dir(root))
    }

    #[test]
    fn presentation_edit_locking_sale_price_history_and_cross_barcode_work() {
        let db = Db::open_in_memory().unwrap();
        let mut conn = db.0.lock().unwrap();
        let (root, paths) = test_paths("pres_rules");

        let sup = list_suppliers_svc(&conn).unwrap().into_iter().next().unwrap();
        let unit = units::find_unit_by_code_svc(&conn, "UNIT").unwrap();
        let base_id = db::new_id();
        let box_used_id = db::new_id();

        let draft = open_draft_svc(&conn, &paths).unwrap();
        update_draft_header_svc(
            &conn,
            &paths,
            &draft.id,
            UpdateDraftHeaderInput {
                supplier_id: Some(sup.id.clone()),
                document_number: None,
                purchase_date: Some(db::today_local_iso(&conn).unwrap()),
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
                barcode: "779888000001".to_string(),
                product_id: None,
                presentation_id: Some(box_used_id.clone()),
                new_product: Some(NewProductInput {
                    name: "Galletita Surtida".to_string(),
                    brand: Some("Bagley".to_string()),
                    unit_id: unit.id.clone(),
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
                            sale_price_cents: 100_000,
                        },
                        NewProductPresentationInput {
                            id: Some(box_used_id.clone()),
                            name: "Caja x12".to_string(),
                            units_per_pack: 12,
                            barcode: None,
                            is_base: false,
                            sale_price_cents: 1_100_000,
                        },
                    ],
                }),
                new_presentation: None,
                pack_count: 2,
                pack_cost_cents: 800_000,
                expiry_date: None,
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
                barcode: "779888000002".to_string(),
                product_id: None,
                presentation_id: None,
                new_product: Some(NewProductInput {
                    name: "Otro Producto".to_string(),
                    brand: None,
                    unit_id: unit.id,
                    is_perishable: false,
                    image_source_path: None,
                    unit_barcode_is_null: false,
                    barcode: None,
                    presentations: vec![NewProductPresentationInput {
                        id: None,
                        name: "Unidad".to_string(),
                        units_per_pack: 1,
                        barcode: None,
                        is_base: true,
                        sale_price_cents: 50_000,
                    }],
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

        confirm_purchase_svc(&mut conn, &paths, &draft.id, None).unwrap();

        let prod1_id: String = conn
            .query_row(
                "SELECT id FROM product WHERE barcode = '779888000001'",
                [],
                |r| r.get(0),
            )
            .unwrap();

        let lock_err = update_presentation_svc(
            &mut conn,
            &box_used_id,
            UpdatePresentationInput {
                name: "Caja x24".to_string(),
                units_per_pack: 24,
                barcode: Some("1779888000001".to_string()),
                sale_price_cents: 1_100_000,
            },
        )
        .unwrap_err();
        assert_eq!(lock_err.code, "PRESENTATION_LOCKED");

        let dup_err = update_presentation_svc(
            &mut conn,
            &box_used_id,
            UpdatePresentationInput {
                name: "Caja x12".to_string(),
                units_per_pack: 12,
                barcode: Some("00779888000002".to_string()),
                sale_price_cents: 1_100_000,
            },
        )
        .unwrap_err();
        assert_eq!(dup_err.code, "BARCODE_DUPLICATE");

        let updated_box = update_presentation_svc(
            &mut conn,
            &box_used_id,
            UpdatePresentationInput {
                name: "Caja x12 Oferta".to_string(),
                units_per_pack: 12,
                barcode: Some("1779888000001".to_string()),
                sale_price_cents: 1_250_000,
            },
        )
        .unwrap();
        assert_eq!(updated_box.barcode.as_deref(), Some("1779888000001"));
        assert_eq!(updated_box.sale_price_cents, Some(1_250_000));

        let sp_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sale_price WHERE presentation_id = ?1",
                [&box_used_id],
                |r| r.get(0),
            )
            .unwrap();
        let active_sp_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sale_price WHERE presentation_id = ?1 AND end_date IS NULL",
                [&box_used_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(sp_count, 2);
        assert_eq!(active_sp_count, 1);

        match catalog::lookup_barcode_svc(&conn, &CatalogDb::unavailable(), &paths, "1779888000001")
            .unwrap()
        {
            catalog::LookupBarcodeResult::Existing {
                matched_presentation_id,
                ..
            } => assert_eq!(matched_presentation_id.as_deref(), Some(box_used_id.as_str())),
            _ => panic!("expected Existing"),
        }

        let unused_box = create_presentation_svc(
            &mut conn,
            CreatePresentationInput {
                product_id: prod1_id.clone(),
                name: "Bulto x24".to_string(),
                units_per_pack: 24,
                barcode: None,
                sale_price_cents: 2_200_000,
            },
        )
        .unwrap();
        let edited_unused = update_presentation_svc(
            &mut conn,
            &unused_box.id,
            UpdatePresentationInput {
                name: "Bulto x36".to_string(),
                units_per_pack: 36,
                barcode: None,
                sale_price_cents: 3_000_000,
            },
        )
        .unwrap();
        assert_eq!(edited_unused.units_per_pack, 36);

        assert_eq!(
            archive_presentation_svc(&conn, &base_id).unwrap_err().code,
            "BASE_PRESENTATION_PROTECTED"
        );
        archive_presentation_svc(&conn, &unused_box.id).unwrap();

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn archive_product_requires_zero_stock_and_releases_barcode() {
        let db = Db::open_in_memory().unwrap();
        let mut conn = db.0.lock().unwrap();
        let (root, paths) = test_paths("archive_prod");

        let sup = list_suppliers_svc(&conn).unwrap().into_iter().next().unwrap();
        let unit = units::find_unit_by_code_svc(&conn, "UNIT").unwrap();

        let draft = open_draft_svc(&conn, &paths).unwrap();
        update_draft_header_svc(
            &conn,
            &paths,
            &draft.id,
            UpdateDraftHeaderInput {
                supplier_id: Some(sup.id),
                document_number: None,
                purchase_date: Some(db::today_local_iso(&conn).unwrap()),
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
                barcode: "779777000123".to_string(),
                product_id: None,
                presentation_id: None,
                new_product: Some(NewProductInput {
                    name: "Alfajor Triple".to_string(),
                    brand: None,
                    unit_id: unit.id,
                    is_perishable: false,
                    image_source_path: None,
                    unit_barcode_is_null: false,
                    barcode: None,
                    presentations: vec![NewProductPresentationInput {
                        id: None,
                        name: "Unidad".to_string(),
                        units_per_pack: 1,
                        barcode: None,
                        is_base: true,
                        sale_price_cents: 120_000,
                    }],
                }),
                new_presentation: None,
                pack_count: 5,
                pack_cost_cents: 70_000,
                expiry_date: None,
                cost_input_mode: None,
                cost_input_cents: None,
                discount_bps: None,
                iva_bps: None,
            },
        )
        .unwrap();
        let confirmed = confirm_purchase_svc(&mut conn, &paths, &draft.id, None).unwrap();

        let prod_id: String = conn
            .query_row(
                "SELECT id FROM product WHERE barcode = '779777000123'",
                [],
                |r| r.get(0),
            )
            .unwrap();

        let det = get_product_svc(&conn, &paths, &prod_id, false).unwrap();
        let per_err = update_product_svc(
            &mut conn,
            &paths,
            &prod_id,
            UpdateProductInput {
                name: det.name.clone(),
                brand: det.brand.clone(),
                description: None,
                min_stock: 0,
                barcode: det.barcode.clone(),
                unit_id: det.unit_id.clone(),
                is_perishable: true,
            },
            false,
        )
        .unwrap_err();
        assert_eq!(per_err.code, "PERISHABLE_LOCKED");

        let arch_err = archive_product_svc(&mut conn, &prod_id).unwrap_err();
        assert_eq!(arch_err.code, "PRODUCT_HAS_STOCK");

        cancel_purchase_svc(&mut conn, &paths, &confirmed.purchase_id, "Carga errónea").unwrap();
        archive_product_svc(&mut conn, &prod_id).unwrap();

        let list = list_products_svc(
            &conn,
            &paths,
            ProductListFilter {
                query: Some("Alfajor".to_string()),
                ..Default::default()
            },
            false,
        )
        .unwrap();
        assert_eq!(list.total_count, 0);
        presentations::check_barcode_available_across_tables(&conn, "779777000123").unwrap();

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn admin_protection_omits_financial_json_fields_and_blocks_margin_sort_and_cost_history() {
        let db = Db::open_in_memory().unwrap();
        let mut conn = db.0.lock().unwrap();
        let (root, paths) = test_paths("admin_json");

        let sys_sup = list_suppliers_svc(&conn).unwrap().into_iter().next().unwrap();
        let unit = units::find_unit_by_code_svc(&conn, "UNIT").unwrap();
        let base_id = db::new_id();
        let box_id = db::new_id();

        let d = open_draft_svc(&conn, &paths).unwrap();
        update_draft_header_svc(
            &conn,
            &paths,
            &d.id,
            UpdateDraftHeaderInput {
                supplier_id: Some(sys_sup.id),
                document_number: None,
                purchase_date: Some("2026-02-01".to_string()),
                notes: None,
                default_iva_bps: None,
            },
        )
        .unwrap();
        add_draft_item_svc(
            &conn,
            &paths,
            &d.id,
            AddDraftItemInput {
                barcode: "7790011223344".to_string(),
                product_id: None,
                presentation_id: Some(base_id.clone()),
                new_product: Some(NewProductInput {
                    name: "Manteca Clásica".to_string(),
                    brand: Some("La Serenísima".to_string()),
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
                            sale_price_cents: 150_000,
                        },
                        NewProductPresentationInput {
                            id: Some(box_id.clone()),
                            name: "Caja x10".to_string(),
                            units_per_pack: 10,
                            barcode: Some("00999888777".to_string()),
                            is_base: false,
                            sale_price_cents: 1_400_000,
                        },
                    ],
                }),
                new_presentation: None,
                pack_count: 10,
                pack_cost_cents: 100_000, // $1000 unit estimated
                expiry_date: None,
                cost_input_mode: None,
                cost_input_cents: None,
                discount_bps: None,
                iva_bps: None,
            },
        )
        .unwrap();
        confirm_purchase_svc(&mut conn, &paths, &d.id, None).unwrap();

        let prod_id: String = conn
            .query_row(
                "SELECT id FROM product WHERE barcode = '7790011223344'",
                [],
                |r| r.get(0),
            )
            .unwrap();

        // Locked: serialized JSON must NOT contain any cost/margin/history keys!
        let list_locked = list_products_svc(
            &conn,
            &paths,
            ProductListFilter::default(),
            false,
        )
        .unwrap();
        let list_json = serde_json::to_string(&list_locked).unwrap();
        for forbidden in [
            "costCents",
            "baseCostCents",
            "marginPct",
            "baseMarginPct",
            "marginStatus",
            "baseMarginStatus",
            "costIsEstimated",
            "lowMarginPct",
        ] {
            assert!(
                !list_json.contains(forbidden),
                "Locked product_list JSON leaked field `{forbidden}`: {list_json}"
            );
        }

        let detail_locked = get_product_svc(&conn, &paths, &prod_id, false).unwrap();
        let detail_json = serde_json::to_string(&detail_locked).unwrap();
        for forbidden in [
            "costCents",
            "marginPct",
            "marginStatus",
            "unitCostMcents",
            "costIsEstimated",
            "lowMarginPct",
            "costHistory",
        ] {
            assert!(
                !detail_json.contains(forbidden),
                "Locked product_get JSON leaked field `{forbidden}`: {detail_json}"
            );
        }

        // Locked: sort by margin or cost history returns ADMIN_REQUIRED
        let sort_err = list_products_svc(
            &conn,
            &paths,
            ProductListFilter {
                sort: Some("MARGIN_ASC".to_string()),
                ..Default::default()
            },
            false,
        )
        .unwrap_err();
        assert_eq!(sort_err.code, "ADMIN_REQUIRED");

        let hist_err = get_product_cost_history_svc(&conn, &prod_id, false).unwrap_err();
        assert_eq!(hist_err.code, "ADMIN_REQUIRED");

        // Box barcode search with/without leading zeros filters & sets matched_presentation_id
        let scan_zero = list_products_svc(
            &conn,
            &paths,
            ProductListFilter {
                query: Some("999888777".to_string()),
                ..Default::default()
            },
            false,
        )
        .unwrap();
        assert_eq!(scan_zero.total_count, 1);
        assert_eq!(
            scan_zero.matched_presentation_id.as_deref(),
            Some(box_id.as_str())
        );

        // Unlocked: margin rounding & estimated flag from "Stock inicial"
        // price = $1500 (150_000), cost = $1000 (100_000) -> (50_000/150_000)*100 = 33.3%
        let list_unlocked = list_products_svc(
            &conn,
            &paths,
            ProductListFilter {
                sort: Some("MARGIN_DESC".to_string()),
                ..Default::default()
            },
            true,
        )
        .unwrap();
        assert_eq!(list_unlocked.items[0].base_cost_cents, Some(100_000));
        assert_eq!(list_unlocked.items[0].base_margin_pct, Some(33.3));
        assert_eq!(list_unlocked.items[0].cost_is_estimated, Some(true));
        assert_eq!(
            list_unlocked.items[0].base_margin_status.as_deref(),
            Some("OK")
        );

        // Margin when price == 0 -> None
        let zero_upd = price_update_svc(&mut conn, &base_id, 0, true).unwrap();
        assert_eq!(zero_upd.margin_pct, None);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn quick_price_update_validations_locked_no_warning_and_purchase_cancel_safety() {
        let db = Db::open_in_memory().unwrap();
        let mut conn = db.0.lock().unwrap();
        let (root, paths) = test_paths("quick_price");

        let sup = create_supplier_svc(
            &conn,
            CreateSupplierInput {
                name: "Distribuidora Sur".to_string(),
                phone: None,
                notes: None,
            },
        )
        .unwrap();
        let unit = units::find_unit_by_code_svc(&conn, "UNIT").unwrap();
        let base_id = db::new_id();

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
                barcode: "779444000111".to_string(),
                product_id: None,
                presentation_id: Some(base_id.clone()),
                new_product: Some(NewProductInput {
                    name: "Café Molido".to_string(),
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
                        sale_price_cents: 200_000,
                    }],
                }),
                new_presentation: None,
                pack_count: 4,
                pack_cost_cents: 150_000,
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
                "SELECT id FROM product WHERE barcode = '779444000111'",
                [],
                |r| r.get(0),
            )
            .unwrap();

        // Invalid prices rejected
        assert_eq!(
            price_update_svc(&mut conn, &base_id, -1, false)
                .unwrap_err()
                .code,
            "INVALID_PRICE"
        );
        assert_eq!(
            price_update_svc(&mut conn, &base_id, MAX_SALE_PRICE_CENTS, false)
                .unwrap_err()
                .code,
            "INVALID_PRICE"
        );

        // Equal price -> no-op
        let noop = price_update_svc(&mut conn, &base_id, 200_000, true).unwrap();
        assert!(!noop.changed);

        // Locked below cost ($1000 < $1500 cost) -> succeeds and serialized JSON has NO belowCostWarning/cost/margin
        let below_locked = price_update_svc(&mut conn, &base_id, 100_000, false).unwrap();
        assert!(below_locked.changed);
        let below_json = serde_json::to_string(&below_locked).unwrap();
        assert!(!below_json.contains("belowCostWarning"));
        assert!(!below_json.contains("costCents"));
        assert!(!below_json.contains("marginPct"));

        // Unlocked below cost -> returns belowCostWarning: true
        let below_unlocked = price_update_svc(&mut conn, &base_id, 90_000, true).unwrap();
        assert_eq!(below_unlocked.below_cost_warning, Some(true));
        assert!(below_unlocked.margin_pct.unwrap() < 0.0);
        assert_eq!(below_unlocked.margin_status.as_deref(), Some("NEGATIVE"));

        // Verify purchase 2 updates cost/price, then user manually changes price, then cancel purchase 2 -> MANUAL kept!
        let d2 = open_draft_svc(&conn, &paths).unwrap();
        update_draft_header_svc(
            &conn,
            &paths,
            &d2.id,
            UpdateDraftHeaderInput {
                supplier_id: Some(sup.id),
                document_number: Some("F-2".to_string()),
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
                barcode: "779444000111".to_string(),
                product_id: Some(prod_id),
                presentation_id: Some(base_id.clone()),
                new_product: None,
                new_presentation: None,
                pack_count: 2,
                pack_cost_cents: 170_000,
                expiry_date: None,
                cost_input_mode: None,
                cost_input_cents: None,
                discount_bps: None,
                iva_bps: None,
            },
        )
        .unwrap();
        crate::purchases::draft::draft_set_price_svc(&conn, &d2.id, &base_id, Some(250_000))
            .unwrap();
        let pur2 = confirm_purchase_svc(&mut conn, &paths, &d2.id, None)
            .unwrap()
            .purchase_id;

        price_update_svc(&mut conn, &base_id, 275_000, false).unwrap();
        let cancel_res = cancel_purchase_svc(&mut conn, &paths, &pur2, "Corregir").unwrap();
        assert!(cancel_res.reverted_sale_prices.is_empty());
        assert_eq!(cancel_res.review.len(), 1);
        let active_sp: (i64, String, Option<String>) = conn
            .query_row(
                "SELECT price_cents, source, purchase_id FROM sale_price WHERE presentation_id = ?1 AND end_date IS NULL",
                [&base_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert_eq!(active_sp, (275_000, "MANUAL".to_string(), None));

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn bulk_price_adjustment_rounding_preview_apply_and_partial_undo_work() {
        // Rounding rules: $151 + 12% = $169.12 -> step $10 (1000 cents): NEAREST = $170 (17_000), UP = $170;
        // $104 + 10% = $114.40 -> step $10 (1000 cents): NEAREST = $110 (11_000), UP = $120 (12_000)
        assert_eq!(
            compute_adjusted_price_cents(10_400, 10.0, 1_000, "NEAREST").unwrap(),
            11_000
        );
        assert_eq!(
            compute_adjusted_price_cents(10_400, 10.0, 1_000, "UP").unwrap(),
            12_000
        );
        // Step $50 (5000 cents): $115 + 10% = $126.50 -> NEAREST = $150 (since 26.50 >= 25), $110 + 10% = $121 -> NEAREST = $100, UP = $150
        assert_eq!(
            compute_adjusted_price_cents(11_000, 10.0, 5_000, "NEAREST").unwrap(),
            10_000
        );
        assert_eq!(
            compute_adjusted_price_cents(11_000, 10.0, 5_000, "UP").unwrap(),
            15_000
        );

        let db = Db::open_in_memory().unwrap();
        let mut conn = db.0.lock().unwrap();
        let (root, paths) = test_paths("bulk_adj");
        let sup = create_supplier_svc(
            &conn,
            CreateSupplierInput {
                name: "Mayorista Centro".to_string(),
                phone: None,
                notes: None,
            },
        )
        .unwrap();
        let unit = units::find_unit_by_code_svc(&conn, "UNIT").unwrap();

        let p1_base = db::new_id();
        let p2_base = db::new_id();
        let p3_base = db::new_id();
        let draft = open_draft_svc(&conn, &paths).unwrap();
        update_draft_header_svc(
            &conn,
            &paths,
            &draft.id,
            UpdateDraftHeaderInput {
                supplier_id: Some(sup.id),
                document_number: Some("B-1".to_string()),
                purchase_date: Some("2026-02-05".to_string()),
                notes: None,
                default_iva_bps: None,
            },
        )
        .unwrap();

        for (idx, (bc, pname, pid, price)) in [
            ("779900111001", "Prod A", &p1_base, 10_000),
            ("779900111002", "Prod B", &p2_base, 20_000),
            ("779900111003", "Prod Sin Precio", &p3_base, 30_000),
        ]
        .into_iter()
        .enumerate()
        {
            add_draft_item_svc(
                &conn,
                &paths,
                &draft.id,
                AddDraftItemInput {
                    barcode: bc.to_string(),
                    product_id: None,
                    presentation_id: Some(pid.clone()),
                    new_product: Some(NewProductInput {
                        name: pname.to_string(),
                        brand: None,
                        unit_id: unit.id.clone(),
                        is_perishable: false,
                        image_source_path: None,
                        unit_barcode_is_null: false,
                        barcode: None,
                        presentations: vec![NewProductPresentationInput {
                            id: Some(pid.clone()),
                            name: "Unidad".to_string(),
                            units_per_pack: 1,
                            barcode: None,
                            is_base: true,
                            sale_price_cents: price,
                        }],
                    }),
                    new_presentation: None,
                    pack_count: 5 + idx as i64,
                    pack_cost_cents: 8_000,
                    expiry_date: None,
                    cost_input_mode: None,
                    cost_input_cents: None,
                    discount_bps: None,
                    iva_bps: None,
                },
            )
            .unwrap();
        }
        confirm_purchase_svc(&mut conn, &paths, &draft.id, None).unwrap();

        // Simulate Prod Sin Precio missing active sale price
        conn.execute("DELETE FROM sale_price WHERE presentation_id = ?1", [&p3_base])
            .unwrap();

        let scope = BulkScopeInput {
            mode: "FILTER".to_string(),
            filter: Some(ProductListFilter::default()),
            product_ids: None,
            presentation_filter: "ALL".to_string(),
        };
        let rounding = RoundingInput {
            step_cents: 1_000,
            direction: "UP".to_string(),
        };

        // Preview does NOT write anything
        let preview = price_adjust_preview_svc(&conn, scope.clone(), 10.0, rounding.clone()).unwrap();
        assert_eq!(preview.affected_count, 2);
        assert_eq!(preview.omitted.len(), 1);
        assert_eq!(preview.omitted[0].product_name, "Prod Sin Precio");
        assert!(price_adjust_list_svc(&conn).unwrap().is_empty());

        // Apply creates price_adjustment + BULK sale_price rows
        let applied = price_adjust_apply_svc(&mut conn, scope, 10.0, rounding).unwrap();
        assert_eq!(applied.affected_count, 2);

        let p1_sp: (i64, String, Option<String>) = conn
            .query_row(
                "SELECT price_cents, source, adjustment_id FROM sale_price WHERE presentation_id = ?1 AND end_date IS NULL",
                [&p1_base],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert_eq!(p1_sp, (11_000, "BULK".to_string(), Some(applied.id.clone())));

        // Verify product detail sale_price_history reports BULK with description
        let p1_prod_id: String = conn
            .query_row("SELECT id FROM product WHERE barcode = '779900111001'", [], |r| r.get(0))
            .unwrap();
        let det1 = get_product_svc(&conn, &paths, &p1_prod_id, true).unwrap();
        assert_eq!(det1.presentations[0].sale_price_history[0].origin_kind, "BULK");
        assert!(det1.presentations[0].sale_price_history[0]
            .adjustment_description
            .as_deref()
            .unwrap()
            .contains("+10%"));

        // Edit Prod B manually AFTER bulk adjustment -> undo should revert Prod A (10_000) and SKIP Prod B (25_000)!
        price_update_svc(&mut conn, &p2_base, 25_000, false).unwrap();

        let undo_res = price_adjust_undo_svc(&mut conn, &applied.id).unwrap();
        assert_eq!(undo_res.reverted_count, 1);
        assert_eq!(undo_res.skipped_count, 1);
        assert!(undo_res.adjustment.undone_at.is_some());

        let p1_after: i64 = conn
            .query_row(
                "SELECT price_cents FROM sale_price WHERE presentation_id = ?1 AND end_date IS NULL",
                [&p1_base],
                |r| r.get(0),
            )
            .unwrap();
        let p2_after: i64 = conn
            .query_row(
                "SELECT price_cents FROM sale_price WHERE presentation_id = ?1 AND end_date IS NULL",
                [&p2_base],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(p1_after, 10_000);
        assert_eq!(p2_after, 25_000);

        // Second undo fails
        assert_eq!(
            price_adjust_undo_svc(&mut conn, &applied.id)
                .unwrap_err()
                .code,
            "VALIDATION_ERROR"
        );

        // Locked admin guard rejects bulk commands with ADMIN_REQUIRED
        assert_eq!(
            AdminState::default().require_unlocked().unwrap_err().code,
            "ADMIN_REQUIRED"
        );

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn test_price_check_warnings_and_bulk_box_pricier_respect_admin_lock() {
        let db = Db::open_in_memory().unwrap();
        let mut conn = db.0.lock().unwrap();
        let (root, paths) = test_paths("price_check_test");
        let unit = units::find_unit_by_code_svc(&conn, "UNIT").unwrap();
        let sup = create_supplier_svc(
            &conn,
            CreateSupplierInput {
                name: "Prov Check".to_string(),
                phone: None,
                notes: None,
            },
        )
        .unwrap();

        let base_id = db::new_id();
        let box_id = db::new_id();
        let d1 = open_draft_svc(&conn, &paths).unwrap();
        update_draft_header_svc(
            &conn,
            &paths,
            &d1.id,
            UpdateDraftHeaderInput {
                supplier_id: Some(sup.id),
                document_number: None,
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
                barcode: "779700111001".to_string(),
                product_id: None,
                presentation_id: Some(base_id.clone()),
                new_product: Some(NewProductInput {
                    name: "Alfajor Test".to_string(),
                    brand: None,
                    barcode: None,
                    unit_id: unit.id,
                    is_perishable: false,
                    image_source_path: None,
                    unit_barcode_is_null: false,
                    presentations: vec![
                        NewProductPresentationInput {
                            id: Some(base_id.clone()),
                            name: "Unidad".to_string(),
                            units_per_pack: 1,
                            barcode: None,
                            is_base: true,
                            sale_price_cents: 10_000, // $100
                        },
                        NewProductPresentationInput {
                            id: Some(box_id.clone()),
                            name: "Caja x10".to_string(),
                            units_per_pack: 10,
                            barcode: Some("779700111010".to_string()),
                            is_base: false,
                            sale_price_cents: 90_000, // $900 ($90/un < $100)
                        },
                    ],
                }),
                new_presentation: None,
                pack_count: 10,
                pack_cost_cents: 8_000, // $80/un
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
                "SELECT id FROM product WHERE barcode = '779700111001'",
                [],
                |r| r.get(0),
            )
            .unwrap();

        // 1. Valid prices (box cheaper than 10x loose, both above cost) -> zero warnings
        let ok_res = crate::products::pricing::price_check_svc(
            &conn,
            &prod_id,
            &std::collections::HashMap::new(),
            "PRODUCTOS",
            true,
            None,
        )
        .unwrap();
        assert!(ok_res.warnings.is_empty());

        // 2. Pricier box (105_000 > 10 * 10_000) & below-cost unit (7_000 < 8_000):
        //    In PRODUCTOS with admin LOCKED -> returns ONLY BOX_PRICIER (never BELOW_COST!)
        let mut check_prices = std::collections::HashMap::new();
        check_prices.insert(base_id.clone(), 7_000);
        check_prices.insert(box_id.clone(), 105_000);

        let locked_res = crate::products::pricing::price_check_svc(
            &conn,
            &prod_id,
            &check_prices,
            "PRODUCTOS",
            false,
            None,
        )
        .unwrap();
        assert_eq!(locked_res.warnings.len(), 1);
        assert_eq!(locked_res.warnings[0].code, "BOX_PRICIER");

        // 3. Same prices in PRODUCTOS with admin UNLOCKED -> returns BOTH BOX_PRICIER and BELOW_COST!
        let unlocked_res = crate::products::pricing::price_check_svc(
            &conn,
            &prod_id,
            &check_prices,
            "PRODUCTOS",
            true,
            None,
        )
        .unwrap();
        assert!(unlocked_res.warnings.iter().any(|w| w.code == "BOX_PRICIER"));
        assert!(unlocked_res.warnings.iter().any(|w| w.code == "BELOW_COST"));

        // 4. Bulk adjust on BOXES_ONLY +15% raises box from $900 to $1035 (> 10 * $100) -> marks box_pricier = true!
        let bulk_prev = price_adjust_preview_svc(
            &conn,
            BulkScopeInput {
                mode: "SELECTED".to_string(),
                filter: None,
                product_ids: Some(vec![prod_id]),
                presentation_filter: "BOXES_ONLY".to_string(),
            },
            15.0,
            RoundingInput {
                step_cents: 0,
                direction: "NEAREST".to_string(),
            },
        )
        .unwrap();
        assert_eq!(bulk_prev.box_pricier_count, 1);
        assert!(bulk_prev.rows[0].box_pricier);

        let _ = std::fs::remove_dir_all(&root);
    }
}
