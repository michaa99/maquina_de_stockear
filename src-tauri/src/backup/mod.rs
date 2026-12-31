use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use rusqlite::{Connection, OpenFlags, OptionalExtension};
use serde::{Deserialize, Serialize};
use tauri::{Emitter, Manager, State};
use tauri_plugin_opener::OpenerExt;

use crate::admin::AdminState;
use crate::carts::CartStore;
use crate::db::{self, AppPaths, Db};
use crate::error::{AppError, AppResult};
use crate::util;

const KEY_AUTO_ENABLED: &str = "backup_auto_enabled";
const KEY_INTERVAL_MIN: &str = "backup_interval_min";
const KEY_KEEP_COUNT: &str = "backup_keep_count";
const KEY_SYNC_IMAGES: &str = "backup_sync_images";
const KEY_TARGETS_JSON: &str = "backup_targets_json";

pub const USB_BACKUP_SUBDIR: &str = "MaquinaDeStockear_Backups";
pub const USB_MARKER_FILENAME: &str = ".backup_target.json";
const BACKUP_FILE_PREFIX: &str = "stock_backup_";
const DEFAULT_INTERVAL_MIN: i64 = 10;
const DEFAULT_KEEP_COUNT: usize = 20;
const WORKER_POLL_SECS: u64 = 30;

#[derive(Debug, Default)]
pub struct BackupState {
    pub running: AtomicBool,
    pub target_synced_changes: Mutex<HashMap<String, (u64, Instant)>>,
    pub last_settled_changes: Mutex<Option<u64>>,
}

impl BackupState {
    fn mark_settled(&self, total_changes: u64, synced_target_ids: &[String]) {
        if let Ok(mut settled) = self.last_settled_changes.lock() {
            *settled = Some(total_changes);
        }
        if !synced_target_ids.is_empty() {
            if let Ok(mut map) = self.target_synced_changes.lock() {
                let now = Instant::now();
                for id in synced_target_ids {
                    map.insert(id.clone(), (total_changes, now));
                }
            }
        }
    }

    fn note_metadata_write(&self, total_changes: u64, previous_settled: Option<u64>) {
        // If DB only changed because we updated backup metadata, advance last_settled_changes
        // and any targets that were already caught up to previous_settled.
        if let Ok(mut settled) = self.last_settled_changes.lock() {
            *settled = Some(total_changes);
        }
        if let Some(prev) = previous_settled {
            if let Ok(mut map) = self.target_synced_changes.lock() {
                for entry in map.values_mut() {
                    if entry.0 == prev {
                        entry.0 = total_changes;
                    }
                }
            }
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct UsbMarkerFile {
    marker_id: String,
    label: String,
    app: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupTargetRecord {
    pub id: String,
    /// `"USB"` | `"FOLDER"`
    pub kind: String,
    pub label: String,
    pub folder_path: Option<String>,
    pub usb_marker_id: Option<String>,
    pub usb_volume_serial: Option<u32>,
    pub last_drive_letter: Option<String>,
    pub enabled: bool,
    pub last_backup_at: Option<String>,
    pub last_backup_file: Option<String>,
    pub last_error: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone)]
pub struct MountedDrive {
    pub drive_letter: String,
    pub root_path: PathBuf,
    pub volume_label: String,
    /// `"USB"` | `"FIXED"`
    pub drive_kind: String,
    pub volume_serial: u32,
    pub free_bytes: u64,
    pub total_bytes: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupTargetStatusDto {
    pub id: String,
    pub kind: String,
    pub label: String,
    pub folder_path: Option<String>,
    pub usb_marker_id: Option<String>,
    pub usb_volume_serial: Option<u32>,
    pub last_drive_letter: Option<String>,
    pub enabled: bool,
    pub last_backup_at: Option<String>,
    pub last_backup_file: Option<String>,
    pub last_error: Option<String>,
    pub created_at: String,
    pub connected: bool,
    pub resolved_path: Option<String>,
    pub backup_count: usize,
    pub free_bytes: Option<u64>,
    pub total_bytes: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DetectedDriveDto {
    pub drive_letter: String,
    pub volume_label: String,
    pub drive_kind: String,
    pub volume_serial: u32,
    pub free_bytes: u64,
    pub total_bytes: u64,
    pub already_registered_target_id: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SuggestedCloudFolderDto {
    pub label: String,
    pub path: String,
    pub already_registered: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupConfigDto {
    pub auto_enabled: bool,
    pub interval_min: i64,
    pub keep_count: usize,
    pub sync_images: bool,
    pub running: bool,
    pub targets: Vec<BackupTargetStatusDto>,
    pub detected_drives: Vec<DetectedDriveDto>,
    pub suggested_cloud_folders: Vec<SuggestedCloudFolderDto>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupTargetRunOutcomeDto {
    pub target_id: String,
    pub label: String,
    /// `"OK"` | `"SKIPPED_OFFLINE"` | `"SKIPPED_DISABLED"` | `"ERROR"`
    pub status: String,
    pub file_name: Option<String>,
    pub images_copied: usize,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupRunResultDto {
    pub outcomes: Vec<BackupTargetRunOutcomeDto>,
    pub config: BackupConfigDto,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateBackupPolicyInput {
    pub auto_enabled: bool,
    pub interval_min: i64,
    pub keep_count: usize,
    pub sync_images: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegisterUsbInput {
    pub drive_letter: String,
    pub label: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddFolderTargetInput {
    pub path: String,
    pub label: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToggleBackupTargetInput {
    pub target_id: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoveBackupTargetInput {
    pub target_id: String,
}

pub fn is_google_drive_root(root: &Path, volume_label: &str) -> bool {
    volume_label.to_lowercase().contains("google drive")
        || root.join("Mi unidad").is_dir()
        || root.join("My Drive").is_dir()
}

pub fn resolve_picked_folder_path(picked: &Path) -> PathBuf {
    let name = picked
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_lowercase();
    if name.contains("backup") || name.contains("stockear") {
        picked.to_path_buf()
    } else {
        picked.join(USB_BACKUP_SUBDIR)
    }
}

#[cfg(windows)]
mod win_drives {
    use super::{is_google_drive_root, MountedDrive};
    use std::path::PathBuf;

    const DRIVE_REMOVABLE: u32 = 2;
    const DRIVE_FIXED: u32 = 3;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetLogicalDrives() -> u32;
        fn GetDriveTypeW(lp_root_path_name: *const u16) -> u32;
        fn GetVolumeInformationW(
            lp_root_path_name: *const u16,
            lp_volume_name_buffer: *mut u16,
            n_volume_name_size: u32,
            lp_volume_serial_number: *mut u32,
            lp_maximum_component_length: *mut u32,
            lp_file_system_flags: *mut u32,
            lp_file_system_name_buffer: *mut u16,
            n_file_system_name_size: u32,
        ) -> i32;
        fn GetDiskFreeSpaceExW(
            lp_directory_name: *const u16,
            lp_free_bytes_available_to_caller: *mut u64,
            lp_total_number_of_bytes: *mut u64,
            lp_total_number_of_free_bytes: *mut u64,
        ) -> i32;
    }

    fn to_wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn from_wide_buf(buf: &[u16]) -> String {
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        String::from_utf16_lossy(&buf[..len]).trim().to_string()
    }

    pub fn detect_external_drives() -> Vec<MountedDrive> {
        let mask = unsafe { GetLogicalDrives() };
        let mut drives = Vec::new();
        for idx in 0u8..26u8 {
            if (mask & (1u32 << idx)) == 0 {
                continue;
            }
            let ch = (b'A' + idx) as char;
            // Skip system drive C:
            if ch == 'C' {
                continue;
            }
            let root = format!("{ch}:\\");
            let root_w = to_wide(&root);
            let drive_type = unsafe { GetDriveTypeW(root_w.as_ptr()) };
            let drive_kind = match drive_type {
                DRIVE_REMOVABLE => "USB",
                DRIVE_FIXED => "FIXED",
                _ => continue,
            };

            let mut vol_name = vec![0u16; 256];
            let mut serial: u32 = 0;
            let mut max_comp: u32 = 0;
            let mut fs_flags: u32 = 0;
            let mut fs_name = vec![0u16; 64];
            let ok_info = unsafe {
                GetVolumeInformationW(
                    root_w.as_ptr(),
                    vol_name.as_mut_ptr(),
                    vol_name.len() as u32,
                    &mut serial,
                    &mut max_comp,
                    &mut fs_flags,
                    fs_name.as_mut_ptr(),
                    fs_name.len() as u32,
                )
            };
            let volume_label = if ok_info != 0 {
                from_wide_buf(&vol_name)
            } else {
                String::new()
            };

            let root_path = PathBuf::from(&root);
            // Skip Google Drive virtual drives so they appear under cloud folders instead of USBs
            if is_google_drive_root(&root_path, &volume_label) {
                continue;
            }

            let mut free_avail: u64 = 0;
            let mut total_bytes: u64 = 0;
            let mut total_free: u64 = 0;
            let ok_space = unsafe {
                GetDiskFreeSpaceExW(
                    root_w.as_ptr(),
                    &mut free_avail,
                    &mut total_bytes,
                    &mut total_free,
                )
            };
            if ok_space == 0 && ok_info == 0 {
                continue;
            }

            drives.push(MountedDrive {
                drive_letter: format!("{ch}:"),
                root_path,
                volume_label: if volume_label.is_empty() {
                    if drive_kind == "USB" {
                        "Unidad USB".to_string()
                    } else {
                        "Disco externo".to_string()
                    }
                } else {
                    volume_label
                },
                drive_kind: drive_kind.to_string(),
                volume_serial: serial,
                free_bytes: free_avail,
                total_bytes,
            });
        }
        drives
    }
}

#[cfg(not(windows))]
mod win_drives {
    use super::MountedDrive;
    pub fn detect_external_drives() -> Vec<MountedDrive> {
        Vec::new()
    }
}

pub fn detect_external_drives() -> Vec<MountedDrive> {
    win_drives::detect_external_drives()
}

fn read_config_str(conn: &Connection, key: &str) -> AppResult<Option<String>> {
    conn.query_row("SELECT value FROM app_config WHERE key = ?1", [key], |r| {
        r.get::<_, String>(0)
    })
    .optional()
    .map_err(|e| AppError::db("Error al leer configuración de backup", e))
}

fn upsert_config(conn: &Connection, key: &str, value: &str) -> AppResult<()> {
    conn.execute(
        "INSERT INTO app_config (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        (key, value),
    )
    .map_err(|e| AppError::db("Error al guardar configuración de backup", e))?;
    Ok(())
}

#[derive(Debug, Clone)]
pub struct BackupPolicy {
    pub auto_enabled: bool,
    pub interval_min: i64,
    pub keep_count: usize,
    pub sync_images: bool,
}

fn read_policy(conn: &Connection) -> BackupPolicy {
    let auto_enabled = read_config_str(conn, KEY_AUTO_ENABLED)
        .ok()
        .flatten()
        .map(|s| s.trim() != "0")
        .unwrap_or(true);
    let interval_min = read_config_str(conn, KEY_INTERVAL_MIN)
        .ok()
        .flatten()
        .and_then(|s| s.trim().parse::<i64>().ok())
        .filter(|v| (1..=1440).contains(v))
        .unwrap_or(DEFAULT_INTERVAL_MIN);
    let keep_count = read_config_str(conn, KEY_KEEP_COUNT)
        .ok()
        .flatten()
        .and_then(|s| s.trim().parse::<usize>().ok())
        .filter(|v| (1..=100).contains(v))
        .unwrap_or(DEFAULT_KEEP_COUNT);
    let sync_images = read_config_str(conn, KEY_SYNC_IMAGES)
        .ok()
        .flatten()
        .map(|s| s.trim() != "0")
        .unwrap_or(true);

    BackupPolicy {
        auto_enabled,
        interval_min,
        keep_count,
        sync_images,
    }
}

fn read_targets(conn: &Connection) -> AppResult<Vec<BackupTargetRecord>> {
    let raw = read_config_str(conn, KEY_TARGETS_JSON)?;
    let Some(json_str) = raw.filter(|s| !s.trim().is_empty()) else {
        return Ok(Vec::new());
    };
    let parsed: Vec<BackupTargetRecord> = serde_json::from_str(&json_str).unwrap_or_default();
    Ok(parsed)
}

fn write_targets(
    conn: &Connection,
    state: &BackupState,
    targets: &[BackupTargetRecord],
) -> AppResult<()> {
    let prev_settled = state
        .last_settled_changes
        .lock()
        .ok()
        .and_then(|g| *g);
    let json = serde_json::to_string(targets)
        .map_err(|e| AppError::db("Error al serializar destinos de backup", e))?;
    upsert_config(conn, KEY_TARGETS_JSON, &json)?;
    state.note_metadata_write(conn.total_changes(), prev_settled);
    Ok(())
}

fn write_marker_file(dir: &Path, marker: &UsbMarkerFile) -> AppResult<()> {
    std::fs::create_dir_all(dir)
        .map_err(|e| AppError::new("BACKUP_IO_ERROR", format!("No se pudo crear carpeta en el USB: {e}")))?;
    let path = dir.join(USB_MARKER_FILENAME);
    let json = serde_json::to_string_pretty(marker)
        .map_err(|e| AppError::new("BACKUP_IO_ERROR", format!("Error al serializar marcador USB: {e}")))?;
    std::fs::write(&path, json)
        .map_err(|e| AppError::new("BACKUP_IO_ERROR", format!("No se pudo escribir marcador en el USB: {e}")))?;
    Ok(())
}

fn read_marker_file(dir: &Path) -> Option<UsbMarkerFile> {
    let path = dir.join(USB_MARKER_FILENAME);
    let content = std::fs::read_to_string(path).ok()?;
    serde_json::from_str::<UsbMarkerFile>(&content).ok()
}

fn resolve_usb_marker_in_roots(
    target: &BackupTargetRecord,
    drives: &[MountedDrive],
) -> Option<(PathBuf, MountedDrive)> {
    let marker_id = target.usb_marker_id.as_deref()?;
    // 1. Primary match by marker file inside <drive>\MaquinaDeStockear_Backups\.backup_target.json
    for drive in drives {
        let dir = drive.root_path.join(USB_BACKUP_SUBDIR);
        if let Some(marker) = read_marker_file(&dir) {
            if marker.marker_id == marker_id {
                return Some((dir, drive.clone()));
            }
        }
    }
    // 2. Fallback match by volume serial number if marker file was manually removed
    if let Some(expected_serial) = target.usb_volume_serial.filter(|&s| s != 0) {
        for drive in drives {
            if drive.volume_serial == expected_serial {
                let dir = drive.root_path.join(USB_BACKUP_SUBDIR);
                let _ = write_marker_file(
                    &dir,
                    &UsbMarkerFile {
                        marker_id: marker_id.to_string(),
                        label: target.label.clone(),
                        app: "maquina_de_stockear".to_string(),
                    },
                );
                return Some((dir, drive.clone()));
            }
        }
    }
    None
}

fn resolve_target_path(
    target: &BackupTargetRecord,
    drives: &[MountedDrive],
) -> Option<(PathBuf, Option<MountedDrive>)> {
    if target.kind == "USB" {
        let (dir, drive) = resolve_usb_marker_in_roots(target, drives)?;
        Some((dir, Some(drive)))
    } else {
        let p = PathBuf::from(target.folder_path.as_deref()?);
        // Consider folder connected only if its path or parent exists (so unmounted Google Drive G: is detected offline)
        if p.exists() || p.parent().is_some_and(|par| par.exists()) {
            Some((p, None))
        } else {
            None
        }
    }
}

fn count_backup_files(dir: &Path) -> usize {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    entries
        .flatten()
        .filter(|e| {
            let p = e.path();
            if !p.is_file() {
                return false;
            }
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|name| name.starts_with(BACKUP_FILE_PREFIX) && name.ends_with(".db"))
        })
        .count()
}

fn normalize_path_key(raw: &str) -> String {
    raw.trim()
        .trim_end_matches(['\\', '/'])
        .to_lowercase()
}

pub fn detect_suggested_cloud_folders(registered: &[BackupTargetRecord]) -> Vec<SuggestedCloudFolderDto> {
    let reg_paths: HashSet<String> = registered
        .iter()
        .filter(|t| t.kind == "FOLDER")
        .filter_map(|t| t.folder_path.as_deref())
        .map(normalize_path_key)
        .collect();

    let mut candidates: Vec<(String, PathBuf)> = Vec::new();
    if let Ok(profile) = std::env::var("USERPROFILE") {
        let base = PathBuf::from(profile);
        for rel in ["Google Drive", "Mi unidad", "My Drive"] {
            let root = base.join(rel);
            if root.is_dir() {
                candidates.push(("Google Drive".to_string(), root.join(USB_BACKUP_SUBDIR)));
            }
        }
    }

    // Scan all drive letters D:–Z: so Google Drive for Desktop is detected regardless of assigned letter
    #[cfg(windows)]
    {
        for ch in b'D'..=b'Z' {
            let letter = ch as char;
            for sub in ["Mi unidad", "My Drive"] {
                let root = PathBuf::from(format!("{letter}:\\{sub}"));
                if root.is_dir() {
                    candidates.push(("Google Drive".to_string(), root.join(USB_BACKUP_SUBDIR)));
                }
            }
        }
    }

    let mut seen: HashSet<String> = HashSet::new();
    let mut out = Vec::new();
    for (label, full) in candidates {
        let path_str = util::clean_abs_path(&full).to_string_lossy().to_string();
        let key = normalize_path_key(&path_str);
        if seen.insert(key.clone()) {
            out.push(SuggestedCloudFolderDto {
                label,
                path: path_str,
                already_registered: reg_paths.contains(&key),
            });
        }
    }
    out.sort_by_key(|item| match item.label.as_str() {
        "Google Drive" => 0,
        "OneDrive" => 1,
        "Dropbox" => 2,
        _ => 3,
    });
    out
}

pub fn build_config_dto(
    conn: &Connection,
    state: &BackupState,
    drives: &[MountedDrive],
) -> AppResult<BackupConfigDto> {
    let policy = read_policy(conn);
    let targets = read_targets(conn)?;

    let mut drive_to_target: HashMap<String, String> = HashMap::new();
    let mut target_statuses = Vec::with_capacity(targets.len());

    for t in &targets {
        let resolved = resolve_target_path(t, drives);
        let (connected, resolved_path, backup_count, free_bytes, total_bytes) = match resolved {
            Some((dir, drive_opt)) => {
                if let Some(ref d) = drive_opt {
                    drive_to_target.insert(d.drive_letter.clone(), t.id.clone());
                }
                let count = count_backup_files(&dir);
                let (free, total) = drive_opt
                    .map(|d| (Some(d.free_bytes), Some(d.total_bytes)))
                    .unwrap_or((None, None));
                (
                    true,
                    Some(util::clean_abs_path(&dir).to_string_lossy().to_string()),
                    count,
                    free,
                    total,
                )
            }
            None => (false, None, 0, None, None),
        };

        target_statuses.push(BackupTargetStatusDto {
            id: t.id.clone(),
            kind: t.kind.clone(),
            label: t.label.clone(),
            folder_path: t.folder_path.clone(),
            usb_marker_id: t.usb_marker_id.clone(),
            usb_volume_serial: t.usb_volume_serial,
            last_drive_letter: t.last_drive_letter.clone(),
            enabled: t.enabled,
            last_backup_at: t.last_backup_at.clone(),
            last_backup_file: t.last_backup_file.clone(),
            last_error: t.last_error.clone(),
            created_at: t.created_at.clone(),
            connected,
            resolved_path,
            backup_count,
            free_bytes,
            total_bytes,
        });
    }

    let detected_drives = drives
        .iter()
        .map(|d| DetectedDriveDto {
            drive_letter: d.drive_letter.clone(),
            volume_label: d.volume_label.clone(),
            drive_kind: d.drive_kind.clone(),
            volume_serial: d.volume_serial,
            free_bytes: d.free_bytes,
            total_bytes: d.total_bytes,
            already_registered_target_id: drive_to_target.get(&d.drive_letter).cloned(),
        })
        .collect();

    let suggested_cloud_folders = detect_suggested_cloud_folders(&targets);

    Ok(BackupConfigDto {
        auto_enabled: policy.auto_enabled,
        interval_min: policy.interval_min,
        keep_count: policy.keep_count,
        sync_images: policy.sync_images,
        running: state.running.load(Ordering::Acquire),
        targets: target_statuses,
        detected_drives,
        suggested_cloud_folders,
    })
}

pub fn update_policy_svc(
    conn: &Connection,
    state: &BackupState,
    input: UpdateBackupPolicyInput,
) -> AppResult<BackupConfigDto> {
    if !(1..=1440).contains(&input.interval_min) {
        return Err(AppError::validation(
            "El intervalo de backup debe estar entre 1 y 1440 minutos.",
        ));
    }
    if !(1..=100).contains(&input.keep_count) {
        return Err(AppError::validation(
            "La cantidad de copias a conservar debe estar entre 1 y 100.",
        ));
    }
    let prev_settled = state
        .last_settled_changes
        .lock()
        .ok()
        .and_then(|g| *g);
    upsert_config(conn, KEY_AUTO_ENABLED, if input.auto_enabled { "1" } else { "0" })?;
    upsert_config(conn, KEY_INTERVAL_MIN, &input.interval_min.to_string())?;
    upsert_config(conn, KEY_KEEP_COUNT, &input.keep_count.to_string())?;
    upsert_config(conn, KEY_SYNC_IMAGES, if input.sync_images { "1" } else { "0" })?;
    state.note_metadata_write(conn.total_changes(), prev_settled);

    let drives = detect_external_drives();
    build_config_dto(conn, state, &drives)
}

pub fn register_usb_svc(
    conn: &Connection,
    state: &BackupState,
    input: RegisterUsbInput,
) -> AppResult<BackupConfigDto> {
    let want_letter = input.drive_letter.trim().to_ascii_uppercase();
    let drives = detect_external_drives();
    let drive = drives
        .iter()
        .find(|d| d.drive_letter.to_ascii_uppercase() == want_letter)
        .ok_or_else(|| {
            AppError::validation(format!(
                "La unidad '{want_letter}' no está conectada o no es una unidad externa válida."
            ))
        })?;

    let mut targets = read_targets(conn)?;
    let backup_dir = drive.root_path.join(USB_BACKUP_SUBDIR);

    // Check if this physical drive is already registered (via marker or serial)
    if let Some(existing_marker) = read_marker_file(&backup_dir) {
        if targets
            .iter()
            .any(|t| t.kind == "USB" && t.usb_marker_id.as_deref() == Some(&existing_marker.marker_id))
        {
            return Err(AppError::validation("Esta unidad USB ya está registrada como destino."));
        }
    }
    if drive.volume_serial != 0
        && targets
            .iter()
            .any(|t| t.kind == "USB" && t.usb_volume_serial == Some(drive.volume_serial))
    {
        return Err(AppError::validation("Esta unidad USB ya está registrada como destino."));
    }

    let label = input
        .label
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| format!("{} ({})", drive.volume_label, drive.drive_letter));

    let marker_id = db::new_id();
    write_marker_file(
        &backup_dir,
        &UsbMarkerFile {
            marker_id: marker_id.clone(),
            label: label.clone(),
            app: "maquina_de_stockear".to_string(),
        },
    )?;

    let now = db::now_utc_iso(conn).map_err(|e| AppError::db("Error al obtener fecha UTC", e))?;
    targets.push(BackupTargetRecord {
        id: db::new_id(),
        kind: "USB".to_string(),
        label,
        folder_path: None,
        usb_marker_id: Some(marker_id),
        usb_volume_serial: if drive.volume_serial != 0 {
            Some(drive.volume_serial)
        } else {
            None
        },
        last_drive_letter: Some(drive.drive_letter.clone()),
        enabled: true,
        last_backup_at: None,
        last_backup_file: None,
        last_error: None,
        created_at: now,
    });
    write_targets(conn, state, &targets)?;
    build_config_dto(conn, state, &drives)
}

pub fn add_folder_target_svc(
    conn: &Connection,
    state: &BackupState,
    input: AddFolderTargetInput,
) -> AppResult<BackupConfigDto> {
    let raw_path = input.path.trim();
    if raw_path.is_empty() {
        return Err(AppError::validation("Indicá la ruta de la carpeta de destino."));
    }
    let path = PathBuf::from(raw_path);
    if !path.is_absolute() {
        return Err(AppError::validation(
            "La ruta debe ser absoluta (ej: G:\\Mi unidad\\MaquinaDeStockear_Backups).",
        ));
    }

    std::fs::create_dir_all(&path).map_err(|e| {
        AppError::new(
            "BACKUP_IO_ERROR",
            format!("No se pudo crear o acceder a la carpeta: {e}"),
        )
    })?;

    // Verify write access with a tiny probe file
    let probe = path.join(".backup_write_probe.tmp");
    std::fs::write(&probe, b"ok").map_err(|e| {
        AppError::new(
            "BACKUP_IO_ERROR",
            format!("No hay permisos de escritura en la carpeta: {e}"),
        )
    })?;
    let _ = std::fs::remove_file(&probe);

    let clean_path = util::clean_abs_path(&path).to_string_lossy().to_string();
    let key = normalize_path_key(&clean_path);

    let mut targets = read_targets(conn)?;
    if targets
        .iter()
        .any(|t| t.kind == "FOLDER" && t.folder_path.as_deref().is_some_and(|p| normalize_path_key(p) == key))
    {
        return Err(AppError::validation("Esta carpeta ya está registrada como destino."));
    }

    let label = input
        .label
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| {
            path.file_name()
                .and_then(|n| n.to_str())
                .filter(|s| !s.is_empty())
                .unwrap_or("Carpeta de backup")
                .to_string()
        });

    let now = db::now_utc_iso(conn).map_err(|e| AppError::db("Error al obtener fecha UTC", e))?;
    targets.push(BackupTargetRecord {
        id: db::new_id(),
        kind: "FOLDER".to_string(),
        label,
        folder_path: Some(clean_path),
        usb_marker_id: None,
        usb_volume_serial: None,
        last_drive_letter: None,
        enabled: true,
        last_backup_at: None,
        last_backup_file: None,
        last_error: None,
        created_at: now,
    });
    write_targets(conn, state, &targets)?;
    let drives = detect_external_drives();
    build_config_dto(conn, state, &drives)
}

pub fn toggle_target_svc(
    conn: &Connection,
    state: &BackupState,
    input: ToggleBackupTargetInput,
) -> AppResult<BackupConfigDto> {
    let mut targets = read_targets(conn)?;
    let target = targets
        .iter_mut()
        .find(|t| t.id == input.target_id)
        .ok_or_else(|| AppError::validation("El destino de backup indicado no existe."))?;
    target.enabled = input.enabled;
    write_targets(conn, state, &targets)?;
    let drives = detect_external_drives();
    build_config_dto(conn, state, &drives)
}

pub fn remove_target_svc(
    conn: &Connection,
    state: &BackupState,
    input: RemoveBackupTargetInput,
) -> AppResult<BackupConfigDto> {
    let mut targets = read_targets(conn)?;
    let before = targets.len();
    targets.retain(|t| t.id != input.target_id);
    if targets.len() == before {
        return Err(AppError::validation("El destino de backup indicado no existe."));
    }
    if let Ok(mut map) = state.target_synced_changes.lock() {
        map.remove(&input.target_id);
    }
    write_targets(conn, state, &targets)?;
    let drives = detect_external_drives();
    build_config_dto(conn, state, &drives)
}

fn create_staging_snapshot(conn: &Connection, app_paths: &AppPaths) -> AppResult<(PathBuf, String)> {
    let backups_dir = app_paths.app_data_dir.join("backups");
    std::fs::create_dir_all(&backups_dir)
        .map_err(|e| AppError::db("No se pudo crear la carpeta temporal de backup", e))?;

    let stamp: String = conn
        .query_row(
            "SELECT strftime('%Y%m%d_%H%M%S', 'now', 'localtime')",
            [],
            |r| r.get(0),
        )
        .map_err(|e| AppError::db("Error al obtener marca de tiempo para backup", e))?;

    let staging = backups_dir.join(format!(".staging_{}_{}.db", stamp, db::new_id()));
    let staging_str = staging.to_string_lossy().to_string();
    conn.execute("VACUUM INTO ?1", [&staging_str])
        .map_err(|e| AppError::db("Error al generar snapshot SQLite", e))?;

    Ok((staging, stamp))
}

fn rotate_backups(target_dir: &Path, keep_count: usize) {
    let Ok(entries) = std::fs::read_dir(target_dir) else {
        return;
    };
    let mut files: Vec<(PathBuf, std::time::SystemTime, String)> = entries
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            if !p.is_file() {
                return None;
            }
            let name = p.file_name()?.to_str()?.to_string();
            if !name.starts_with(BACKUP_FILE_PREFIX) || !name.ends_with(".db") {
                return None;
            }
            let mtime = std::fs::metadata(&p)
                .ok()
                .and_then(|m| m.modified().ok())
                .unwrap_or(std::time::UNIX_EPOCH);
            Some((p, mtime, name))
        })
        .collect();

    files.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| b.2.cmp(&a.2)));
    for (old_path, _, _) in files.into_iter().skip(keep_count.max(1)) {
        let _ = std::fs::remove_file(old_path);
    }
}

fn copy_images_incremental(src_dir: &Path, dst_dir: &Path) -> usize {
    if !src_dir.is_dir() {
        return 0;
    }
    if std::fs::create_dir_all(dst_dir).is_err() {
        return 0;
    }
    let Ok(entries) = std::fs::read_dir(src_dir) else {
        return 0;
    };
    let mut copied = 0usize;
    for entry in entries.flatten() {
        let src_path = entry.path();
        if !src_path.is_file() {
            continue;
        }
        let Some(fname) = src_path.file_name() else {
            continue;
        };
        let dst_path = dst_dir.join(fname);
        let src_len = std::fs::metadata(&src_path).map(|m| m.len()).unwrap_or(0);
        let needs_copy = match std::fs::metadata(&dst_path) {
            Ok(dst_meta) => dst_meta.len() != src_len,
            Err(_) => true,
        };
        if needs_copy && std::fs::copy(&src_path, &dst_path).is_ok() {
            copied += 1;
        }
    }
    copied
}

fn sync_product_images_incremental(src_dir: &Path, target_dir: &Path) -> usize {
    copy_images_incremental(src_dir, &target_dir.join("product_images"))
}

pub fn copy_snapshot_to_target(
    staging_path: &Path,
    target_dir: &Path,
    stamp: &str,
    keep_count: usize,
    sync_images: bool,
    product_images_dir: &Path,
) -> Result<(String, usize), String> {
    std::fs::create_dir_all(target_dir)
        .map_err(|e| format!("No se pudo crear la carpeta de destino: {e}"))?;

    let tmp_path = target_dir.join(".stock_backup_tmp.db");
    let _ = std::fs::remove_file(&tmp_path);

    let copied_bytes = std::fs::copy(staging_path, &tmp_path)
        .map_err(|e| format!("Error al copiar backup al destino: {e}"))?;
    if copied_bytes == 0 {
        let _ = std::fs::remove_file(&tmp_path);
        return Err("La copia de seguridad quedó vacía.".to_string());
    }

    if let Ok(file) = std::fs::OpenOptions::new().read(true).open(&tmp_path) {
        let _ = file.sync_all();
    }

    let mut file_name = format!("{BACKUP_FILE_PREFIX}{stamp}.db");
    let mut final_path = target_dir.join(&file_name);
    let mut suffix = 1u32;
    while final_path.exists() {
        file_name = format!("{BACKUP_FILE_PREFIX}{stamp}_{suffix}.db");
        final_path = target_dir.join(&file_name);
        suffix += 1;
    }

    std::fs::rename(&tmp_path, &final_path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp_path);
        format!("No se pudo finalizar el archivo de backup: {e}")
    })?;

    rotate_backups(target_dir, keep_count);

    let images_copied = if sync_images {
        sync_product_images_incremental(product_images_dir, target_dir)
    } else {
        0
    };

    Ok((file_name, images_copied))
}

struct RunGuard<'a>(&'a AtomicBool);
impl Drop for RunGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

fn execute_backup_pass(
    db: &Db,
    app_paths: &AppPaths,
    state: &BackupState,
    only_target_ids: Option<&HashSet<String>>,
    force: bool,
) -> AppResult<Vec<BackupTargetRunOutcomeDto>> {
    if state
        .running
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return Err(AppError::validation(
            "Ya hay un respaldo en curso. Esperá unos segundos.",
        ));
    }
    let _guard = RunGuard(&state.running);

    let drives = detect_external_drives();

    // Phase 1: lock DB briefly to inspect policy/targets, determine due targets, and create local staging snapshot
    let (policy, targets, due_plans, staging_opt, snapshot_changes, now_iso) = {
        let conn = db
            .0
            .lock()
            .map_err(|_| AppError::new("DB_ERROR", "No se pudo bloquear la base de datos."))?;
        let policy = read_policy(&conn);
        let targets = read_targets(&conn)?;
        let current_changes = conn.total_changes();
        let now_iso =
            db::now_utc_iso(&conn).map_err(|e| AppError::db("Error al obtener fecha UTC", e))?;

        let synced_map = state
            .target_synced_changes
            .lock()
            .ok()
            .map(|g| g.clone())
            .unwrap_or_default();

        let interval = Duration::from_secs((policy.interval_min.max(1) as u64) * 60);
        let now_inst = Instant::now();

        let mut plans: Vec<(BackupTargetRecord, PathBuf, Option<String>)> = Vec::new();
        for t in &targets {
            if let Some(filter_ids) = only_target_ids {
                if !filter_ids.contains(&t.id) {
                    continue;
                }
            }
            if !t.enabled {
                continue;
            }
            let Some((dir, drive_opt)) = resolve_target_path(t, &drives) else {
                continue;
            };
            if !force {
                let needs = match synced_map.get(&t.id) {
                    None => true,
                    Some((synced_changes, last_inst)) => {
                        let dirty = *synced_changes != current_changes;
                        if !dirty {
                            false
                        } else {
                            now_inst.duration_since(*last_inst) >= interval
                                || t.last_backup_at.is_none()
                        }
                    }
                };
                if !needs {
                    continue;
                }
            }
            let drive_letter = drive_opt.map(|d| d.drive_letter);
            plans.push((t.clone(), dir, drive_letter));
        }

        if plans.is_empty() {
            (policy, targets, plans, None, current_changes, now_iso)
        } else {
            let (staging_path, stamp) = create_staging_snapshot(&conn, app_paths)?;
            (
                policy,
                targets,
                plans,
                Some((staging_path, stamp)),
                current_changes,
                now_iso,
            )
        }
    };

    let Some((staging_path, stamp)) = staging_opt else {
        // Still produce informative skipped outcomes if forced
        if force {
            let mut outcomes = Vec::new();
            for t in &targets {
                if let Some(filter_ids) = only_target_ids {
                    if !filter_ids.contains(&t.id) {
                        continue;
                    }
                }
                outcomes.push(BackupTargetRunOutcomeDto {
                    target_id: t.id.clone(),
                    label: t.label.clone(),
                    status: if !t.enabled {
                        "SKIPPED_DISABLED".to_string()
                    } else {
                        "SKIPPED_OFFLINE".to_string()
                    },
                    file_name: None,
                    images_copied: 0,
                    error: None,
                });
            }
            return Ok(outcomes);
        }
        return Ok(Vec::new());
    };

    // Phase 2: copy bytes outside DB mutex so UI/checkout never blocks on slow USB or Drive I/O
    let mut outcomes: Vec<BackupTargetRunOutcomeDto> = Vec::new();
    let mut target_updates: HashMap<String, (Result<(String, usize), String>, Option<String>)> =
        HashMap::new();

    for (t, dir, drive_letter) in &due_plans {
        let res = copy_snapshot_to_target(
            &staging_path,
            dir,
            &stamp,
            policy.keep_count,
            policy.sync_images,
            &app_paths.product_images_dir,
        );
        match &res {
            Ok((fname, img_count)) => {
                outcomes.push(BackupTargetRunOutcomeDto {
                    target_id: t.id.clone(),
                    label: t.label.clone(),
                    status: "OK".to_string(),
                    file_name: Some(fname.clone()),
                    images_copied: *img_count,
                    error: None,
                });
            }
            Err(err_msg) => {
                outcomes.push(BackupTargetRunOutcomeDto {
                    target_id: t.id.clone(),
                    label: t.label.clone(),
                    status: "ERROR".to_string(),
                    file_name: None,
                    images_copied: 0,
                    error: Some(err_msg.clone()),
                });
            }
        }
        target_updates.insert(t.id.clone(), (res, drive_letter.clone()));
    }

    let _ = std::fs::remove_file(&staging_path);

    // Phase 3: add skipped entries when forced
    if force {
        for t in &targets {
            if let Some(filter_ids) = only_target_ids {
                if !filter_ids.contains(&t.id) {
                    continue;
                }
            }
            if target_updates.contains_key(&t.id) {
                continue;
            }
            outcomes.push(BackupTargetRunOutcomeDto {
                target_id: t.id.clone(),
                label: t.label.clone(),
                status: if !t.enabled {
                    "SKIPPED_DISABLED".to_string()
                } else {
                    "SKIPPED_OFFLINE".to_string()
                },
                file_name: None,
                images_copied: 0,
                error: None,
            });
        }
    }

    // Phase 4: persist updated target statuses & record settled total_changes
    let ok_ids: Vec<String> = target_updates
        .iter()
        .filter_map(|(id, (res, _))| res.as_ref().ok().map(|_| id.clone()))
        .collect();

    if let Ok(conn) = db.0.lock() {
        let mut latest_targets = read_targets(&conn).unwrap_or(targets);
        for t in &mut latest_targets {
            if let Some((res, drive_letter)) = target_updates.get(&t.id) {
                if let Some(dl) = drive_letter {
                    t.last_drive_letter = Some(dl.clone());
                }
                match res {
                    Ok((fname, _)) => {
                        t.last_backup_at = Some(now_iso.clone());
                        t.last_backup_file = Some(fname.clone());
                        t.last_error = None;
                    }
                    Err(err_msg) => {
                        t.last_error = Some(err_msg.clone());
                    }
                }
            }
        }
        if let Ok(json) = serde_json::to_string(&latest_targets) {
            let _ = upsert_config(&conn, KEY_TARGETS_JSON, &json);
        }
        let settled = conn.total_changes();
        // Advance settled only if no concurrent write happened beyond our metadata update
        if ok_ids.is_empty() {
            state.note_metadata_write(settled, Some(snapshot_changes));
        } else {
            state.mark_settled(settled, &ok_ids);
        }
    }

    Ok(outcomes)
}

pub fn start_background_worker(app: tauri::AppHandle) {
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_secs(WORKER_POLL_SECS));

        let db = app.state::<Db>();
        let app_paths = app.state::<AppPaths>();
        let state = app.state::<BackupState>();

        let auto_enabled = db
            .0
            .lock()
            .ok()
            .map(|conn| read_policy(&conn).auto_enabled)
            .unwrap_or(false);
        if !auto_enabled {
            continue;
        }

        if let Ok(outcomes) = execute_backup_pass(&db, &app_paths, &state, None, false) {
            if !outcomes.is_empty() {
                let _ = app.emit("backup-status-changed", ());
            }
        }
    });
}

pub fn try_sync_on_exit(app: &tauri::AppHandle) {
    let db = app.state::<Db>();
    let app_paths = app.state::<AppPaths>();
    let state = app.state::<BackupState>();

    let should_run = {
        let Ok(conn) = db.0.lock() else {
            return;
        };
        let policy = read_policy(&conn);
        if !policy.auto_enabled {
            return;
        }
        let settled = state.last_settled_changes.lock().ok().and_then(|g| *g);
        let cur = conn.total_changes();
        settled.is_none_or(|s| s != cur)
    };
    if !should_run {
        return;
    }

    if let Err(err) = execute_backup_pass(&db, &app_paths, &state, None, true) {
        crate::logging::log_line(
            "ERROR",
            "backup",
            &format!("No se pudo completar el respaldo al cerrar: {err}"),
        );
    }
}

#[tauri::command]
pub fn backup_get_config(
    db: State<'_, Db>,
    state: State<'_, BackupState>,
) -> AppResult<BackupConfigDto> {
    let drives = detect_external_drives();
    let conn = db
        .0
        .lock()
        .map_err(|_| AppError::new("DB_ERROR", "No se pudo bloquear la base de datos."))?;
    build_config_dto(&conn, &state, &drives)
}

#[tauri::command]
pub fn backup_update_policy(
    db: State<'_, Db>,
    state: State<'_, BackupState>,
    input: UpdateBackupPolicyInput,
) -> AppResult<BackupConfigDto> {
    let conn = db
        .0
        .lock()
        .map_err(|_| AppError::new("DB_ERROR", "No se pudo bloquear la base de datos."))?;
    update_policy_svc(&conn, &state, input)
}

#[tauri::command]
pub fn backup_register_usb(
    db: State<'_, Db>,
    state: State<'_, BackupState>,
    input: RegisterUsbInput,
) -> AppResult<BackupConfigDto> {
    let conn = db
        .0
        .lock()
        .map_err(|_| AppError::new("DB_ERROR", "No se pudo bloquear la base de datos."))?;
    register_usb_svc(&conn, &state, input)
}

#[tauri::command]
pub fn backup_add_folder(
    db: State<'_, Db>,
    state: State<'_, BackupState>,
    input: AddFolderTargetInput,
) -> AppResult<BackupConfigDto> {
    let conn = db
        .0
        .lock()
        .map_err(|_| AppError::new("DB_ERROR", "No se pudo bloquear la base de datos."))?;
    add_folder_target_svc(&conn, &state, input)
}

#[tauri::command]
pub fn backup_toggle_target(
    db: State<'_, Db>,
    state: State<'_, BackupState>,
    input: ToggleBackupTargetInput,
) -> AppResult<BackupConfigDto> {
    let conn = db
        .0
        .lock()
        .map_err(|_| AppError::new("DB_ERROR", "No se pudo bloquear la base de datos."))?;
    toggle_target_svc(&conn, &state, input)
}

#[tauri::command]
pub fn backup_remove_target(
    db: State<'_, Db>,
    state: State<'_, BackupState>,
    input: RemoveBackupTargetInput,
) -> AppResult<BackupConfigDto> {
    let conn = db
        .0
        .lock()
        .map_err(|_| AppError::new("DB_ERROR", "No se pudo bloquear la base de datos."))?;
    remove_target_svc(&conn, &state, input)
}

#[tauri::command]
pub fn backup_run_now(
    app: tauri::AppHandle,
    db: State<'_, Db>,
    app_paths: State<'_, AppPaths>,
    state: State<'_, BackupState>,
    target_id: Option<String>,
) -> AppResult<BackupRunResultDto> {
    let filter_set = target_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|id| {
            let mut s = HashSet::new();
            s.insert(id.to_string());
            s
        });

    let outcomes = execute_backup_pass(&db, &app_paths, &state, filter_set.as_ref(), true)?;
    let _ = app.emit("backup-status-changed", ());

    let drives = detect_external_drives();
    let conn = db
        .0
        .lock()
        .map_err(|_| AppError::new("DB_ERROR", "No se pudo bloquear la base de datos."))?;
    let config = build_config_dto(&conn, &state, &drives)?;
    Ok(BackupRunResultDto { outcomes, config })
}

#[cfg(windows)]
mod win_folder_picker {
    use std::ffi::c_void;
    use std::path::PathBuf;

    const COINIT_APARTMENTTHREADED: u32 = 0x2;
    const BIF_RETURNONLYFSDIRS: u32 = 0x0001;
    const BIF_NEWDIALOGSTYLE: u32 = 0x0040;

    #[repr(C)]
    struct BrowseInfoW {
        hwnd_owner: *mut c_void,
        pidl_root: *mut c_void,
        psz_display_name: *mut u16,
        lpsz_title: *const u16,
        ul_flags: u32,
        lpfn: *mut c_void,
        l_param: isize,
        i_image: i32,
    }

    #[link(name = "ole32")]
    unsafe extern "system" {
        fn CoInitializeEx(pv_reserved: *mut c_void, dw_co_init: u32) -> i32;
        fn CoUninitialize();
        fn CoTaskMemFree(pv: *mut c_void);
    }

    #[link(name = "shell32")]
    unsafe extern "system" {
        fn SHBrowseForFolderW(lpbi: *mut BrowseInfoW) -> *mut c_void;
        fn SHGetPathFromIDListW(pidl: *const c_void, psz_path: *mut u16) -> i32;
    }

    pub fn pick_folder(title: &str) -> Option<PathBuf> {
        let title_w: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
        let mut display_buf = vec![0u16; 260];

        unsafe {
            let hr = CoInitializeEx(std::ptr::null_mut(), COINIT_APARTMENTTHREADED);
            let should_uninit = hr >= 0;

            let mut bi = BrowseInfoW {
                hwnd_owner: std::ptr::null_mut(),
                pidl_root: std::ptr::null_mut(),
                psz_display_name: display_buf.as_mut_ptr(),
                lpsz_title: title_w.as_ptr(),
                ul_flags: BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE,
                lpfn: std::ptr::null_mut(),
                l_param: 0,
                i_image: 0,
            };

            let pidl = SHBrowseForFolderW(&mut bi);
            let selected = if !pidl.is_null() {
                let mut path_buf = vec![0u16; 1024];
                let ok = SHGetPathFromIDListW(pidl, path_buf.as_mut_ptr());
                CoTaskMemFree(pidl);
                if ok != 0 {
                    let len = path_buf.iter().position(|&c| c == 0).unwrap_or(path_buf.len());
                    let s = String::from_utf16_lossy(&path_buf[..len]);
                    if s.trim().is_empty() {
                        None
                    } else {
                        Some(PathBuf::from(s))
                    }
                } else {
                    None
                }
            } else {
                None
            };

            if should_uninit {
                CoUninitialize();
            }
            selected
        }
    }
}

#[cfg(not(windows))]
mod win_folder_picker {
    use std::path::PathBuf;
    pub fn pick_folder(_title: &str) -> Option<PathBuf> {
        None
    }
}

/// Opens a native folder picker and returns the exact chosen directory without appending a subfolder.
pub fn pick_folder_raw(title: &str) -> Option<PathBuf> {
    win_folder_picker::pick_folder(title)
}

#[cfg(windows)]
mod win_file_picker {
    use std::ffi::c_void;
    use std::path::PathBuf;

    const OFN_PATHMUSTEXIST: u32 = 0x0000_0800;
    const OFN_FILEMUSTEXIST: u32 = 0x0000_1000;
    const OFN_NOCHANGEDIR: u32 = 0x0000_0008;

    #[repr(C)]
    struct OpenFileNameW {
        l_struct_size: u32,
        hwnd_owner: *mut c_void,
        h_instance: *mut c_void,
        lpstr_filter: *const u16,
        lpstr_custom_filter: *mut u16,
        n_max_cust_filter: u32,
        n_filter_index: u32,
        lpstr_file: *mut u16,
        n_max_file: u32,
        lpstr_file_title: *mut u16,
        n_max_file_title: u32,
        lpstr_initial_dir: *const u16,
        lpstr_title: *const u16,
        flags: u32,
        n_file_offset: u16,
        n_file_extension: u16,
        lpstr_def_ext: *const u16,
        l_cust_data: isize,
        lpfn_hook: *mut c_void,
        lp_template_name: *const u16,
        pv_reserved: *mut c_void,
        dw_reserved: u32,
        flags_ex: u32,
    }

    #[link(name = "comdlg32")]
    unsafe extern "system" {
        fn GetOpenFileNameW(lpofn: *mut OpenFileNameW) -> i32;
    }

    pub fn pick_db_file(title: &str) -> Option<PathBuf> {
        let filter_str = "Copias de seguridad (*.db)\0*.db\0Todos los archivos (*.*)\0*.*\0\0";
        let filter_w: Vec<u16> = filter_str.encode_utf16().collect();
        let title_w: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
        let mut file_buf = vec![0u16; 1024];

        let mut ofn = OpenFileNameW {
            l_struct_size: std::mem::size_of::<OpenFileNameW>() as u32,
            hwnd_owner: std::ptr::null_mut(),
            h_instance: std::ptr::null_mut(),
            lpstr_filter: filter_w.as_ptr(),
            lpstr_custom_filter: std::ptr::null_mut(),
            n_max_cust_filter: 0,
            n_filter_index: 1,
            lpstr_file: file_buf.as_mut_ptr(),
            n_max_file: file_buf.len() as u32,
            lpstr_file_title: std::ptr::null_mut(),
            n_max_file_title: 0,
            lpstr_initial_dir: std::ptr::null(),
            lpstr_title: title_w.as_ptr(),
            flags: OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR,
            n_file_offset: 0,
            n_file_extension: 0,
            lpstr_def_ext: std::ptr::null(),
            l_cust_data: 0,
            lpfn_hook: std::ptr::null_mut(),
            lp_template_name: std::ptr::null(),
            pv_reserved: std::ptr::null_mut(),
            dw_reserved: 0,
            flags_ex: 0,
        };

        unsafe {
            if GetOpenFileNameW(&mut ofn) != 0 {
                let len = file_buf.iter().position(|&c| c == 0).unwrap_or(file_buf.len());
                let s = String::from_utf16_lossy(&file_buf[..len]);
                if s.trim().is_empty() {
                    None
                } else {
                    Some(PathBuf::from(s))
                }
            } else {
                None
            }
        }
    }
}

#[cfg(not(windows))]
mod win_file_picker {
    use std::path::PathBuf;
    pub fn pick_db_file(_title: &str) -> Option<PathBuf> {
        None
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupFileEntryDto {
    pub file_name: String,
    pub full_path: String,
    pub size_bytes: u64,
    pub modified_at: String,
    pub target_id: String,
    pub target_label: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupInspectDto {
    pub full_path: String,
    pub file_name: String,
    pub size_bytes: u64,
    pub schema_version: i64,
    pub products_count: i64,
    pub active_batches_count: i64,
    pub purchases_count: i64,
    pub sales_count: i64,
    pub has_images_folder: bool,
    pub images_count: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupRestoreResultDto {
    pub pre_restore_backup_path: String,
    pub images_restored: usize,
    pub products_count: i64,
    pub active_batches_count: i64,
    pub purchases_count: i64,
    pub sales_count: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreBackupInput {
    pub file_path: String,
    pub restore_images: bool,
}

const REQUIRED_BACKUP_TABLES: &[&str] = &[
    "app_config",
    "product",
    "batch",
    "sale",
    "purchase",
    "stock_movement",
    "scanner",
    "unit",
];

fn count_files_in_dir(dir: &Path) -> usize {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    entries.flatten().filter(|e| e.path().is_file()).count()
}

pub fn backup_list_files_svc(
    conn: &Connection,
    drives: &[MountedDrive],
) -> AppResult<Vec<BackupFileEntryDto>> {
    let targets = read_targets(conn)?;
    let mut entries_with_ts: Vec<(u64, BackupFileEntryDto)> = Vec::new();

    for t in &targets {
        let Some((dir, _)) = resolve_target_path(t, drives) else {
            continue;
        };
        let Ok(read_dir) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in read_dir.flatten() {
            let p = entry.path();
            if !p.is_file() {
                continue;
            }
            let Some(fname) = p.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if !fname.starts_with(BACKUP_FILE_PREFIX) || !fname.ends_with(".db") {
                continue;
            }
            let Ok(meta) = std::fs::metadata(&p) else {
                continue;
            };
            let secs = meta
                .modified()
                .ok()
                .and_then(|st| st.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(0);
            let modified_at: String = conn
                .query_row(
                    "SELECT strftime('%Y-%m-%dT%H:%M:%SZ', ?1, 'unixepoch')",
                    [secs as i64],
                    |r| r.get(0),
                )
                .unwrap_or_default();

            entries_with_ts.push((
                secs,
                BackupFileEntryDto {
                    file_name: fname.to_string(),
                    full_path: util::clean_abs_path(&p).to_string_lossy().to_string(),
                    size_bytes: meta.len(),
                    modified_at,
                    target_id: t.id.clone(),
                    target_label: t.label.clone(),
                },
            ));
        }
    }

    entries_with_ts.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.file_name.cmp(&a.1.file_name)));
    Ok(entries_with_ts.into_iter().map(|(_, e)| e).collect())
}

pub fn backup_inspect_file_svc(file_path: &Path) -> AppResult<BackupInspectDto> {
    if !file_path.is_file() {
        return Err(AppError::validation(
            "El archivo de copia de seguridad indicado no existe.",
        ));
    }
    let meta = std::fs::metadata(file_path)
        .map_err(|e| AppError::validation(format!("No se pudo leer el archivo: {e}")))?;
    if meta.len() == 0 {
        return Err(AppError::validation(
            "El archivo seleccionado está vacío.",
        ));
    }

    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let conn = Connection::open_with_flags(file_path, flags).map_err(|_| {
        AppError::validation("El archivo seleccionado está dañado o no es una base SQLite válida.")
    })?;

    let integrity: String = conn
        .query_row("PRAGMA integrity_check;", [], |r| r.get(0))
        .map_err(|_| {
            AppError::validation(
                "El archivo seleccionado está dañado o no es una base SQLite válida.",
            )
        })?;
    if !integrity.eq_ignore_ascii_case("ok") {
        return Err(AppError::validation(
            "El archivo seleccionado está dañado o no es una base SQLite válida.",
        ));
    }

    let schema_version: i64 = conn
        .query_row("PRAGMA user_version;", [], |r| r.get(0))
        .map_err(|_| {
            AppError::validation("No se pudo leer la versión del esquema del backup.")
        })?;
    if schema_version < 1 {
        return Err(AppError::validation(
            "Este archivo no corresponde a una base de datos de MStocker.",
        ));
    }
    if schema_version > db::LATEST_SCHEMA_VERSION {
        return Err(AppError::validation(format!(
            "Esta copia fue creada con una versión más nueva de la aplicación (esquema v{schema_version}). Actualizá la app antes de restaurarla."
        )));
    }

    for table in REQUIRED_BACKUP_TABLES {
        let exists: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
                [table],
                |r| r.get(0),
            )
            .unwrap_or(0);
        if exists != 1 {
            return Err(AppError::validation(
                "Este archivo no contiene todas las tablas requeridas de MStocker.",
            ));
        }
    }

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

    let sibling_images = file_path.parent().map(|p| p.join("product_images"));
    let (has_images_folder, images_count) = match sibling_images {
        Some(ref d) if d.is_dir() => (true, count_files_in_dir(d)),
        _ => (false, 0),
    };

    let clean_path = util::clean_abs_path(file_path);
    let file_name = clean_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("backup.db")
        .to_string();

    Ok(BackupInspectDto {
        full_path: clean_path.to_string_lossy().to_string(),
        file_name,
        size_bytes: meta.len(),
        schema_version,
        products_count,
        active_batches_count,
        purchases_count,
        sales_count,
        has_images_folder,
        images_count,
    })
}

fn has_configured_admin_password(conn: &Connection) -> bool {
    conn.query_row(
        "SELECT value FROM app_config WHERE key = 'admin_password_hash'",
        [],
        |r| r.get::<_, String>(0),
    )
    .optional()
    .ok()
    .flatten()
    .is_some_and(|s| !s.trim().is_empty())
}

pub fn backup_restore_from_file_svc(
    db: &Db,
    app_paths: &AppPaths,
    state: &BackupState,
    carts: &CartStore,
    admin: &AdminState,
    input: RestoreBackupInput,
) -> AppResult<BackupRestoreResultDto> {
    if state
        .running
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return Err(AppError::validation(
            "Ya hay un respaldo o restauración en curso. Esperá unos segundos.",
        ));
    }
    let _guard = RunGuard(&state.running);

    {
        let conn = db
            .0
            .lock()
            .map_err(|_| AppError::new("DB_ERROR", "No se pudo bloquear la base de datos."))?;
        if has_configured_admin_password(&conn) && !admin.is_unlocked() {
            return Err(AppError::admin_required());
        }
    }

    let candidate_path = util::clean_abs_path(Path::new(input.file_path.trim()));
    let live_db = util::clean_abs_path(&app_paths.app_data_dir.join("stock.db"));
    if candidate_path.to_string_lossy().eq_ignore_ascii_case(&live_db.to_string_lossy()) {
        return Err(AppError::validation(
            "No podés restaurar la base de datos activa sobre sí misma. Elegí una copia de seguridad.",
        ));
    }

    let inspected = backup_inspect_file_svc(&candidate_path)?;

    let pre_restore_backup_path: PathBuf = {
        let mut conn = db
            .0
            .lock()
            .map_err(|_| AppError::new("DB_ERROR", "No se pudo bloquear la base de datos."))?;

        let backups_dir = app_paths.app_data_dir.join("backups");
        std::fs::create_dir_all(&backups_dir)
            .map_err(|e| AppError::db("No se pudo crear la carpeta backups/", e))?;
        let stamp: String = conn
            .query_row(
                "SELECT strftime('%Y%m%d_%H%M%S', 'now', 'localtime')",
                [],
                |r| r.get(0),
            )
            .map_err(|e| AppError::db("Error al obtener marca de tiempo", e))?;
        let safety_path = backups_dir.join(format!("pre_restore_{stamp}.db"));
        let safety_str = safety_path.to_string_lossy().to_string();
        conn.execute("VACUUM INTO ?1", [&safety_str])
            .map_err(|e| AppError::db("No se pudo crear la copia de seguridad previa", e))?;

        // Replace live connection with an in-memory connection so Windows releases file locks on stock.db.
        let mem_conn = Connection::open_in_memory()
            .map_err(|e| AppError::db("No se pudo liberar la conexión activa", e))?;
        let old_conn = std::mem::replace(&mut *conn, mem_conn);
        drop(old_conn);

        let old_tmp = app_paths.app_data_dir.join("stock.db.pre_restore_tmp");
        let wal_path = app_paths.app_data_dir.join("stock.db-wal");
        let shm_path = app_paths.app_data_dir.join("stock.db-shm");

        let _ = std::fs::remove_file(&old_tmp);
        let _ = std::fs::remove_file(&wal_path);
        let _ = std::fs::remove_file(&shm_path);

        let moved_old = if live_db.exists() {
            std::fs::rename(&live_db, &old_tmp)
                .map_err(|e| AppError::new("RESTORE_ERROR", format!("No se pudo apartar la base actual: {e}")))?;
            true
        } else {
            false
        };

        let restore_attempt: Result<Connection, String> = (|| {
            let copied = std::fs::copy(&candidate_path, &live_db)
                .map_err(|e| format!("Error al copiar el backup sobre stock.db: {e}"))?;
            if copied == 0 {
                return Err("La copia restaurada quedó vacía.".to_string());
            }
            if let Ok(file) = std::fs::OpenOptions::new().read(true).open(&live_db) {
                let _ = file.sync_all();
            }
            db::open_connection(&live_db)
                .map_err(|e| format!("No se pudo abrir la base restaurada: {e}"))
        })();

        match restore_attempt {
            Ok(restored_conn) => {
                *conn = restored_conn;
                if moved_old {
                    let _ = std::fs::remove_file(&old_tmp);
                }
            }
            Err(err_msg) => {
                // Rollback to previous database file.
                let _ = std::fs::remove_file(&live_db);
                let _ = std::fs::remove_file(&wal_path);
                let _ = std::fs::remove_file(&shm_path);
                if moved_old {
                    let _ = std::fs::rename(&old_tmp, &live_db);
                }
                if let Ok(orig_conn) = db::open_connection(&live_db) {
                    *conn = orig_conn;
                }
                return Err(AppError::new("RESTORE_ERROR", err_msg));
            }
        }

        util::clean_abs_path(&safety_path)
    };

    if let Ok(mut map) = carts.0.lock() {
        map.clear();
    }
    if let Ok(mut synced) = state.target_synced_changes.lock() {
        synced.clear();
    }
    if let Ok(mut settled) = state.last_settled_changes.lock() {
        *settled = None;
    }
    admin.lock();

    let images_restored = if input.restore_images {
        if let Some(parent) = candidate_path.parent() {
            let src_imgs = parent.join("product_images");
            copy_images_incremental(&src_imgs, &app_paths.product_images_dir)
        } else {
            0
        }
    } else {
        0
    };

    Ok(BackupRestoreResultDto {
        pre_restore_backup_path: pre_restore_backup_path.to_string_lossy().to_string(),
        images_restored,
        products_count: inspected.products_count,
        active_batches_count: inspected.active_batches_count,
        purchases_count: inspected.purchases_count,
        sales_count: inspected.sales_count,
    })
}

#[tauri::command]
pub fn backup_list_files(db: State<'_, Db>) -> AppResult<Vec<BackupFileEntryDto>> {
    let drives = detect_external_drives();
    let conn = db
        .0
        .lock()
        .map_err(|_| AppError::new("DB_ERROR", "No se pudo bloquear la base de datos."))?;
    backup_list_files_svc(&conn, &drives)
}

#[tauri::command]
pub async fn backup_pick_file() -> AppResult<Option<String>> {
    let picked = tauri::async_runtime::spawn_blocking(|| {
        win_file_picker::pick_db_file("Seleccioná la copia de seguridad (.db) a restaurar")
    })
    .await
    .map_err(|e| AppError::new("BACKUP_PICKER_ERROR", format!("No se pudo abrir el selector: {e}")))?;

    Ok(picked.map(|p| util::clean_abs_path(&p).to_string_lossy().to_string()))
}

#[tauri::command]
pub fn backup_inspect_file(file_path: String) -> AppResult<BackupInspectDto> {
    backup_inspect_file_svc(Path::new(file_path.trim()))
}

#[tauri::command]
pub fn backup_restore_from_file(
    app: tauri::AppHandle,
    db: State<'_, Db>,
    app_paths: State<'_, AppPaths>,
    state: State<'_, BackupState>,
    carts: State<'_, CartStore>,
    admin: State<'_, AdminState>,
    input: RestoreBackupInput,
) -> AppResult<BackupRestoreResultDto> {
    let res = backup_restore_from_file_svc(&db, &app_paths, &state, &carts, &admin, input)?;
    let _ = app.emit("backup-status-changed", ());
    let _ = app.emit("carts-updated", ());
    Ok(res)
}

#[tauri::command]
pub async fn backup_pick_folder() -> AppResult<Option<String>> {
    let picked = tauri::async_runtime::spawn_blocking(|| {
        win_folder_picker::pick_folder(
            "Elegí la carpeta donde guardar las copias de seguridad",
        )
    })
    .await
    .map_err(|e| AppError::new("BACKUP_PICKER_ERROR", format!("No se pudo abrir el selector: {e}")))?;

    Ok(picked.map(|p| {
        util::clean_abs_path(&resolve_picked_folder_path(&p))
            .to_string_lossy()
            .to_string()
    }))
}

#[tauri::command]
pub fn backup_open_target_folder(
    app: tauri::AppHandle,
    db: State<'_, Db>,
    target_id: String,
) -> AppResult<()> {
    let drives = detect_external_drives();
    let target_dir = {
        let conn = db
            .0
            .lock()
            .map_err(|_| AppError::new("DB_ERROR", "No se pudo bloquear la base de datos."))?;
        let targets = read_targets(&conn)?;
        let target = targets
            .iter()
            .find(|t| t.id == target_id)
            .ok_or_else(|| AppError::validation("El destino de backup indicado no existe."))?;
        let (dir, _) = resolve_target_path(target, &drives).ok_or_else(|| {
            AppError::validation("El destino no está conectado en este momento.")
        })?;
        dir
    };
    std::fs::create_dir_all(&target_dir)
        .map_err(|e| AppError::db("No se pudo crear la carpeta de destino", e))?;
    app.opener()
        .open_path(target_dir.to_string_lossy().to_string(), None::<&str>)
        .map_err(|e| AppError::new("OPENER_ERROR", format!("No se pudo abrir la carpeta: {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "maquina_stockear_backup_test_{}_{}",
            label,
            db::new_id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn policy_defaults_update_and_validation() {
        let db = Db::open_in_memory().unwrap();
        let conn = db.0.lock().unwrap();
        let state = BackupState::default();

        let p = read_policy(&conn);
        assert!(p.auto_enabled);
        assert_eq!(p.interval_min, 10);
        assert_eq!(p.keep_count, 20);
        assert!(p.sync_images);

        let updated = update_policy_svc(
            &conn,
            &state,
            UpdateBackupPolicyInput {
                auto_enabled: false,
                interval_min: 5,
                keep_count: 15,
                sync_images: false,
            },
        )
        .unwrap();
        assert!(!updated.auto_enabled);
        assert_eq!(updated.interval_min, 5);
        assert_eq!(updated.keep_count, 15);
        assert!(!updated.sync_images);

        assert_eq!(
            update_policy_svc(
                &conn,
                &state,
                UpdateBackupPolicyInput {
                    auto_enabled: true,
                    interval_min: 0,
                    keep_count: 10,
                    sync_images: true,
                },
            )
            .unwrap_err()
            .code,
            "VALIDATION_ERROR"
        );
    }

    #[test]
    fn folder_target_backup_rotation_and_incremental_images() {
        let db = Db::open_in_memory().unwrap();
        let root = temp_dir("folder");
        let app_paths = AppPaths::from_app_data_dir(root.join("app_data"));
        let target_dir = root.join("cloud_folder");
        std::fs::create_dir_all(&app_paths.product_images_dir).unwrap();
        std::fs::write(app_paths.product_images_dir.join("prod1.jpg"), b"img-bytes-1").unwrap();

        let state = BackupState::default();
        {
            let conn = db.0.lock().unwrap();
            update_policy_svc(
                &conn,
                &state,
                UpdateBackupPolicyInput {
                    auto_enabled: true,
                    interval_min: 10,
                    keep_count: 2,
                    sync_images: true,
                },
            )
            .unwrap();
            add_folder_target_svc(
                &conn,
                &state,
                AddFolderTargetInput {
                    path: target_dir.to_string_lossy().to_string(),
                    label: Some("Google Drive".into()),
                },
            )
            .unwrap();
        }

        // Run 3 backups and verify rotation keeps only 2 and image copied once
        let o1 = execute_backup_pass(&db, &app_paths, &state, None, true).unwrap();
        assert_eq!(o1.len(), 1);
        assert_eq!(o1[0].status, "OK");
        assert_eq!(o1[0].images_copied, 1);

        let o2 = execute_backup_pass(&db, &app_paths, &state, None, true).unwrap();
        assert_eq!(o2[0].status, "OK");
        assert_eq!(o2[0].images_copied, 0);

        // Add new image and run 3rd backup
        std::fs::write(app_paths.product_images_dir.join("prod2.jpg"), b"img-bytes-2").unwrap();
        let o3 = execute_backup_pass(&db, &app_paths, &state, None, true).unwrap();
        assert_eq!(o3[0].status, "OK");
        assert_eq!(o3[0].images_copied, 1);

        assert_eq!(count_backup_files(&target_dir), 2);
        assert!(target_dir.join("product_images").join("prod1.jpg").is_file());
        assert!(target_dir.join("product_images").join("prod2.jpg").is_file());

        // Non-forced idle pass skips target since no DB changes occurred
        let idle = execute_backup_pass(&db, &app_paths, &state, None, false).unwrap();
        assert!(idle.is_empty());

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn usb_marker_resolution_survives_drive_letter_change() {
        let root = temp_dir("usb_marker");
        let drive_d = root.join("D_root");
        let drive_e = root.join("E_root");
        std::fs::create_dir_all(&drive_d).unwrap();
        std::fs::create_dir_all(&drive_e).unwrap();

        // Write marker on E_root even though target last saw D:
        let marker_dir = drive_e.join(USB_BACKUP_SUBDIR);
        write_marker_file(
            &marker_dir,
            &UsbMarkerFile {
                marker_id: "marker-123".into(),
                label: "USB-BP".into(),
                app: "maquina_de_stockear".into(),
            },
        )
        .unwrap();

        let target = BackupTargetRecord {
            id: "t1".into(),
            kind: "USB".into(),
            label: "USB-BP".into(),
            folder_path: None,
            usb_marker_id: Some("marker-123".into()),
            usb_volume_serial: Some(9999),
            last_drive_letter: Some("D:".into()),
            enabled: true,
            last_backup_at: None,
            last_backup_file: None,
            last_error: None,
            created_at: "2026-01-01T00:00:00Z".into(),
        };

        let drives = vec![
            MountedDrive {
                drive_letter: "D:".into(),
                root_path: drive_d,
                volume_label: "Otro".into(),
                drive_kind: "USB".into(),
                volume_serial: 1111,
                free_bytes: 1000,
                total_bytes: 2000,
            },
            MountedDrive {
                drive_letter: "E:".into(),
                root_path: drive_e.clone(),
                volume_label: "USB-BP".into(),
                drive_kind: "USB".into(),
                volume_serial: 2222,
                free_bytes: 5000,
                total_bytes: 8000,
            },
        ];

        let (resolved_dir, matched_drive) = resolve_usb_marker_in_roots(&target, &drives).unwrap();
        assert_eq!(matched_drive.drive_letter, "E:");
        assert_eq!(resolved_dir, drive_e.join(USB_BACKUP_SUBDIR));

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn resolve_picked_folder_appends_subfolder_when_needed() {
        assert_eq!(
            resolve_picked_folder_path(Path::new("G:\\Mi unidad")),
            PathBuf::from("G:\\Mi unidad").join(USB_BACKUP_SUBDIR)
        );
        assert_eq!(
            resolve_picked_folder_path(Path::new("C:\\Backups_Stock")),
            PathBuf::from("C:\\Backups_Stock")
        );
        assert_eq!(
            resolve_picked_folder_path(Path::new("C:\\MaquinaDeStockear_Backups")),
            PathBuf::from("C:\\MaquinaDeStockear_Backups")
        );
    }

    #[test]
    fn google_drive_root_detection_identifies_virtual_drive() {
        let root = temp_dir("gdrive_detect");
        assert!(!is_google_drive_root(&root, "USB-BP"));
        assert!(is_google_drive_root(&root, "Google Drive"));

        std::fs::create_dir_all(root.join("Mi unidad")).unwrap();
        assert!(is_google_drive_root(&root, "Unidad local"));

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn inspect_rejects_corrupt_and_non_app_db() {
        let root = temp_dir("inspect_invalid");
        let corrupt = root.join("corrupt.db");
        std::fs::write(&corrupt, b"esto no es sqlite").unwrap();
        assert_eq!(
            backup_inspect_file_svc(&corrupt).unwrap_err().code,
            "VALIDATION_ERROR"
        );

        let empty = root.join("empty.db");
        std::fs::write(&empty, b"").unwrap();
        assert_eq!(
            backup_inspect_file_svc(&empty).unwrap_err().code,
            "VALIDATION_ERROR"
        );

        let foreign_db = root.join("foreign.db");
        {
            let c = Connection::open(&foreign_db).unwrap();
            c.execute("CREATE TABLE other (id INTEGER PRIMARY KEY)", [])
                .unwrap();
        }
        assert_eq!(
            backup_inspect_file_svc(&foreign_db).unwrap_err().code,
            "VALIDATION_ERROR"
        );

        let future_db = root.join("future.db");
        {
            let c = Connection::open(&future_db).unwrap();
            c.execute_batch("PRAGMA user_version = 999;").unwrap();
        }
        assert_eq!(
            backup_inspect_file_svc(&future_db).unwrap_err().code,
            "VALIDATION_ERROR"
        );

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn restore_replaces_db_creates_safety_snapshot_restores_images_and_requires_admin_when_configured() {
        let root = temp_dir("restore_flow");
        let app_data = root.join("app_data");
        let app_paths = AppPaths::from_app_data_dir(app_data.clone());
        std::fs::create_dir_all(&app_paths.product_images_dir).unwrap();
        let live_db_path = app_data.join("stock.db");
        let db = Db::open(&live_db_path).unwrap();

        let backup_dir = root.join("backup_src");
        let backup_imgs = backup_dir.join("product_images");
        std::fs::create_dir_all(&backup_imgs).unwrap();
        std::fs::write(backup_imgs.join("restored_prod.jpg"), b"img-data").unwrap();
        let backup_file = backup_dir.join("stock_backup_20261230_100000.db");

        // Create backup with one product, no admin password.
        {
            let conn = db.0.lock().unwrap();
            let unit_id: String = conn
                .query_row("SELECT id FROM unit WHERE code = 'UNIT'", [], |r| r.get(0))
                .unwrap();
            conn.execute(
                "INSERT INTO product (id, name, unit_id, is_perishable, is_deleted, created_at, updated_at)
                 VALUES ('p-old', 'Viejo', ?1, 0, 0, '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z')",
                [unit_id],
            )
            .unwrap();
            let dst = backup_file.to_string_lossy().to_string();
            conn.execute("VACUUM INTO ?1", [&dst]).unwrap();

            // Mutate live DB and set admin password.
            conn.execute("DELETE FROM product WHERE id = 'p-old'", [])
                .unwrap();
            conn.execute(
                "INSERT INTO app_config (key, value) VALUES ('admin_password_hash', 'dummy-hash')",
                [],
            )
            .unwrap();
        }

        let inspected = backup_inspect_file_svc(&backup_file).unwrap();
        assert_eq!(inspected.products_count, 1);
        assert!(inspected.has_images_folder);
        assert_eq!(inspected.images_count, 1);

        let state = BackupState::default();
        let carts = CartStore::default();
        let admin = AdminState::default();

        // Locked admin must be rejected when password is configured.
        let err = backup_restore_from_file_svc(
            &db,
            &app_paths,
            &state,
            &carts,
            &admin,
            RestoreBackupInput {
                file_path: backup_file.to_string_lossy().to_string(),
                restore_images: true,
            },
        )
        .unwrap_err();
        assert_eq!(err.code, "ADMIN_REQUIRED");

        // Clearing password allows restore when admin is locked.
        {
            let conn = db.0.lock().unwrap();
            conn.execute(
                "DELETE FROM app_config WHERE key = 'admin_password_hash'",
                [],
            )
            .unwrap();
        }
        let res = backup_restore_from_file_svc(
            &db,
            &app_paths,
            &state,
            &carts,
            &admin,
            RestoreBackupInput {
                file_path: backup_file.to_string_lossy().to_string(),
                restore_images: true,
            },
        )
        .unwrap();
        assert_eq!(res.products_count, 1);
        assert_eq!(res.images_restored, 1);
        assert!(Path::new(&res.pre_restore_backup_path).is_file());
        assert!(app_paths.product_images_dir.join("restored_prod.jpg").is_file());

        let restored_name: String = db
            .0
            .lock()
            .unwrap()
            .query_row("SELECT name FROM product WHERE id = 'p-old'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(restored_name, "Viejo");

        let _ = std::fs::remove_dir_all(&root);
    }
}
