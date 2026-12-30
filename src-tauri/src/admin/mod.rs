use std::sync::Mutex;
use std::time::{Duration, Instant};

use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::Argon2;
use rand_core::OsRng;
use rusqlite::{Connection, OptionalExtension};
use serde::Serialize;
use tauri::State;

use crate::db::Db;
use crate::error::{AppError, AppResult};

pub const MAX_FAILED_ATTEMPTS: u32 = 5;
pub const LOCKOUT_SECS: u64 = 30;
pub const MIN_PASSWORD_LEN: usize = 6;
pub const DEFAULT_TIMEOUT_MIN: i64 = 10;

#[derive(Debug, Default)]
struct AdminInner {
    unlocked_until: Option<Instant>,
    failed_attempts: u32,
    locked_out_until: Option<Instant>,
}

#[derive(Debug, Default)]
pub struct AdminState(Mutex<AdminInner>);

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AdminStatusDto {
    pub configured: bool,
    pub unlocked: bool,
    pub remaining_minutes: i64,
    pub remaining_seconds: i64,
    pub timeout_minutes: i64,
    pub locked_out_seconds: i64,
}

pub fn get_admin_timeout_min(conn: &Connection) -> i64 {
    conn.query_row(
        "SELECT value FROM app_config WHERE key = 'admin_timeout_min'",
        [],
        |r| r.get::<_, String>(0),
    )
    .optional()
    .ok()
    .flatten()
    .and_then(|s| s.trim().parse::<i64>().ok())
    .filter(|&v| (1..=1440).contains(&v))
    .unwrap_or(DEFAULT_TIMEOUT_MIN)
}

fn read_password_hash(conn: &Connection) -> AppResult<Option<String>> {
    conn.query_row(
        "SELECT value FROM app_config WHERE key = 'admin_password_hash'",
        [],
        |r| r.get::<_, String>(0),
    )
    .optional()
    .map_err(|e| AppError::db("Error al consultar configuración de administrador", e))
    .map(|opt| opt.filter(|s| !s.trim().is_empty()))
}

fn write_password_hash(conn: &Connection, hash: &str) -> AppResult<()> {
    conn.execute(
        "INSERT INTO app_config (key, value) VALUES ('admin_password_hash', ?1)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        [hash],
    )
    .map_err(|e| AppError::db("Error al guardar clave de administrador", e))?;
    Ok(())
}

fn hash_password(password: &str) -> AppResult<String> {
    if password.chars().count() < MIN_PASSWORD_LEN {
        return Err(AppError::validation(format!(
            "La clave debe tener al menos {MIN_PASSWORD_LEN} caracteres."
        )));
    }
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|e| AppError::db("Error al generar hash Argon2id", e))
}

fn verify_password(stored_hash: &str, candidate: &str) -> AppResult<bool> {
    let parsed = PasswordHash::new(stored_hash)
        .map_err(|e| AppError::db("Hash de clave de administrador inválido", e))?;
    Ok(Argon2::default()
        .verify_password(candidate.as_bytes(), &parsed)
        .is_ok())
}

impl AdminState {
    pub fn is_unlocked(&self) -> bool {
        self.is_unlocked_at(Instant::now())
    }

    pub fn is_unlocked_at(&self, now: Instant) -> bool {
        let Ok(mut guard) = self.0.lock() else {
            return false;
        };
        match guard.unlocked_until {
            Some(until) if now < until => true,
            Some(_) => {
                guard.unlocked_until = None;
                false
            }
            None => false,
        }
    }

    pub fn require_unlocked(&self) -> AppResult<()> {
        if self.is_unlocked() {
            Ok(())
        } else {
            Err(AppError::admin_required())
        }
    }

    pub fn touch_on_success(&self, conn: &Connection) {
        let timeout_min = get_admin_timeout_min(conn);
        self.touch_at(Instant::now(), timeout_min);
    }

    pub fn touch_at(&self, now: Instant, timeout_min: i64) {
        if let Ok(mut guard) = self.0.lock() {
            if let Some(until) = guard.unlocked_until {
                if now < until {
                    let secs = (timeout_min.max(1) as u64).saturating_mul(60);
                    guard.unlocked_until = Some(now + Duration::from_secs(secs));
                } else {
                    guard.unlocked_until = None;
                }
            }
        }
    }

    pub fn lock(&self) {
        if let Ok(mut guard) = self.0.lock() {
            guard.unlocked_until = None;
        }
    }
}

pub fn status_svc_at(
    conn: &Connection,
    state: &AdminState,
    now: Instant,
) -> AppResult<AdminStatusDto> {
    let configured = read_password_hash(conn)?.is_some();
    let timeout_minutes = get_admin_timeout_min(conn);
    let mut guard = state
        .0
        .lock()
        .map_err(|_| AppError::new("DB_ERROR", "No se pudo bloquear el estado administrador."))?;

    let remaining_seconds = match guard.unlocked_until {
        Some(until) if now < until => {
            let secs = until.duration_since(now).as_secs();
            secs as i64
        }
        Some(_) => {
            guard.unlocked_until = None;
            0
        }
        None => 0,
    };
    let unlocked = remaining_seconds > 0;
    let remaining_minutes = if unlocked {
        (remaining_seconds + 59) / 60
    } else {
        0
    };

    let locked_out_seconds = match guard.locked_out_until {
        Some(until) if now < until => {
            let secs = until.duration_since(now).as_secs();
            secs.max(1) as i64
        }
        Some(_) => {
            guard.locked_out_until = None;
            guard.failed_attempts = 0;
            0
        }
        None => 0,
    };

    Ok(AdminStatusDto {
        configured,
        unlocked,
        remaining_minutes,
        remaining_seconds,
        timeout_minutes,
        locked_out_seconds,
    })
}

pub fn set_password_svc_at(
    conn: &Connection,
    state: &AdminState,
    new_password: &str,
    now: Instant,
) -> AppResult<AdminStatusDto> {
    if read_password_hash(conn)?.is_some() {
        return Err(AppError::validation(
            "La clave de administrador ya está configurada. Usá cambiar clave.",
        ));
    }
    let hash = hash_password(new_password)?;
    write_password_hash(conn, &hash)?;

    let timeout_min = get_admin_timeout_min(conn);
    {
        let mut guard = state
            .0
            .lock()
            .map_err(|_| AppError::new("DB_ERROR", "No se pudo actualizar estado administrador."))?;
        guard.failed_attempts = 0;
        guard.locked_out_until = None;
        guard.unlocked_until = Some(now + Duration::from_secs((timeout_min.max(1) as u64) * 60));
    }

    status_svc_at(conn, state, now)
}

fn verify_and_track_attempts(
    stored_hash: &str,
    candidate: &str,
    state: &AdminState,
    now: Instant,
) -> AppResult<()> {
    {
        let mut guard = state
            .0
            .lock()
            .map_err(|_| AppError::new("DB_ERROR", "No se pudo verificar bloqueo."))?;
        if let Some(until) = guard.locked_out_until {
            if now < until {
                let secs = until.duration_since(now).as_secs().max(1);
                return Err(AppError::admin_locked_out(secs));
            }
            guard.locked_out_until = None;
            guard.failed_attempts = 0;
        }
    }

    let ok = verify_password(stored_hash, candidate)?;
    let mut guard = state
        .0
        .lock()
        .map_err(|_| AppError::new("DB_ERROR", "No se pudo actualizar intentos."))?;
    if ok {
        guard.failed_attempts = 0;
        guard.locked_out_until = None;
        Ok(())
    } else {
        guard.failed_attempts = guard.failed_attempts.saturating_add(1);
        if guard.failed_attempts >= MAX_FAILED_ATTEMPTS {
            guard.failed_attempts = 0;
            guard.locked_out_until = Some(now + Duration::from_secs(LOCKOUT_SECS));
            Err(AppError::admin_locked_out(LOCKOUT_SECS))
        } else {
            let left = MAX_FAILED_ATTEMPTS.saturating_sub(guard.failed_attempts);
            Err(AppError::admin_wrong_password(left))
        }
    }
}

pub fn unlock_svc_at(
    conn: &Connection,
    state: &AdminState,
    password: &str,
    now: Instant,
) -> AppResult<AdminStatusDto> {
    let stored_hash = read_password_hash(conn)?.ok_or_else(AppError::admin_not_configured)?;
    verify_and_track_attempts(&stored_hash, password, state, now)?;

    let timeout_min = get_admin_timeout_min(conn);
    {
        let mut guard = state
            .0
            .lock()
            .map_err(|_| AppError::new("DB_ERROR", "No se pudo activar modo administrador."))?;
        guard.unlocked_until = Some(now + Duration::from_secs((timeout_min.max(1) as u64) * 60));
    }

    status_svc_at(conn, state, now)
}

pub fn change_password_svc_at(
    conn: &Connection,
    state: &AdminState,
    current_password: &str,
    new_password: &str,
    now: Instant,
) -> AppResult<AdminStatusDto> {
    let stored_hash = read_password_hash(conn)?.ok_or_else(AppError::admin_not_configured)?;
    verify_and_track_attempts(&stored_hash, current_password, state, now)?;

    let new_hash = hash_password(new_password)?;
    write_password_hash(conn, &new_hash)?;

    let timeout_min = get_admin_timeout_min(conn);
    state.touch_at(now, timeout_min);
    status_svc_at(conn, state, now)
}

pub fn lock_svc(conn: &Connection, state: &AdminState) -> AppResult<AdminStatusDto> {
    state.lock();
    status_svc_at(conn, state, Instant::now())
}

#[tauri::command]
pub fn admin_status(db: State<'_, Db>, admin: State<'_, AdminState>) -> AppResult<AdminStatusDto> {
    let conn = db
        .0
        .lock()
        .map_err(|_| AppError::new("DB_ERROR", "No se pudo bloquear la base de datos."))?;
    status_svc_at(&conn, &admin, Instant::now())
}

#[tauri::command]
pub fn admin_set_password(
    db: State<'_, Db>,
    admin: State<'_, AdminState>,
    new_password: String,
) -> AppResult<AdminStatusDto> {
    let conn = db
        .0
        .lock()
        .map_err(|_| AppError::new("DB_ERROR", "No se pudo bloquear la base de datos."))?;
    set_password_svc_at(&conn, &admin, &new_password, Instant::now())
}

#[tauri::command]
pub fn admin_change_password(
    db: State<'_, Db>,
    admin: State<'_, AdminState>,
    current_password: String,
    new_password: String,
) -> AppResult<AdminStatusDto> {
    let conn = db
        .0
        .lock()
        .map_err(|_| AppError::new("DB_ERROR", "No se pudo bloquear la base de datos."))?;
    change_password_svc_at(&conn, &admin, &current_password, &new_password, Instant::now())
}

#[tauri::command]
pub fn admin_unlock(
    db: State<'_, Db>,
    admin: State<'_, AdminState>,
    password: String,
) -> AppResult<AdminStatusDto> {
    let conn = db
        .0
        .lock()
        .map_err(|_| AppError::new("DB_ERROR", "No se pudo bloquear la base de datos."))?;
    unlock_svc_at(&conn, &admin, &password, Instant::now())
}

#[tauri::command]
pub fn admin_lock(db: State<'_, Db>, admin: State<'_, AdminState>) -> AppResult<AdminStatusDto> {
    let conn = db
        .0
        .lock()
        .map_err(|_| AppError::new("DB_ERROR", "No se pudo bloquear la base de datos."))?;
    lock_svc(&conn, &admin)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;

    #[test]
    fn admin_setup_requires_min_len_stores_argon2id_hash_and_rejects_second_setup() {
        let db = Db::open_in_memory().unwrap();
        let conn = db.0.lock().unwrap();
        let state = AdminState::default();
        let t0 = Instant::now();

        let init = status_svc_at(&conn, &state, t0).unwrap();
        assert!(!init.configured);
        assert!(!init.unlocked);
        assert_eq!(init.timeout_minutes, 10);

        let err_short = set_password_svc_at(&conn, &state, "12345", t0).unwrap_err();
        assert_eq!(err_short.code, "VALIDATION_ERROR");

        let ok = set_password_svc_at(&conn, &state, "mi_clave_123", t0).unwrap();
        assert!(ok.configured);
        assert!(ok.unlocked);

        let stored: String = conn
            .query_row(
                "SELECT value FROM app_config WHERE key = 'admin_password_hash'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(stored.starts_with("$argon2id$"));
        assert!(!stored.contains("mi_clave_123"));

        let err_dup = set_password_svc_at(&conn, &state, "otra_clave", t0).unwrap_err();
        assert_eq!(err_dup.code, "VALIDATION_ERROR");
    }

    #[test]
    fn admin_unlock_lock_change_password_and_lockout_work() {
        let db = Db::open_in_memory().unwrap();
        let conn = db.0.lock().unwrap();
        let state = AdminState::default();
        let t0 = Instant::now();

        // Unlock before setup fails
        let err_not_conf = unlock_svc_at(&conn, &state, "abcdef", t0).unwrap_err();
        assert_eq!(err_not_conf.code, "ADMIN_NOT_CONFIGURED");

        set_password_svc_at(&conn, &state, "secreto1", t0).unwrap();
        let locked = lock_svc(&conn, &state).unwrap();
        assert!(!locked.unlocked);

        // Wrong password 4 times -> ADMIN_WRONG_PASSWORD, 5th -> ADMIN_LOCKED_OUT
        for _ in 0..4 {
            let err = unlock_svc_at(&conn, &state, "malapass", t0).unwrap_err();
            assert_eq!(err.code, "ADMIN_WRONG_PASSWORD");
        }
        let err_lockout = unlock_svc_at(&conn, &state, "malapass", t0).unwrap_err();
        assert_eq!(err_lockout.code, "ADMIN_LOCKED_OUT");

        // Even right password is blocked while lockout lasts
        let err_still = unlock_svc_at(&conn, &state, "secreto1", t0 + Duration::from_secs(10)).unwrap_err();
        assert_eq!(err_still.code, "ADMIN_LOCKED_OUT");

        // After 30s passes, right password unlocks
        let t_after = t0 + Duration::from_secs(31);
        let st = unlock_svc_at(&conn, &state, "secreto1", t_after).unwrap();
        assert!(st.unlocked);

        // Change password rejects wrong current and accepts valid change
        let err_chg = change_password_svc_at(&conn, &state, "incorrecta", "nuevo123", t_after).unwrap_err();
        assert_eq!(err_chg.code, "ADMIN_WRONG_PASSWORD");

        change_password_svc_at(&conn, &state, "secreto1", "nuevo123", t_after).unwrap();
        state.lock();
        let err_old = unlock_svc_at(&conn, &state, "secreto1", t_after).unwrap_err();
        assert_eq!(err_old.code, "ADMIN_WRONG_PASSWORD");
        let st_new = unlock_svc_at(&conn, &state, "nuevo123", t_after).unwrap();
        assert!(st_new.unlocked);
    }

    #[test]
    fn admin_inactivity_timeout_expires_and_protected_touch_renews_while_status_does_not() {
        let db = Db::open_in_memory().unwrap();
        let conn = db.0.lock().unwrap();
        let state = AdminState::default();
        let t0 = Instant::now();

        set_password_svc_at(&conn, &state, "secreto1", t0).unwrap();

        // Reading status at +5min does NOT renew the timer
        let st_5m = status_svc_at(&conn, &state, t0 + Duration::from_secs(5 * 60)).unwrap();
        assert!(st_5m.unlocked);
        assert_eq!(st_5m.remaining_minutes, 5);

        // Protected activity at +8min extends to +18min
        state.touch_at(t0 + Duration::from_secs(8 * 60), 10);
        let st_12m = status_svc_at(&conn, &state, t0 + Duration::from_secs(12 * 60)).unwrap();
        assert!(st_12m.unlocked);

        // Past +18min (no activity for 10min) expires automatically
        let t_exp = t0 + Duration::from_secs(18 * 60 + 1);
        assert!(!state.is_unlocked_at(t_exp));
        let st_exp = status_svc_at(&conn, &state, t_exp).unwrap();
        assert!(!st_exp.unlocked);
        assert_eq!(st_exp.remaining_seconds, 0);
    }
}
