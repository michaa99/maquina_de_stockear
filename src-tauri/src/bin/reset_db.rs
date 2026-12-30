use std::ffi::OsString;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use maquina_de_stockear_lib::db::Db;

const APP_IDENTIFIER: &str = "com.michaa99.maquina-de-stockear";

struct CliArgs {
    db_path: Option<PathBuf>,
    yes: bool,
    keep_images: bool,
}

fn parse_args() -> Result<CliArgs, String> {
    let mut db_path = None;
    let mut yes = false;
    let mut keep_images = false;

    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--yes" | "-y" => yes = true,
            "--keep-images" => keep_images = true,
            "--db" => {
                let val = args
                    .next()
                    .ok_or_else(|| "Falta la ruta después de --db".to_string())?;
                db_path = Some(PathBuf::from(val));
            }
            "--help" | "-h" => {
                println!(
                    "Uso: reset_db [--db <ruta_stock.db>] [--yes] [--keep-images]\n\
                     Por defecto reinicia %APPDATA%/{APP_IDENTIFIER}/stock.db."
                );
                std::process::exit(0);
            }
            other => {
                return Err(format!("Argumento desconocido: {other}"));
            }
        }
    }

    Ok(CliArgs {
        db_path,
        yes,
        keep_images,
    })
}

fn default_db_path() -> Result<PathBuf, String> {
    if let Some(appdata) = std::env::var_os("APPDATA") {
        return Ok(PathBuf::from(appdata).join(APP_IDENTIFIER).join("stock.db"));
    }
    if let Some(xdg) = std::env::var_os("XDG_DATA_HOME") {
        return Ok(PathBuf::from(xdg).join(APP_IDENTIFIER).join("stock.db"));
    }
    if let Some(home) = std::env::var_os("HOME") {
        return Ok(PathBuf::from(home)
            .join(".local")
            .join("share")
            .join(APP_IDENTIFIER)
            .join("stock.db"));
    }
    Err("No se pudo determinar el directorio APPDATA para localizar stock.db.".to_string())
}

fn sqlite_sidecar_path(db_path: &Path, suffix: &str) -> PathBuf {
    let mut os: OsString = db_path.as_os_str().to_os_string();
    os.push(suffix);
    PathBuf::from(os)
}

fn remove_file_if_exists(path: &Path) -> Result<bool, String> {
    if !path.exists() {
        return Ok(false);
    }
    std::fs::remove_file(path).map_err(|e| {
        format!(
            "No se pudo borrar '{}': {e}. Cerrá maquina_de_stockear / tauri dev si está abierto y volvé a intentar.",
            path.display()
        )
    })?;
    Ok(true)
}

fn clean_product_images_dir(dir: &Path) -> Result<usize, String> {
    if !dir.is_dir() {
        return Ok(0);
    }
    let mut removed = 0usize;
    let entries = std::fs::read_dir(dir)
        .map_err(|e| format!("No se pudo leer '{}': {e}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("Error leyendo entrada en '{}': {e}", dir.display()))?;
        let path = entry.path();
        if path.is_dir() {
            std::fs::remove_dir_all(&path)
                .map_err(|e| format!("No se pudo borrar directorio '{}': {e}", path.display()))?;
            removed += 1;
        } else {
            std::fs::remove_file(&path)
                .map_err(|e| format!("No se pudo borrar archivo '{}': {e}", path.display()))?;
            removed += 1;
        }
    }
    Ok(removed)
}

struct ResetSummary {
    db_path: PathBuf,
    deleted_files: usize,
    deleted_images: usize,
    user_version: i64,
    units_count: i64,
}

fn reset_database_at(db_path: &Path, clean_images: bool) -> Result<ResetSummary, String> {
    let mut deleted_files = 0usize;
    for candidate in [
        db_path.to_path_buf(),
        sqlite_sidecar_path(db_path, "-wal"),
        sqlite_sidecar_path(db_path, "-shm"),
    ] {
        if remove_file_if_exists(&candidate)? {
            deleted_files += 1;
        }
    }

    let mut deleted_images = 0usize;
    if clean_images {
        if let Some(app_dir) = db_path.parent().filter(|p| !p.as_os_str().is_empty()) {
            let images_dir = app_dir.join("product_images");
            deleted_images = clean_product_images_dir(&images_dir)?;
        }
    }

    let db = Db::open(db_path)
        .map_err(|e| format!("Error al recrear la base de datos en '{}': {e}", db_path.display()))?;
    let conn = db
        .0
        .lock()
        .map_err(|_| "Mutex de SQLite envenenado tras recrear la base.".to_string())?;

    let user_version: i64 = conn
        .query_row("PRAGMA user_version;", [], |r| r.get(0))
        .map_err(|e| format!("Error leyendo PRAGMA user_version: {e}"))?;
    let units_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM unit;", [], |r| r.get(0))
        .map_err(|e| format!("Error contando registros en unit: {e}"))?;

    Ok(ResetSummary {
        db_path: db_path.to_path_buf(),
        deleted_files,
        deleted_images,
        user_version,
        units_count,
    })
}

fn confirm_interactively(db_path: &Path, clean_images: bool) -> Result<bool, String> {
    println!("ATENCIÓN: Se va a eliminar y volver a crear la base de datos local:");
    println!("  - Base SQLite: {}", db_path.display());
    println!("  - Archivos WAL/SHM asociados (-wal, -shm)");
    if clean_images {
        if let Some(app_dir) = db_path.parent() {
            println!(
                "  - Imágenes de productos en: {}",
                app_dir.join("product_images").display()
            );
        }
    }
    println!("  - La carpeta catalogo/ (Open Food Facts) NO se modifica.");
    print!("Escribí \"SI\" para confirmar: ");
    io::stdout()
        .flush()
        .map_err(|e| format!("Error de salida estándar: {e}"))?;

    let mut input = String::new();
    io::stdin()
        .read_line(&mut input)
        .map_err(|e| format!("Error leyendo confirmación: {e}"))?;

    Ok(input.trim().eq_ignore_ascii_case("SI"))
}

fn run() -> Result<(), String> {
    let args = parse_args()?;
    let db_path = match args.db_path {
        Some(p) => p,
        None => default_db_path()?,
    };
    let clean_images = !args.keep_images;

    if !args.yes && !confirm_interactively(&db_path, clean_images)? {
        return Err("Operación cancelada por el usuario (no se modificó la base).".to_string());
    }

    let summary = reset_database_at(&db_path, clean_images)?;
    println!("Base recreada correctamente:");
    println!("  Ruta: {}", summary.db_path.display());
    println!(
        "  Archivos previos eliminados: {} (imágenes limpiadas: {})",
        summary.deleted_files, summary.deleted_images
    );
    println!("  PRAGMA user_version: {}", summary.user_version);
    println!("  Unidades iniciales cargadas: {}", summary.units_count);
    Ok(())
}

fn main() {
    if let Err(err) = run() {
        eprintln!("{err}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reset_database_at_recreates_schema_cleans_images_and_preserves_catalog() {
        let temp_root = std::env::temp_dir().join(format!(
            "maquina_stockear_reset_test_{}",
            uuid::Uuid::now_v7()
        ));
        let images_dir = temp_root.join("product_images");
        let catalog_dir = temp_root.join("catalogo");
        std::fs::create_dir_all(&images_dir).expect("create product_images");
        std::fs::create_dir_all(&catalog_dir).expect("create catalogo");

        let db_path = temp_root.join("stock.db");
        let wal_path = sqlite_sidecar_path(&db_path, "-wal");
        let shm_path = sqlite_sidecar_path(&db_path, "-shm");
        let dummy_img = images_dir.join("prod1.jpg");
        let dummy_cat = catalog_dir.join("catalogo_off.db");

        std::fs::write(&db_path, b"old db").expect("write old db");
        std::fs::write(&wal_path, b"old wal").expect("write old wal");
        std::fs::write(&shm_path, b"old shm").expect("write old shm");
        std::fs::write(&dummy_img, b"img").expect("write dummy image");
        std::fs::write(&dummy_cat, b"catalog").expect("write catalog");

        let summary = reset_database_at(&db_path, true).expect("reset_database_at should succeed");

        assert_eq!(
            summary.user_version,
            maquina_de_stockear_lib::db::LATEST_SCHEMA_VERSION
        );
        assert_eq!(summary.units_count, 3);
        assert_eq!(summary.deleted_files, 3);
        assert_eq!(summary.deleted_images, 1);
        assert!(db_path.is_file());
        assert!(!wal_path.exists());
        assert!(!shm_path.exists());
        assert!(images_dir.is_dir());
        assert!(!dummy_img.exists());
        assert!(dummy_cat.is_file());

        let conn = rusqlite::Connection::open(&db_path).expect("reopened db");
        let unit_codes: Vec<String> = conn
            .prepare("SELECT code FROM unit ORDER BY code")
            .expect("prepare")
            .query_map([], |r| r.get(0))
            .expect("query")
            .map(|r| r.expect("row"))
            .collect();
        assert_eq!(unit_codes, vec!["KG", "LITER", "UNIT"]);

        drop(conn);
        let _ = std::fs::remove_dir_all(&temp_root);
    }
}
