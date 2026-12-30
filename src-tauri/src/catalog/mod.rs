use std::path::{Path, PathBuf};
use std::sync::Mutex;

use rusqlite::{Connection, OpenFlags, OptionalExtension};
use serde::Serialize;
use tauri::{Manager, State};

use crate::db::{AppPaths, Db};
use crate::error::{AppError, AppResult};
use crate::presentations::{self, PresentationDto};
use crate::settings::{self, AppSettingsDto};
use crate::util;

struct CatalogInner {
    conn: Option<Connection>,
    images_dir: Option<PathBuf>,
    images_count: usize,
    #[allow(dead_code)]
    has_image_col: bool,
}

pub struct CatalogDb(Mutex<CatalogInner>);

pub fn is_supported_image_file(path: &Path) -> bool {
    if !path.is_file() {
        return false;
    }
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "jpg" | "jpeg" | "png" | "webp"
    )
}

pub fn count_image_files(dir: &Path) -> usize {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    entries
        .flatten()
        .filter(|e| is_supported_image_file(&e.path()))
        .count()
}

fn dir_has_any_supported_image(dir: &Path) -> bool {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };
    entries
        .flatten()
        .any(|e| is_supported_image_file(&e.path()))
}

/// Checks `picked/imagenes` first, then `picked` itself, returning whichever directory contains
/// at least one supported catalog image file.
pub fn resolve_images_source_dir(picked: &Path) -> Option<PathBuf> {
    let nested = picked.join("imagenes");
    if nested.is_dir() && dir_has_any_supported_image(&nested) {
        return Some(util::clean_abs_path(&nested));
    }
    if picked.is_dir() && dir_has_any_supported_image(picked) {
        return Some(util::clean_abs_path(picked));
    }
    None
}

impl CatalogDb {
    pub fn unavailable() -> Self {
        Self(Mutex::new(CatalogInner {
            conn: None,
            images_dir: None,
            images_count: 0,
            has_image_col: false,
        }))
    }

    pub fn open_optional(db_path: &Path, images_dir: &Path) -> Self {
        let resolved_images_dir = images_dir.is_dir().then(|| util::clean_abs_path(images_dir));
        let images_count = resolved_images_dir
            .as_deref()
            .map(count_image_files)
            .unwrap_or(0);

        if !db_path.is_file() {
            return Self(Mutex::new(CatalogInner {
                conn: None,
                images_dir: resolved_images_dir,
                images_count,
                has_image_col: false,
            }));
        }

        let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
        let Ok(conn) = Connection::open_with_flags(db_path, flags) else {
            return Self(Mutex::new(CatalogInner {
                conn: None,
                images_dir: resolved_images_dir,
                images_count,
                has_image_col: false,
            }));
        };

        let table_exists: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'off_product'",
                [],
                |r| r.get(0),
            )
            .unwrap_or(0);
        if table_exists != 1 {
            return Self(Mutex::new(CatalogInner {
                conn: None,
                images_dir: resolved_images_dir,
                images_count,
                has_image_col: false,
            }));
        }

        let has_image_col: bool = conn
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('off_product') WHERE name = 'has_image'",
                [],
                |r| r.get::<_, i64>(0),
            )
            .map(|c| c > 0)
            .unwrap_or(false);

        Self(Mutex::new(CatalogInner {
            conn: Some(conn),
            images_dir: resolved_images_dir,
            images_count,
            has_image_col,
        }))
    }

    pub fn images_dir(&self) -> Option<PathBuf> {
        self.0.lock().ok()?.images_dir.clone()
    }

    pub fn set_images_dir(&self, dir: Option<PathBuf>) -> usize {
        let count = dir.as_deref().map(count_image_files).unwrap_or(0);
        if let Ok(mut inner) = self.0.lock() {
            inner.images_dir = dir;
            inner.images_count = count;
        }
        count
    }

    /// Returns `(catalog_available, catalog_products_count, catalog_images_dir, catalog_images_count)`.
    pub fn status_summary(&self) -> (bool, i64, Option<String>, usize) {
        let Ok(inner) = self.0.lock() else {
            return (false, 0, None, 0);
        };
        let (available, products_count) = match inner.conn {
            Some(ref cat_conn) => {
                let count: i64 = cat_conn
                    .query_row("SELECT COUNT(*) FROM off_product", [], |r| r.get(0))
                    .unwrap_or(0);
                (true, count)
            }
            None => (false, 0),
        };
        let images_dir_str = inner
            .images_dir
            .as_ref()
            .map(|p| util::clean_abs_path(p).to_string_lossy().to_string());
        (available, products_count, images_dir_str, inner.images_count)
    }

    /// Searches `images_dir` for `<barcode>.jpg|jpeg|png|webp` or `<barcode>` (trying normalized
    /// and raw stems) and returns a clean absolute path if found.
    pub fn find_image_for_barcode(&self, raw_barcode: &str, barcode_norm: &str) -> Option<String> {
        let dir = self.images_dir()?;
        find_image_in_dir(&dir, raw_barcode, barcode_norm)
    }

    fn lookup_catalog_barcode(
        &self,
        raw_barcode: &str,
        norm_barcode: &str,
    ) -> Option<CatalogSuggestion> {
        if norm_barcode.is_empty() {
            return None;
        }
        let guard = self.0.lock().ok()?;
        let conn = guard.conn.as_ref()?;
        let sql = "SELECT barcode, barcode_norm, name, brand, quantity, categories
                   FROM off_product
                   WHERE barcode_norm = ?1
                   LIMIT 1";

        let row = conn
            .query_row(sql, [norm_barcode], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, Option<String>>(3)?,
                    r.get::<_, Option<String>>(4)?,
                    r.get::<_, Option<String>>(5)?,
                ))
            })
            .optional()
            .ok()
            .flatten()?;

        let (barcode, barcode_norm, name, brand, quantity, categories) = row;
        let image_path = guard
            .images_dir
            .as_deref()
            .and_then(|dir| find_image_in_dir(dir, raw_barcode, &barcode_norm));

        Some(CatalogSuggestion {
            barcode,
            barcode_norm,
            name,
            brand,
            quantity,
            categories,
            image_path,
        })
    }
}

fn find_image_in_dir(dir: &Path, raw_barcode: &str, barcode_norm: &str) -> Option<String> {
    let mut stems: Vec<&str> = Vec::new();
    for s in [barcode_norm.trim(), raw_barcode.trim()] {
        if s.is_empty()
            || s.contains('/')
            || s.contains('\\')
            || s.contains("..")
            || stems.contains(&s)
        {
            continue;
        }
        stems.push(s);
    }

    for stem in stems {
        for candidate_name in [
            format!("{stem}.jpg"),
            format!("{stem}.jpeg"),
            format!("{stem}.png"),
            format!("{stem}.webp"),
            stem.to_string(),
        ] {
            let candidate = dir.join(candidate_name);
            if candidate.is_file() {
                return Some(util::clean_abs_path(&candidate).to_string_lossy().to_string());
            }
        }
    }
    None
}

struct CatalogSuggestion {
    barcode: String,
    barcode_norm: String,
    name: String,
    brand: Option<String>,
    quantity: Option<String>,
    categories: Option<String>,
    image_path: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LookupBarcodeResult {
    #[serde(rename_all = "camelCase")]
    Existing {
        product_id: String,
        name: String,
        barcode: String,
        unit_id: String,
        unit_code: String,
        unit_symbol: String,
        unit_scale: i64,
        is_perishable: bool,
        unit_cost_mcents: Option<i64>,
        unit_cost_from_system_supplier: bool,
        cost_alert_pct: f64,
        stock_quantity: i64,
        image_path: Option<String>,
        matched_presentation_id: Option<String>,
        presentations: Vec<PresentationDto>,
    },
    #[serde(rename_all = "camelCase")]
    Catalog {
        barcode: String,
        barcode_norm: String,
        name: String,
        brand: Option<String>,
        quantity: Option<String>,
        categories: Option<String>,
        image_path: Option<String>,
    },
    #[serde(rename_all = "camelCase")]
    Unknown {
        barcode: String,
        barcode_norm: String,
        image_path: Option<String>,
    },
}

fn load_existing_product_for_lookup(
    main_conn: &Connection,
    catalog: &CatalogDb,
    app_paths: &AppPaths,
    product_id: &str,
    fallback_barcode: &str,
    matched_presentation_id: Option<String>,
) -> AppResult<LookupBarcodeResult> {
    let presentations = presentations::list_presentations_svc(main_conn, product_id)?;
    let cost_alert_pct = util::get_cost_alert_pct(main_conn);

    let row = main_conn
        .query_row(
            "SELECT p.id,
                    p.name,
                    COALESCE(p.barcode, ?2),
                    u.id,
                    u.code,
                    u.symbol,
                    u.scale,
                    p.is_perishable,
                    pp.unit_cost_mcents,
                    COALESCE(sup.is_system, 0),
                    COALESCE((SELECT SUM(b.quantity) FROM batch b WHERE b.product_id = p.id), 0),
                    p.image_path
             FROM product p
             JOIN unit u ON u.id = p.unit_id
             LEFT JOIN purchase_price pp ON pp.product_id = p.id AND pp.end_date IS NULL
             LEFT JOIN purchase pur ON pur.id = pp.purchase_id
             LEFT JOIN supplier sup ON sup.id = pur.supplier_id
             WHERE p.id = ?1 AND p.is_deleted = 0",
            (product_id, fallback_barcode),
            |r| {
                let perishable: i64 = r.get(7)?;
                let from_sys: i64 = r.get(9)?;
                let rel_img: Option<String> = r.get(11)?;
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, String>(5)?,
                    r.get::<_, i64>(6)?,
                    perishable == 1,
                    r.get::<_, Option<i64>>(8)?,
                    from_sys == 1,
                    r.get::<_, i64>(10)?,
                    rel_img,
                ))
            },
        )
        .map_err(|e| AppError::db("Error al cargar producto encontrado", e))?;

    let image_path = app_paths
        .resolve_product_image(row.11.as_deref())
        .or_else(|| catalog.find_image_for_barcode(&row.2, &util::normalize_barcode(&row.2)));

    Ok(LookupBarcodeResult::Existing {
        product_id: row.0,
        name: row.1,
        barcode: row.2,
        unit_id: row.3,
        unit_code: row.4,
        unit_symbol: row.5,
        unit_scale: row.6,
        is_perishable: row.7,
        unit_cost_mcents: row.8,
        unit_cost_from_system_supplier: row.9,
        cost_alert_pct,
        stock_quantity: row.10,
        image_path,
        matched_presentation_id,
        presentations,
    })
}

pub fn lookup_barcode_svc(
    main_conn: &Connection,
    catalog: &CatalogDb,
    app_paths: &AppPaths,
    raw_barcode: &str,
) -> AppResult<LookupBarcodeResult> {
    let trimmed = raw_barcode.trim();
    if trimmed.is_empty() {
        return Err(AppError::validation(
            "Ingresá o escaneá un código de barras.",
        ));
    }

    let norm = util::normalize_barcode(trimmed);

    // 1. Check non-base presentation barcodes first (identifies presentation directly).
    let matched_pres: Option<(String, String)> = main_conn
        .query_row(
            "SELECT pp.product_id, pp.id
             FROM product_presentation pp
             JOIN product p ON p.id = pp.product_id
             WHERE pp.is_deleted = 0
               AND p.is_deleted = 0
               AND pp.barcode IS NOT NULL
               AND (pp.barcode = ?1 OR (?2 <> '' AND ltrim(pp.barcode, '0') = ?2))
             LIMIT 1",
            (trimmed, &norm),
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(|e| AppError::db("Error al buscar código en presentaciones", e))?;

    if let Some((product_id, pres_id)) = matched_pres {
        return load_existing_product_for_lookup(
            main_conn,
            catalog,
            app_paths,
            &product_id,
            trimmed,
            Some(pres_id),
        );
    }

    // 2. Check product.barcode (base presentation).
    let matched_product_id: Option<String> = main_conn
        .query_row(
            "SELECT p.id
             FROM product p
             WHERE p.is_deleted = 0
               AND p.barcode IS NOT NULL
               AND (p.barcode = ?1 OR (?2 <> '' AND ltrim(p.barcode, '0') = ?2))
             LIMIT 1",
            (trimmed, &norm),
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| AppError::db("Error al buscar producto por código de barras", e))?;

    if let Some(product_id) = matched_product_id {
        let presentations = presentations::list_presentations_svc(main_conn, &product_id)?;
        let has_codeless_pack = presentations
            .iter()
            .any(|p| !p.is_base && p.barcode.is_none());
        let matched_presentation_id = if has_codeless_pack {
            None
        } else {
            presentations
                .iter()
                .find(|p| p.is_base)
                .map(|p| p.id.clone())
        };
        return load_existing_product_for_lookup(
            main_conn,
            catalog,
            app_paths,
            &product_id,
            trimmed,
            matched_presentation_id,
        );
    }

    // 3. Fallback to offline Open Food Facts catalog.
    if let Some(suggestion) = catalog.lookup_catalog_barcode(trimmed, &norm) {
        return Ok(LookupBarcodeResult::Catalog {
            barcode: suggestion.barcode,
            barcode_norm: suggestion.barcode_norm,
            name: suggestion.name,
            brand: suggestion.brand,
            quantity: suggestion.quantity,
            categories: suggestion.categories,
            image_path: suggestion.image_path,
        });
    }

    Ok(LookupBarcodeResult::Unknown {
        barcode: trimmed.to_string(),
        barcode_norm: norm.clone(),
        image_path: catalog.find_image_for_barcode(trimmed, &norm),
    })
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogCopyImagesResultDto {
    pub copied_count: usize,
    pub total_count: usize,
    pub target_dir: String,
}

fn save_catalog_images_dir(conn: &Connection, dir: &Path) -> AppResult<()> {
    let val = util::clean_abs_path(dir).to_string_lossy().to_string();
    conn.execute(
        "INSERT INTO app_config (key, value) VALUES ('catalog_images_dir', ?1)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        [val],
    )
    .map_err(|e| AppError::db("Error al guardar la carpeta de imágenes del catálogo", e))?;
    Ok(())
}

#[tauri::command]
pub async fn catalog_pick_images_folder() -> AppResult<Option<String>> {
    let picked = tauri::async_runtime::spawn_blocking(|| {
        crate::backup::pick_folder_raw("Elegí la carpeta con las imágenes del catálogo")
    })
    .await
    .map_err(|e| AppError::new("CATALOG_PICKER_ERROR", format!("No se pudo abrir el selector: {e}")))?;
    Ok(picked.map(|p| util::clean_abs_path(&p).to_string_lossy().to_string()))
}

#[tauri::command]
pub fn catalog_link_images_folder(
    app: tauri::AppHandle,
    db: State<'_, Db>,
    app_paths: State<'_, AppPaths>,
    catalog_db: State<'_, CatalogDb>,
    folder_path: String,
) -> AppResult<AppSettingsDto> {
    let resolved_dir = resolve_images_source_dir(Path::new(folder_path.trim())).ok_or_else(|| {
        AppError::validation(
            "La carpeta elegida no contiene imágenes de catálogo (.jpg, .png, .webp).",
        )
    })?;

    if let Err(err) = app.asset_protocol_scope().allow_directory(&resolved_dir, true) {
        return Err(AppError::new(
            "ASSET_SCOPE_ERROR",
            format!("No se pudo autorizar el acceso a la carpeta de imágenes: {err}"),
        ));
    }

    let conn = db
        .0
        .lock()
        .map_err(|_| AppError::new("DB_ERROR", "No se pudo bloquear la base de datos."))?;
    save_catalog_images_dir(&conn, &resolved_dir)?;
    catalog_db.set_images_dir(Some(resolved_dir));
    settings::settings_get_svc(&conn, &app_paths, &catalog_db)
}

#[tauri::command]
pub async fn catalog_copy_images_folder(
    app: tauri::AppHandle,
    folder_path: String,
) -> AppResult<CatalogCopyImagesResultDto> {
    let src_dir = resolve_images_source_dir(Path::new(folder_path.trim())).ok_or_else(|| {
        AppError::validation(
            "La carpeta elegida no contiene imágenes de catálogo (.jpg, .png, .webp).",
        )
    })?;

    let dest_dir = {
        let app_paths = app.state::<AppPaths>();
        util::clean_abs_path(&app_paths.app_data_dir.join("catalogo").join("imagenes"))
    };

    let src_for_job = src_dir.clone();
    let dst_for_job = dest_dir.clone();
    let copied_count = tauri::async_runtime::spawn_blocking(move || -> AppResult<usize> {
        std::fs::create_dir_all(&dst_for_job)
            .map_err(|e| AppError::db("No se pudo crear la carpeta local de imágenes", e))?;
        if src_for_job
            .to_string_lossy()
            .eq_ignore_ascii_case(&dst_for_job.to_string_lossy())
        {
            return Ok(0);
        }
        let entries = std::fs::read_dir(&src_for_job)
            .map_err(|e| AppError::db("No se pudo leer la carpeta de origen", e))?;
        let mut copied = 0usize;
        for entry in entries.flatten() {
            let p = entry.path();
            if !is_supported_image_file(&p) {
                continue;
            }
            let Some(fname) = p.file_name() else {
                continue;
            };
            let target = dst_for_job.join(fname);
            let src_len = std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
            let needs_copy = match std::fs::metadata(&target) {
                Ok(m) => m.len() != src_len,
                Err(_) => true,
            };
            if needs_copy {
                std::fs::copy(&p, &target)
                    .map_err(|e| AppError::db("Error al copiar imagen del catálogo", e))?;
                copied += 1;
            }
        }
        Ok(copied)
    })
    .await
    .map_err(|e| AppError::new("CATALOG_COPY_ERROR", format!("Error en tarea de copia: {e}")))??;

    if let Err(err) = app.asset_protocol_scope().allow_directory(&dest_dir, true) {
        return Err(AppError::new(
            "ASSET_SCOPE_ERROR",
            format!("No se pudo autorizar el acceso a la carpeta de imágenes: {err}"),
        ));
    }

    let total_count = {
        let catalog_db = app.state::<CatalogDb>();
        catalog_db.set_images_dir(Some(dest_dir.clone()))
    };
    {
        let db = app.state::<Db>();
        let conn = db
            .0
            .lock()
            .map_err(|_| AppError::new("DB_ERROR", "No se pudo bloquear la base de datos."))?;
        save_catalog_images_dir(&conn, &dest_dir)?;
    }

    Ok(CatalogCopyImagesResultDto {
        copied_count,
        total_count,
        target_dir: dest_dir.to_string_lossy().to_string(),
    })
}

#[tauri::command]
pub fn lookup_barcode(
    db: State<'_, Db>,
    catalog: State<'_, CatalogDb>,
    app_paths: State<'_, AppPaths>,
    barcode: String,
) -> AppResult<LookupBarcodeResult> {
    let conn = db
        .0
        .lock()
        .map_err(|_| AppError::new("DB_ERROR", "No se pudo bloquear la base de datos."))?;
    lookup_barcode_svc(&conn, &catalog, &app_paths, &barcode)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{self, Db};

    #[test]
    fn missing_catalog_returns_unknown_without_error() {
        let db = Db::open_in_memory().unwrap();
        let conn = db.0.lock().unwrap();
        let temp = std::env::temp_dir().join(format!("ms_missing_cat_{}", db::new_id()));
        let catalog = CatalogDb::open_optional(&temp.join("no.db"), &temp.join("imgs"));
        let paths = AppPaths::from_app_data_dir(temp);

        let res = lookup_barcode_svc(&conn, &catalog, &paths, "0077900012345").unwrap();
        match res {
            LookupBarcodeResult::Unknown {
                barcode,
                barcode_norm,
                image_path,
            } => {
                assert_eq!(barcode, "0077900012345");
                assert_eq!(barcode_norm, "77900012345");
                assert!(image_path.is_none());
            }
            _ => panic!("expected Unknown when catalog does not exist"),
        }
    }

    #[test]
    fn unknown_product_finds_image_in_imagenes_folder_without_catalog_db() {
        let db = Db::open_in_memory().unwrap();
        let conn = db.0.lock().unwrap();
        let temp = std::env::temp_dir().join(format!("ms_imgs_only_{}", db::new_id()));
        let imgs_dir = temp.join("imagenes");
        std::fs::create_dir_all(&imgs_dir).unwrap();
        std::fs::write(imgs_dir.join("7790580139421.jpg"), b"jpg").unwrap();
        std::fs::write(imgs_dir.join("8888.png"), b"png").unwrap();

        let catalog = CatalogDb::open_optional(&temp.join("no_catalog.db"), &imgs_dir);
        let paths = AppPaths::from_app_data_dir(temp.clone());

        match lookup_barcode_svc(&conn, &catalog, &paths, "007790580139421").unwrap() {
            LookupBarcodeResult::Unknown { image_path, .. } => {
                let p = image_path.expect("should find .jpg by barcode_norm");
                assert!(Path::new(&p).is_absolute());
                assert!(Path::new(&p).is_file());
                assert!(!p.starts_with(r"\\?\"));
                assert!(p.ends_with("7790580139421.jpg"));
            }
            _ => panic!("expected Unknown"),
        }

        match lookup_barcode_svc(&conn, &catalog, &paths, "8888").unwrap() {
            LookupBarcodeResult::Unknown { image_path, .. } => {
                let p = image_path.expect("should find .png by barcode");
                assert!(p.ends_with("8888.png"));
            }
            _ => panic!("expected Unknown"),
        }

        let _ = std::fs::remove_dir_all(&temp);
    }

    #[test]
    fn leading_zeros_match_same_existing_product_and_catalog() {
        let db = Db::open_in_memory().unwrap();
        let conn = db.0.lock().unwrap();
        let now = db::now_utc_iso(&conn).unwrap();
        let unit_id: String = conn
            .query_row("SELECT id FROM unit WHERE code = 'UNIT'", [], |r| r.get(0))
            .unwrap();
        let temp = std::env::temp_dir().join(format!("ms_cat_test_{}", db::new_id()));
        std::fs::create_dir_all(&temp).unwrap();
        let paths = AppPaths::from_app_data_dir(temp.clone());

        let prod_id = db::new_id();
        let base_pres_id = db::new_id();
        conn.execute(
            "INSERT INTO product (id, name, barcode, unit_id, is_perishable, min_stock, is_deleted, created_at, updated_at)
             VALUES (?1, 'Salsa Tabasco', '0011210007703', ?2, 1, 0, 0, ?3, ?3)",
            (&prod_id, &unit_id, &now),
        )
        .unwrap();
        conn.execute(
            "INSERT INTO product_presentation (id, product_id, name, units_per_pack, barcode, is_base, is_deleted, created_at)
             VALUES (?1, ?2, 'Unidad', 1, NULL, 1, 0, ?3)",
            (&base_pres_id, &prod_id, &now),
        )
        .unwrap();

        let catalog = CatalogDb::unavailable();
        let res = lookup_barcode_svc(&conn, &catalog, &paths, "11210007703").unwrap();
        match res {
            LookupBarcodeResult::Existing {
                name,
                matched_presentation_id,
                presentations,
                ..
            } => {
                assert_eq!(name, "Salsa Tabasco");
                assert_eq!(matched_presentation_id.as_deref(), Some(base_pres_id.as_str()));
                assert_eq!(presentations.len(), 1);
            }
            _ => panic!("expected Existing product regardless of leading zeros"),
        }

        let _ = std::fs::remove_dir_all(&temp);
    }

    #[test]
    fn real_catalog_lookup_works_when_present_in_workspace() {
        let workspace_cat = Path::new("..").join("catalogo_off.db");
        let workspace_imgs = Path::new("..").join("imagenes");
        if !workspace_cat.is_file() {
            return;
        }
        let db = Db::open_in_memory().unwrap();
        let conn = db.0.lock().unwrap();
        let catalog = CatalogDb::open_optional(&workspace_cat, &workspace_imgs);
        let paths = AppPaths::from_app_data_dir(std::env::temp_dir());

        let res = lookup_barcode_svc(&conn, &catalog, &paths, "11210007703").unwrap();
        match res {
            LookupBarcodeResult::Catalog {
                name, image_path, ..
            } => {
                assert!(name.contains("Tabasco"));
                let img = image_path.expect("expected catalog image path");
                assert!(Path::new(&img).is_absolute());
                assert!(Path::new(&img).is_file());
                assert!(!img.contains(".."));
                assert!(!img.starts_with(r"\\?\"));
            }
            _ => panic!("expected Catalog match from workspace catalogo_off.db"),
        }

        if workspace_imgs.join("7790580139421.jpg").is_file() {
            match lookup_barcode_svc(&conn, &catalog, &paths, "7790580139421").unwrap() {
                LookupBarcodeResult::Catalog { image_path, .. } => {
                    let img = image_path.expect("expected 7790580139421 image path");
                    assert!(Path::new(&img).is_absolute());
                    assert!(Path::new(&img).is_file());
                    assert!(!img.contains(".."));
                    assert!(!img.starts_with(r"\\?\"));
                }
                _ => panic!("expected Catalog match for 7790580139421"),
            }
        }
    }

    #[test]
    fn lookup_presentation_rules_handle_coded_and_codeless_boxes() {
        let db = Db::open_in_memory().unwrap();
        let conn = db.0.lock().unwrap();
        let now = db::now_utc_iso(&conn).unwrap();
        let unit_id: String = conn
            .query_row("SELECT id FROM unit WHERE code = 'UNIT'", [], |r| r.get(0))
            .unwrap();
        let paths = AppPaths::from_app_data_dir(std::env::temp_dir());
        let catalog = CatalogDb::unavailable();

        // Case A: Product with base + coded box + codeless box
        let prod_id = db::new_id();
        let base_id = db::new_id();
        let box_coded_id = db::new_id();
        let box_codeless_id = db::new_id();

        conn.execute(
            "INSERT INTO product (id, name, barcode, unit_id, is_perishable, min_stock, is_deleted, created_at, updated_at)
             VALUES (?1, 'Alfajor', '779111000', ?2, 1, 0, 0, ?3, ?3)",
            (&prod_id, &unit_id, &now),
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
             VALUES (?1, ?2, 'Caja x12', 12, '1779111000', 0, 0, ?3)",
            (&box_coded_id, &prod_id, &now),
        )
        .unwrap();
        conn.execute(
            "INSERT INTO product_presentation (id, product_id, name, units_per_pack, barcode, is_base, is_deleted, created_at)
             VALUES (?1, ?2, 'Caja x24', 24, NULL, 0, 0, ?3)",
            (&box_codeless_id, &prod_id, &now),
        )
        .unwrap();

        // Scanning coded box identifies box_coded_id directly
        match lookup_barcode_svc(&conn, &catalog, &paths, "001779111000").unwrap() {
            LookupBarcodeResult::Existing {
                matched_presentation_id,
                presentations,
                ..
            } => {
                assert_eq!(
                    matched_presentation_id.as_deref(),
                    Some(box_coded_id.as_str())
                );
                assert_eq!(presentations.len(), 3);
            }
            _ => panic!("expected Existing"),
        }

        // Scanning unit barcode when codeless box exists returns matched_presentation_id = None + all 3 presentations
        match lookup_barcode_svc(&conn, &catalog, &paths, "779111000").unwrap() {
            LookupBarcodeResult::Existing {
                matched_presentation_id,
                presentations,
                ..
            } => {
                assert!(matched_presentation_id.is_none());
                assert_eq!(presentations.len(), 3);
            }
            _ => panic!("expected Existing"),
        }

        // Case B: Product with base + ONLY coded box -> scanning unit identifies base_id directly
        let prod2_id = db::new_id();
        let base2_id = db::new_id();
        let box2_id = db::new_id();
        conn.execute(
            "INSERT INTO product (id, name, barcode, unit_id, is_perishable, min_stock, is_deleted, created_at, updated_at)
             VALUES (?1, 'Chicle', '779222000', ?2, 0, 0, 0, ?3, ?3)",
            (&prod2_id, &unit_id, &now),
        )
        .unwrap();
        conn.execute(
            "INSERT INTO product_presentation (id, product_id, name, units_per_pack, barcode, is_base, is_deleted, created_at)
             VALUES (?1, ?2, 'Unidad', 1, NULL, 1, 0, ?3)",
            (&base2_id, &prod2_id, &now),
        )
        .unwrap();
        conn.execute(
            "INSERT INTO product_presentation (id, product_id, name, units_per_pack, barcode, is_base, is_deleted, created_at)
             VALUES (?1, ?2, 'Caja x20', 20, '1779222000', 0, 0, ?3)",
            (&box2_id, &prod2_id, &now),
        )
        .unwrap();

        match lookup_barcode_svc(&conn, &catalog, &paths, "779222000").unwrap() {
            LookupBarcodeResult::Existing {
                matched_presentation_id,
                presentations,
                ..
            } => {
                assert_eq!(
                    matched_presentation_id.as_deref(),
                    Some(base2_id.as_str())
                );
                assert_eq!(presentations.len(), 2);
            }
            _ => panic!("expected Existing"),
        }
    }

    #[test]
    fn resolve_images_source_dir_handles_direct_nested_and_empty() {
        let temp = std::env::temp_dir().join(format!("ms_cat_res_{}", db::new_id()));
        let empty = temp.join("empty");
        let direct = temp.join("direct");
        let parent = temp.join("parent");
        let nested = parent.join("imagenes");
        std::fs::create_dir_all(&empty).unwrap();
        std::fs::create_dir_all(&direct).unwrap();
        std::fs::create_dir_all(&nested).unwrap();
        std::fs::write(empty.join("notes.txt"), b"not an image").unwrap();
        std::fs::write(direct.join("123.jpg"), b"jpg").unwrap();
        std::fs::write(nested.join("456.webp"), b"webp").unwrap();

        assert!(resolve_images_source_dir(&empty).is_none());
        assert_eq!(
            resolve_images_source_dir(&direct),
            Some(util::clean_abs_path(&direct))
        );
        assert_eq!(
            resolve_images_source_dir(&parent),
            Some(util::clean_abs_path(&nested))
        );

        let _ = std::fs::remove_dir_all(&temp);
    }

    #[test]
    fn set_images_dir_updates_lookup_and_status_summary() {
        let temp = std::env::temp_dir().join(format!("ms_cat_set_{}", db::new_id()));
        let imgs = temp.join("imgs");
        std::fs::create_dir_all(&imgs).unwrap();
        std::fs::write(imgs.join("7790001.png"), b"png").unwrap();

        let catalog = CatalogDb::unavailable();
        assert_eq!(catalog.status_summary(), (false, 0, None, 0));
        assert!(catalog.find_image_for_barcode("7790001", "7790001").is_none());

        let count = catalog.set_images_dir(Some(imgs.clone()));
        assert_eq!(count, 1);
        let (avail, prod_count, dir_opt, img_count) = catalog.status_summary();
        assert!(!avail);
        assert_eq!(prod_count, 0);
        assert_eq!(img_count, 1);
        assert!(dir_opt.is_some());
        assert!(catalog
            .find_image_for_barcode("007790001", "7790001")
            .is_some());

        let _ = std::fs::remove_dir_all(&temp);
    }
}
