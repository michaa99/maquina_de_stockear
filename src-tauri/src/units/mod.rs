use rusqlite::{Connection, OptionalExtension};
use serde::Serialize;
use tauri::State;

use crate::db::Db;
use crate::error::{AppError, AppResult};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UnitDto {
    pub id: String,
    pub code: String,
    pub name: String,
    pub symbol: String,
    pub scale: i64,
}

pub fn list_units_svc(conn: &Connection) -> AppResult<Vec<UnitDto>> {
    let mut stmt = conn
        .prepare("SELECT id, code, name, symbol, scale FROM unit ORDER BY scale ASC, name ASC")
        .map_err(|e| AppError::db("Error al consultar unidades", e))?;

    let rows = stmt
        .query_map([], |r| {
            Ok(UnitDto {
                id: r.get(0)?,
                code: r.get(1)?,
                name: r.get(2)?,
                symbol: r.get(3)?,
                scale: r.get(4)?,
            })
        })
        .map_err(|e| AppError::db("Error al leer unidades", e))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| AppError::db("Error al mapear unidades", e))?;

    Ok(rows)
}

pub fn find_unit_by_id_svc(conn: &Connection, unit_id: &str) -> AppResult<UnitDto> {
    conn.query_row(
        "SELECT id, code, name, symbol, scale FROM unit WHERE id = ?1",
        [unit_id],
        |r| {
            Ok(UnitDto {
                id: r.get(0)?,
                code: r.get(1)?,
                name: r.get(2)?,
                symbol: r.get(3)?,
                scale: r.get(4)?,
            })
        },
    )
    .optional()
    .map_err(|e| AppError::db("Error al buscar unidad", e))?
    .ok_or_else(AppError::unit_not_found)
}

pub fn find_unit_by_code_svc(conn: &Connection, code: &str) -> AppResult<UnitDto> {
    conn.query_row(
        "SELECT id, code, name, symbol, scale FROM unit WHERE code = ?1",
        [code],
        |r| {
            Ok(UnitDto {
                id: r.get(0)?,
                code: r.get(1)?,
                name: r.get(2)?,
                symbol: r.get(3)?,
                scale: r.get(4)?,
            })
        },
    )
    .optional()
    .map_err(|e| AppError::db("Error al buscar unidad por código", e))?
    .ok_or_else(AppError::unit_not_found)
}

#[tauri::command]
pub fn unit_list(db: State<'_, Db>) -> AppResult<Vec<UnitDto>> {
    let conn = db
        .0
        .lock()
        .map_err(|_| AppError::new("DB_ERROR", "No se pudo bloquear la base de datos."))?;
    list_units_svc(&conn)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;

    #[test]
    fn unit_list_and_code_lookup_work() {
        let db = Db::open_in_memory().unwrap();
        let conn = db.0.lock().unwrap();
        let units = list_units_svc(&conn).unwrap();
        assert_eq!(units.len(), 3);
        let kg = find_unit_by_code_svc(&conn, "KG").unwrap();
        assert_eq!(kg.scale, 1000);
        assert_eq!(kg.symbol, "kg");
    }
}
