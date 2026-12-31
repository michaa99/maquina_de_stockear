use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::admin::{self, AdminState};
use crate::catalog::CatalogDb;
use crate::db::{AppPaths, Db};
use crate::error::{AppError, AppResult};
use crate::products;
use crate::util;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettingsDto {
    pub business_name: Option<String>,
    pub expiry_alert_days: i64,
    pub cost_alert_pct: f64,
    pub low_margin_pct: f64,
    pub admin_timeout_min: i64,
    pub has_admin_password: bool,
    pub db_path: String,
    pub db_size_bytes: u64,
    pub catalog_available: bool,
    pub catalog_products_count: i64,
    pub catalog_images_dir: Option<String>,
    pub catalog_images_count: usize,
    pub products_count: i64,
    pub active_batches_count: i64,
    pub purchases_count: i64,
    pub sales_count: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateAppSettingsInput {
    #[serde(default)]
    pub business_name: Option<String>,
    pub expiry_alert_days: i64,
    pub cost_alert_pct: f64,
    pub low_margin_pct: f64,
    pub admin_timeout_min: Option<i64>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RenameScannerInput {
    pub scanner_id: String,
    pub name: String,
}

fn read_config_str(conn: &Connection, key: &str) -> AppResult<Option<String>> {
    conn.query_row("SELECT value FROM app_config WHERE key = ?1", [key], |r| {
        r.get::<_, String>(0)
    })
    .optional()
    .map_err(|e| AppError::db("Error al leer configuración", e))
}

fn upsert_config(conn: &Connection, key: &str, value: &str) -> AppResult<()> {
    conn.execute(
        "INSERT INTO app_config (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        (key, value),
    )
    .map_err(|e| AppError::db("Error al guardar configuración", e))?;
    Ok(())
}

pub fn settings_get_svc(
    conn: &Connection,
    app_paths: &AppPaths,
    catalog_db: &CatalogDb,
) -> AppResult<AppSettingsDto> {
    let business_name = read_config_str(conn, "business_name")?
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let expiry_alert_days = products::get_expiry_alert_days(conn);
    let cost_alert_pct = util::get_cost_alert_pct(conn);
    let low_margin_pct = products::get_low_margin_pct(conn);
    let admin_timeout_min = admin::get_admin_timeout_min(conn);
    let has_admin_password = read_config_str(conn, "admin_password_hash")?
        .is_some_and(|s| !s.trim().is_empty());

    let db_path = app_paths.app_data_dir.join("stock.db");
    let db_size_bytes = std::fs::metadata(&db_path).map(|m| m.len()).unwrap_or(0);

    let (catalog_available, catalog_products_count, catalog_images_dir, catalog_images_count) =
        catalog_db.status_summary();

    let products_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM product WHERE is_deleted = 0",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0);
    let active_batches_count: i64 = conn
        .query_row(
            "SELECT COUNT(*)
             FROM batch b
             JOIN product p ON p.id = b.product_id
             WHERE b.quantity > 0 AND p.is_deleted = 0",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0);
    let purchases_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM purchase WHERE status = 'COMPLETED'",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0);
    let sales_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM sale WHERE status = 'COMPLETED'",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0);

    Ok(AppSettingsDto {
        business_name,
        expiry_alert_days,
        cost_alert_pct,
        low_margin_pct,
        admin_timeout_min,
        has_admin_password,
        db_path: util::clean_abs_path(&db_path).to_string_lossy().to_string(),
        db_size_bytes,
        catalog_available,
        catalog_products_count,
        catalog_images_dir,
        catalog_images_count,
        products_count,
        active_batches_count,
        purchases_count,
        sales_count,
    })
}

pub fn settings_update_svc(
    conn: &Connection,
    app_paths: &AppPaths,
    catalog_db: &CatalogDb,
    input: UpdateAppSettingsInput,
    admin_unlocked: bool,
) -> AppResult<AppSettingsDto> {
    if !(1..=365).contains(&input.expiry_alert_days) {
        return Err(AppError::validation(
            "El plazo de vencimientos debe estar entre 1 y 365 días.",
        ));
    }
    if !input.cost_alert_pct.is_finite()
        || input.cost_alert_pct < 0.0
        || input.cost_alert_pct > 500.0
    {
        return Err(AppError::validation(
            "El porcentaje de alerta de suba de costo debe estar entre 0% y 500%.",
        ));
    }
    if !input.low_margin_pct.is_finite()
        || input.low_margin_pct < 0.0
        || input.low_margin_pct > 100.0
    {
        return Err(AppError::validation(
            "El porcentaje de margen bajo debe estar entre 0% y 100%.",
        ));
    }

    if let Some(timeout) = input.admin_timeout_min {
        if !(1..=1440).contains(&timeout) {
            return Err(AppError::validation(
                "El tiempo de inactividad admin debe estar entre 1 y 1440 minutos.",
            ));
        }
        let current_timeout = admin::get_admin_timeout_min(conn);
        let has_password = read_config_str(conn, "admin_password_hash")?
            .is_some_and(|s| !s.trim().is_empty());
        if timeout != current_timeout && has_password && !admin_unlocked {
            return Err(AppError::admin_required());
        }
        upsert_config(conn, "admin_timeout_min", &timeout.to_string())?;
    }

    if let Some(raw_name) = input.business_name {
        let trimmed = raw_name.trim();
        if trimmed.chars().count() > 80 {
            return Err(AppError::validation(
                "El nombre del negocio no puede superar los 80 caracteres.",
            ));
        }
        if trimmed.is_empty() {
            conn.execute("DELETE FROM app_config WHERE key = 'business_name'", [])
                .map_err(|e| AppError::db("Error al limpiar nombre del negocio", e))?;
        } else {
            upsert_config(conn, "business_name", trimmed)?;
        }
    }

    upsert_config(
        conn,
        "expiry_alert_days",
        &input.expiry_alert_days.to_string(),
    )?;
    upsert_config(conn, "cost_alert_pct", &format!("{}", input.cost_alert_pct))?;
    upsert_config(conn, "low_margin_pct", &format!("{}", input.low_margin_pct))?;

    settings_get_svc(conn, app_paths, catalog_db)
}

pub fn settings_rename_scanner_svc(
    conn: &Connection,
    input: RenameScannerInput,
) -> AppResult<()> {
    let trimmed = input.name.trim();
    if trimmed.is_empty() {
        return Err(AppError::validation(
            "El nombre del scanner no puede estar vacío.",
        ));
    }
    if trimmed.chars().count() > 80 {
        return Err(AppError::validation(
            "El nombre del scanner no puede superar los 80 caracteres.",
        ));
    }

    let updated = conn
        .execute(
            "UPDATE scanner SET name = ?1 WHERE id = ?2 AND is_deleted = 0",
            (trimmed, &input.scanner_id),
        )
        .map_err(|e| AppError::db("Error al renombrar scanner", e))?;
    if updated == 0 {
        return Err(AppError::validation(
            "El scanner indicado no existe o fue desvinculado.",
        ));
    }
    Ok(())
}

#[tauri::command]
pub fn settings_get(
    db: State<'_, Db>,
    app_paths: State<'_, AppPaths>,
    catalog_db: State<'_, CatalogDb>,
) -> AppResult<AppSettingsDto> {
    let conn = db
        .0
        .lock()
        .map_err(|_| AppError::new("DB_ERROR", "No se pudo bloquear la base de datos."))?;
    settings_get_svc(&conn, &app_paths, &catalog_db)
}

#[tauri::command]
pub fn settings_update(
    db: State<'_, Db>,
    app_paths: State<'_, AppPaths>,
    catalog_db: State<'_, CatalogDb>,
    admin: State<'_, AdminState>,
    input: UpdateAppSettingsInput,
) -> AppResult<AppSettingsDto> {
    let conn = db
        .0
        .lock()
        .map_err(|_| AppError::new("DB_ERROR", "No se pudo bloquear la base de datos."))?;
    let unlocked = admin.is_unlocked();
    let res = settings_update_svc(&conn, &app_paths, &catalog_db, input, unlocked)?;
    if unlocked {
        admin.touch_on_success(&conn);
    }
    Ok(res)
}

#[tauri::command]
pub fn settings_rename_scanner(
    db: State<'_, Db>,
    input: RenameScannerInput,
) -> AppResult<()> {
    let conn = db
        .0
        .lock()
        .map_err(|_| AppError::new("DB_ERROR", "No se pudo bloquear la base de datos."))?;
    settings_rename_scanner_svc(&conn, input)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;

    fn temp_app_dir(label: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "maquina_stockear_settings_test_{}_{}",
            label,
            db::new_id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn settings_get_and_update_validate_and_gate_admin_timeout() {
        let db = Db::open_in_memory().unwrap();
        let conn = db.0.lock().unwrap();
        let dir = temp_app_dir("update");
        let paths = AppPaths::from_app_data_dir(dir.clone());
        let cat = CatalogDb::unavailable();

        let initial = settings_get_svc(&conn, &paths, &cat).unwrap();
        assert_eq!(initial.business_name, None);
        assert_eq!(initial.expiry_alert_days, 14);
        assert!(!initial.has_admin_password);

        // Save valid settings
        let updated = settings_update_svc(
            &conn,
            &paths,
            &cat,
            UpdateAppSettingsInput {
                business_name: Some("  Almacén Don Pepe  ".into()),
                expiry_alert_days: 21,
                cost_alert_pct: 7.5,
                low_margin_pct: 15.0,
                admin_timeout_min: Some(20),
            },
            false,
        )
        .unwrap();
        assert_eq!(updated.business_name.as_deref(), Some("Almacén Don Pepe"));
        assert_eq!(updated.expiry_alert_days, 21);
        assert_eq!(updated.cost_alert_pct, 7.5);
        assert_eq!(updated.low_margin_pct, 15.0);
        assert_eq!(updated.admin_timeout_min, 20);

        // Once password exists, changing admin timeout requires unlocked admin
        conn.execute(
            "INSERT INTO app_config (key, value) VALUES ('admin_password_hash', 'dummy-hash')",
            [],
        )
        .unwrap();
        let err = settings_update_svc(
            &conn,
            &paths,
            &cat,
            UpdateAppSettingsInput {
                business_name: None,
                expiry_alert_days: 21,
                cost_alert_pct: 7.5,
                low_margin_pct: 15.0,
                admin_timeout_min: Some(5),
            },
            false,
        )
        .unwrap_err();
        assert_eq!(err.code, "ADMIN_REQUIRED");

        // Unlocked updates timeout and clears business_name with empty string
        let after = settings_update_svc(
            &conn,
            &paths,
            &cat,
            UpdateAppSettingsInput {
                business_name: Some("   ".into()),
                expiry_alert_days: 10,
                cost_alert_pct: 5.0,
                low_margin_pct: 10.0,
                admin_timeout_min: Some(15),
            },
            true,
        )
        .unwrap();
        assert_eq!(after.business_name, None);
        assert_eq!(after.admin_timeout_min, 15);

        // Invalid range rejected
        let bad = settings_update_svc(
            &conn,
            &paths,
            &cat,
            UpdateAppSettingsInput {
                business_name: None,
                expiry_alert_days: 0,
                cost_alert_pct: 5.0,
                low_margin_pct: 10.0,
                admin_timeout_min: None,
            },
            true,
        )
        .unwrap_err();
        assert_eq!(bad.code, "VALIDATION_ERROR");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rename_scanner_validates_and_updates() {
        let db = Db::open_in_memory().unwrap();
        let conn = db.0.lock().unwrap();
        conn.execute(
            "INSERT INTO scanner (id, name, code, created_at) VALUES ('sc1', 'Viejo', 'C1', '2026-01-01T00:00:00Z')",
            [],
        )
        .unwrap();

        assert_eq!(
            settings_rename_scanner_svc(
                &conn,
                RenameScannerInput {
                    scanner_id: "sc1".into(),
                    name: "   ".into(),
                },
            )
            .unwrap_err()
            .code,
            "VALIDATION_ERROR"
        );

        settings_rename_scanner_svc(
            &conn,
            RenameScannerInput {
                scanner_id: "sc1".into(),
                name: "Caja principal".into(),
            },
        )
        .unwrap();

        let renamed: String = conn
            .query_row("SELECT name FROM scanner WHERE id = 'sc1'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(renamed, "Caja principal");
    }
}
