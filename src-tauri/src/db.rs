use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use rusqlite::Connection;
use rusqlite_migration::{Migrations, M};
use uuid::Uuid;

#[derive(Debug)]
pub enum DbError {
    Io(std::io::Error),
    Sqlite(rusqlite::Error),
    Migration(rusqlite_migration::Error),
}

impl fmt::Display for DbError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(err) => write!(f, "database filesystem error: {err}"),
            Self::Sqlite(err) => write!(f, "sqlite error: {err}"),
            Self::Migration(err) => write!(f, "database migration error: {err}"),
        }
    }
}

impl std::error::Error for DbError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(err) => Some(err),
            Self::Sqlite(err) => Some(err),
            Self::Migration(err) => Some(err),
        }
    }
}

impl From<std::io::Error> for DbError {
    fn from(err: std::io::Error) -> Self {
        Self::Io(err)
    }
}

impl From<rusqlite::Error> for DbError {
    fn from(err: rusqlite::Error) -> Self {
        Self::Sqlite(err)
    }
}

impl From<rusqlite_migration::Error> for DbError {
    fn from(err: rusqlite_migration::Error) -> Self {
        Self::Migration(err)
    }
}

/// Managed SQLite connection wrapper.
pub struct Db(pub Mutex<Connection>);

/// Application filesystem paths used for local product images and offline data.
#[derive(Debug, Clone)]
pub struct AppPaths {
    pub app_data_dir: PathBuf,
    pub product_images_dir: PathBuf,
}

impl AppPaths {
    pub fn from_app_data_dir(app_data_dir: PathBuf) -> Self {
        let product_images_dir = app_data_dir.join("product_images");
        Self {
            app_data_dir,
            product_images_dir,
        }
    }

    pub fn resolve_product_image(&self, rel_path: Option<&str>) -> Option<String> {
        let rel = rel_path?.trim();
        if rel.is_empty() {
            return None;
        }
        let abs = self.app_data_dir.join(rel);
        if abs.is_file() {
            Some(
                crate::util::clean_abs_path(&abs)
                    .to_string_lossy()
                    .to_string(),
            )
        } else {
            None
        }
    }
}

/// Generates a time-ordered UUID v7 string for primary keys.
pub fn new_id() -> String {
    Uuid::now_v7().to_string()
}

/// Returns current UTC timestamp in ISO 8601 format (`YYYY-MM-DDTHH:MM:SSZ`) via SQLite.
pub fn now_utc_iso(conn: &Connection) -> Result<String, rusqlite::Error> {
    conn.query_row("SELECT strftime('%Y-%m-%dT%H:%M:%SZ', 'now')", [], |r| r.get(0))
}

/// Returns current local date (`YYYY-MM-DD`) via SQLite.
pub fn today_local_iso(conn: &Connection) -> Result<String, rusqlite::Error> {
    conn.query_row("SELECT date('now', 'localtime')", [], |r| r.get(0))
}

/// Returns `[start_utc, end_utc)` bounds for the current local calendar day in UTC ISO 8601.
pub fn local_day_utc_bounds(conn: &Connection) -> Result<(String, String), rusqlite::Error> {
    conn.query_row(
        "SELECT
            strftime('%Y-%m-%dT%H:%M:%SZ', 'now', 'localtime', 'start of day', 'utc'),
            strftime('%Y-%m-%dT%H:%M:%SZ', 'now', 'localtime', 'start of day', '+1 day', 'utc')",
        [],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )
}

/// Computes line total in cents from base-unit quantity, unit price in cents, and unit scale.
pub fn compute_line_total_cents(quantity: i64, unit_price_cents: i64, unit_scale: i64) -> i64 {
    let scale = unit_scale.max(1) as i128;
    ((quantity as i128 * unit_price_cents as i128 + scale / 2) / scale) as i64
}

/// Current schema version managed by `rusqlite_migration` (`PRAGMA user_version`).
pub const LATEST_SCHEMA_VERSION: i64 = 2;

/// Returns the ordered schema migrations managed via SQLite `PRAGMA user_version`.
pub fn migrations() -> Migrations<'static> {
    Migrations::new(vec![
        M::up(include_str!("../migrations/0001_initial.sql")),
        M::up(include_str!(
            "../migrations/0002_purchase_cost_modes_and_iva.sql"
        )),
    ])
}

fn configure_connection(conn: &Connection) -> Result<(), rusqlite::Error> {
    conn.execute_batch(
        "PRAGMA journal_mode = WAL;
         PRAGMA foreign_keys = ON;
         PRAGMA busy_timeout = 5000;",
    )
}

fn run_migrations_safely(conn: &mut Connection) -> Result<(), DbError> {
    conn.execute_batch("PRAGMA foreign_keys = OFF;")?;
    let res = migrations().to_latest(conn);
    conn.execute_batch("PRAGMA foreign_keys = ON;")?;
    res?;
    Ok(())
}

/// Opens (or creates) a SQLite connection, applies PRAGMAs, and runs pending migrations.
pub fn open_connection(path: &Path) -> Result<Connection, DbError> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)?;
    }

    let mut conn = Connection::open(path)?;
    configure_connection(&conn)?;
    run_migrations_safely(&mut conn)?;

    Ok(conn)
}

impl Db {
    /// Opens (or creates) the SQLite database file, applies PRAGMAs, and runs pending migrations.
    pub fn open(path: &Path) -> Result<Self, DbError> {
        let conn = open_connection(path)?;
        Ok(Self(Mutex::new(conn)))
    }

    /// Opens an in-memory SQLite database with PRAGMAs and migrations applied (for tests).
    pub fn open_in_memory() -> Result<Self, DbError> {
        let mut conn = Connection::open_in_memory()?;
        configure_connection(&conn)?;
        run_migrations_safely(&mut conn)?;

        Ok(Self(Mutex::new(conn)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrations_are_valid() {
        assert!(migrations().validate().is_ok());
    }

    #[test]
    fn initial_schema_applies_and_seeds_units() {
        let db = Db::open_in_memory().expect("in-memory db should open and migrate");
        let conn = db.0.lock().expect("db mutex should not be poisoned");

        let user_version: i64 = conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .expect("query user_version");
        assert_eq!(user_version, 2);

        let v2_cols: i64 = conn
            .query_row(
                "SELECT
                    (SELECT COUNT(*) FROM pragma_table_info('draft_purchase') WHERE name = 'default_iva_bps') +
                    (SELECT COUNT(*) FROM pragma_table_info('draft_purchase_item') WHERE name IN ('cost_input_mode', 'cost_input_cents', 'discount_bps', 'iva_bps', 'line_total_cents')) +
                    (SELECT COUNT(*) FROM pragma_table_info('purchase_item') WHERE name IN ('discount_bps', 'iva_bps'))",
                [],
                |row| row.get(0),
            )
            .expect("check migration 0002 columns");
        assert_eq!(v2_cols, 8);

        let pres_table: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'product_presentation'",
                [],
                |row| row.get(0),
            )
            .expect("check product_presentation");
        assert_eq!(pres_table, 1);

        let batch_mcents: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('batch') WHERE name = 'unit_cost_mcents'",
                [],
                |row| row.get(0),
            )
            .expect("check batch.unit_cost_mcents");
        assert_eq!(batch_mcents, 1);

        let sale_item_pres: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('sale_item') WHERE name IN ('presentation_id', 'pack_count')",
                [],
                |row| row.get(0),
            )
            .expect("check sale_item presentation columns");
        assert_eq!(sale_item_pres, 2);

        let doc_type_cols: i64 = conn
            .query_row(
                "SELECT
                    (SELECT COUNT(*) FROM pragma_table_info('purchase') WHERE name = 'document_type') +
                    (SELECT COUNT(*) FROM pragma_table_info('draft_purchase') WHERE name = 'document_type')",
                [],
                |row| row.get(0),
            )
            .expect("check document_type removed");
        assert_eq!(doc_type_cols, 0);

        let has_sup_doc_idx: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'index' AND name = 'ix_purchase_supplier_doc'",
                [],
                |row| row.get(0),
            )
            .expect("check ix_purchase_supplier_doc");
        assert_eq!(has_sup_doc_idx, 1);

        let cost_alert_val: String = conn
            .query_row(
                "SELECT value FROM app_config WHERE key = 'cost_alert_pct'",
                [],
                |row| row.get(0),
            )
            .expect("check cost_alert_pct");
        assert_eq!(cost_alert_val, "5");

        for (key, expected) in [
            ("admin_timeout_min", "10"),
            ("expiry_alert_days", "14"),
            ("low_margin_pct", "10"),
        ] {
            let val: String = conn
                .query_row(
                    "SELECT value FROM app_config WHERE key = ?1",
                    [key],
                    |row| row.get(0),
                )
                .unwrap_or_else(|_| panic!("missing app_config seed {key}"));
            assert_eq!(val, expected);
        }

        let new_schema_checks: i64 = conn
            .query_row(
                "SELECT
                    (SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'price_adjustment') +
                    (SELECT COUNT(*) FROM pragma_table_info('product') WHERE name = 'brand') +
                    (SELECT COUNT(*) FROM pragma_table_info('sale_price') WHERE name IN ('source', 'adjustment_id'))",
                [],
                |row| row.get(0),
            )
            .expect("check price_adjustment, brand, sale_price columns");
        assert_eq!(new_schema_checks, 4);

        let stock_inicial_sys: i64 = conn
            .query_row(
                "SELECT is_system FROM supplier WHERE name = 'Stock inicial' AND is_deleted = 0",
                [],
                |row| row.get(0),
            )
            .expect("check Stock inicial is_system");
        assert_eq!(stock_inicial_sys, 1);

        let has_image_path: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('product') WHERE name = 'image_path'",
                [],
                |row| row.get(0),
            )
            .expect("check product.image_path");
        assert_eq!(has_image_path, 1);

        let draft_tables: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name IN ('draft_purchase', 'draft_purchase_item', 'draft_price_change', 'purchase_price_change')",
                [],
                |row| row.get(0),
            )
            .expect("check draft & price change tables");
        assert_eq!(draft_tables, 4);

        let removed_sale_price_cols: i64 = conn
            .query_row(
                "SELECT
                    (SELECT COUNT(*) FROM pragma_table_info('purchase_item') WHERE name IN ('prev_sale_price_cents', 'new_sale_price_cents')) +
                    (SELECT COUNT(*) FROM pragma_table_info('draft_purchase_item') WHERE name = 'new_sale_price_cents')",
                [],
                |row| row.get(0),
            )
            .expect("check removed sale price columns");
        assert_eq!(removed_sale_price_cols, 0);

        let foreign_keys: i64 = conn
            .query_row("PRAGMA foreign_keys", [], |row| row.get(0))
            .expect("query foreign_keys");
        assert_eq!(foreign_keys, 1);

        let mut stmt = conn
            .prepare("SELECT id, code, scale FROM unit ORDER BY code")
            .expect("prepare unit query");
        let units: Vec<(String, String, i64)> = stmt
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
            .expect("query units")
            .collect::<Result<Vec<_>, _>>()
            .expect("collect units");

        assert_eq!(
            units,
            vec![
                (
                    "0192f3a0-0000-7000-8000-000000000002".to_string(),
                    "KG".to_string(),
                    1000
                ),
                (
                    "0192f3a0-0000-7000-8000-000000000003".to_string(),
                    "LITER".to_string(),
                    1000
                ),
                (
                    "0192f3a0-0000-7000-8000-000000000001".to_string(),
                    "UNIT".to_string(),
                    1
                ),
            ]
        );

        let stock_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM v_stock", [], |row| row.get(0))
            .expect("query v_stock");
        assert_eq!(stock_count, 0);

        let low_stock_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM v_low_stock", [], |row| row.get(0))
            .expect("query v_low_stock");
        assert_eq!(low_stock_count, 0);

        let expiring_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM v_expiring_batches", [], |row| row.get(0))
            .expect("query v_expiring_batches");
        assert_eq!(expiring_count, 0);

        assert_eq!(new_id().len(), 36);
    }

    #[test]
    fn purchase_item_no_expiry_is_unique_and_expiring_view_excludes_deleted_products() {
        let db = Db::open_in_memory().expect("in-memory db should open and migrate");
        let conn = db.0.lock().expect("db mutex should not be poisoned");

        let unit_id: String = conn
            .query_row("SELECT id FROM unit WHERE code = 'UNIT'", [], |row| row.get(0))
            .expect("UNIT seed must exist");

        let supplier_id = new_id();
        let purchase_id = new_id();
        let active_product_id = new_id();
        let deleted_product_id = new_id();
        let now = "2026-12-05T00:00:00Z";

        conn.execute(
            "INSERT INTO supplier (id, name, created_at) VALUES (?1, 'Proveedor', ?2)",
            (&supplier_id, now),
        )
        .expect("insert supplier");

        conn.execute(
            "INSERT INTO purchase (id, supplier_id, purchase_date, total_cents, created_at)
             VALUES (?1, ?2, ?3, 1000, ?3)",
            (&purchase_id, &supplier_id, now),
        )
        .expect("insert purchase");

        conn.execute(
            "INSERT INTO product (id, name, unit_id, is_perishable, is_deleted, created_at, updated_at)
             VALUES (?1, 'Activo', ?2, 1, 0, ?3, ?3)",
            (&active_product_id, &unit_id, now),
        )
        .expect("insert active product");

        conn.execute(
            "INSERT INTO product (id, name, unit_id, is_perishable, is_deleted, created_at, updated_at)
             VALUES (?1, 'Borrado', ?2, 1, 1, ?3, ?3)",
            (&deleted_product_id, &unit_id, now),
        )
        .expect("insert deleted product");

        let active_pres_id = new_id();
        conn.execute(
            "INSERT INTO product_presentation (id, product_id, name, units_per_pack, barcode, is_base, is_deleted, created_at)
             VALUES (?1, ?2, 'Unidad', 1, NULL, 1, 0, ?3)",
            (&active_pres_id, &active_product_id, now),
        )
        .expect("insert base presentation");

        conn.execute(
            "INSERT INTO purchase_item (id, purchase_id, product_id, presentation_id, pack_count, quantity, line_total_cents, expiry_date)
             VALUES (?1, ?2, ?3, ?4, 5, 5, 500, NULL)",
            (new_id(), &purchase_id, &active_product_id, &active_pres_id),
        )
        .expect("first non-perishable purchase_item should succeed");

        let duplicate_err = conn.execute(
            "INSERT INTO purchase_item (id, purchase_id, product_id, presentation_id, pack_count, quantity, line_total_cents, expiry_date)
             VALUES (?1, ?2, ?3, ?4, 3, 3, 300, NULL)",
            (new_id(), &purchase_id, &active_product_id, &active_pres_id),
        );
        assert!(
            duplicate_err.is_err(),
            "duplicate (purchase_id, product_id, presentation_id) with NULL expiry_date must fail"
        );

        let active_batch_id = new_id();
        conn.execute(
            "INSERT INTO batch (id, product_id, expiry_date, quantity, unit_cost_mcents, received_at)
             VALUES (?1, ?2, date('now', '+2 days'), 4, 100000, ?3)",
            (&active_batch_id, &active_product_id, now),
        )
        .expect("insert active expiring batch");

        conn.execute(
            "INSERT INTO batch (id, product_id, expiry_date, quantity, unit_cost_mcents, received_at)
             VALUES (?1, ?2, date('now', '+2 days'), 4, 100000, ?3)",
            (new_id(), &deleted_product_id, now),
        )
        .expect("insert deleted product expiring batch");

        let expiring_ids: Vec<String> = conn
            .prepare("SELECT batch_id FROM v_expiring_batches")
            .expect("prepare v_expiring_batches")
            .query_map([], |row| row.get(0))
            .expect("query v_expiring_batches")
            .collect::<Result<Vec<_>, _>>()
            .expect("collect expiring batch ids");

        assert_eq!(expiring_ids, vec![active_batch_id]);
    }
}
