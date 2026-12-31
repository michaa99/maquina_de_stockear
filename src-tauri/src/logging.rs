use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use tauri::State;
use tauri_plugin_opener::OpenerExt;

use crate::db::AppPaths;
use crate::error::{AppError, AppResult};

pub const LOG_DIR_NAME: &str = "logs";
pub const LOG_FILE_NAME: &str = "mstocker.log";
const MAX_LOG_BYTES: u64 = 2 * 1024 * 1024;
const MAX_ROTATED_FILES: usize = 3;

static LOG_PATH: OnceLock<PathBuf> = OnceLock::new();
static LOG_LOCK: Mutex<()> = Mutex::new(());

/// Converts Unix epoch seconds into `YYYY-MM-DD HH:MM:SS UTC` using Howard Hinnant's civil-from-days algorithm.
fn format_unix_utc(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let hour = rem / 3_600;
    let minute = (rem % 3_600) / 60;
    let second = rem % 60;

    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + if month <= 2 { 1 } else { 0 };

    format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02} UTC")
}

fn utc_timestamp_now() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format_unix_utc(secs)
}

fn rotated_path(base: &Path, idx: usize) -> PathBuf {
    let name = base
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(LOG_FILE_NAME);
    base.with_file_name(format!("{name}.{idx}"))
}

fn rotate_if_needed(path: &Path, max_bytes: u64) {
    let Ok(meta) = fs::metadata(path) else {
        return;
    };
    if meta.len() < max_bytes {
        return;
    }
    for idx in (1..MAX_ROTATED_FILES).rev() {
        let src = rotated_path(path, idx);
        let dst = rotated_path(path, idx + 1);
        if src.exists() {
            let _ = fs::remove_file(&dst);
            let _ = fs::rename(&src, &dst);
        }
    }
    let first = rotated_path(path, 1);
    let _ = fs::remove_file(&first);
    let _ = fs::rename(path, &first);
}

fn write_line_to_file(path: &Path, max_bytes: u64, level: &str, target: &str, message: &str) {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    rotate_if_needed(path, max_bytes);

    let sanitized = message.replace('\r', "").replace('\n', "\\n");
    let line = format!("[{}] [{level}] [{target}] {sanitized}\n", utc_timestamp_now());

    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = file.write_all(line.as_bytes());
    }
}

pub fn init(app_data_dir: &Path) {
    let logs_dir = app_data_dir.join(LOG_DIR_NAME);
    let _ = fs::create_dir_all(&logs_dir);
    let log_file = logs_dir.join(LOG_FILE_NAME);
    let _ = LOG_PATH.set(log_file);

    let prev_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let thread_name = std::thread::current()
            .name()
            .unwrap_or("unnamed")
            .to_string();
        let location = info
            .location()
            .map(|l| format!("{}:{}", l.file(), l.line()))
            .unwrap_or_else(|| "unknown".to_string());
        let payload = if let Some(s) = info.payload().downcast_ref::<&str>() {
            (*s).to_string()
        } else if let Some(s) = info.payload().downcast_ref::<String>() {
            s.clone()
        } else {
            "non-string panic payload".to_string()
        };
        log_line(
            "PANIC",
            "rust",
            &format!("thread={thread_name} location={location} payload={payload}"),
        );
        prev_hook(info);
    }));

    log_line(
        "INFO",
        "app",
        &format!("MStocker v{} started", env!("CARGO_PKG_VERSION")),
    );
}

pub fn log_line(level: &str, target: &str, message: &str) {
    #[cfg(debug_assertions)]
    eprintln!("[{level}] [{target}] {message}");

    let Some(path) = LOG_PATH.get() else {
        return;
    };
    let Ok(_guard) = LOG_LOCK.lock() else {
        return;
    };
    write_line_to_file(path, MAX_LOG_BYTES, level, target, message);
}

#[tauri::command]
pub fn log_frontend_error(message: String, stack: Option<String>) {
    let full = match stack.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(st) => format!("{message} | stack: {st}"),
        None => message,
    };
    log_line("ERROR", "frontend", &full);
}

#[tauri::command]
pub fn open_logs_folder(app: tauri::AppHandle, app_paths: State<'_, AppPaths>) -> AppResult<()> {
    let logs_dir = app_paths.app_data_dir.join(LOG_DIR_NAME);
    fs::create_dir_all(&logs_dir)
        .map_err(|e| AppError::db("No se pudo crear la carpeta de logs", e))?;
    app.opener()
        .open_path(logs_dir.to_string_lossy().to_string(), None::<&str>)
        .map_err(|e| AppError::new("OPENER_ERROR", format!("No se pudo abrir la carpeta de logs: {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn write_and_rotate_log_file_at_threshold() {
        let dir = std::env::temp_dir().join(format!("mstocker_log_test_{}", crate::db::new_id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join(LOG_FILE_NAME);

        // Write lines until rotation triggers with small threshold.
        for i in 0..5 {
            write_line_to_file(&path, 80, "INFO", "test", &format!("mensaje de prueba numero {i} con relleno"));
        }

        assert!(path.is_file());
        let rot1 = rotated_path(&path, 1);
        assert!(rot1.is_file(), "expected rotated log file .1");
        let content = fs::read_to_string(&rot1).unwrap();
        assert!(content.contains("[INFO] [test]"));

        // Verify timestamp formatting on Unix epoch.
        assert_eq!(format_unix_utc(0), "1970-01-01 00:00:00 UTC");
        assert_eq!(format_unix_utc(1_767_225_600), "2026-01-01 00:00:00 UTC");

        let _ = fs::remove_dir_all(&dir);
    }
}
