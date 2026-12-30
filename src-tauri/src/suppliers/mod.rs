use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::db::{self, Db};
use crate::error::{AppError, AppResult};
use crate::util;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SupplierDto {
    pub id: String,
    pub name: String,
    pub phone: Option<String>,
    pub notes: Option<String>,
    pub is_system: bool,
    pub created_at: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateSupplierInput {
    pub name: String,
    pub phone: Option<String>,
    pub notes: Option<String>,
}

pub fn list_suppliers_svc(conn: &Connection) -> AppResult<Vec<SupplierDto>> {
    let mut stmt = conn
        .prepare(
            "SELECT id, name, phone, notes, is_system, created_at
             FROM supplier
             WHERE is_deleted = 0
             ORDER BY name ASC",
        )
        .map_err(|e| AppError::db("Error al listar proveedores", e))?;

    let rows = stmt
        .query_map([], |r| {
            let sys: i64 = r.get(4)?;
            Ok(SupplierDto {
                id: r.get(0)?,
                name: r.get(1)?,
                phone: r.get(2)?,
                notes: r.get(3)?,
                is_system: sys == 1,
                created_at: r.get(5)?,
            })
        })
        .map_err(|e| AppError::db("Error al leer proveedores", e))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| AppError::db("Error al mapear proveedores", e))?;

    Ok(rows)
}

pub fn create_supplier_svc(
    conn: &Connection,
    input: CreateSupplierInput,
) -> AppResult<SupplierDto> {
    let name = input
        .name
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if name.is_empty() {
        return Err(AppError::validation(
            "El nombre del proveedor es obligatorio.",
        ));
    }

    let target_norm = util::normalize_supplier_name(&name);
    let mut dup_stmt = conn
        .prepare("SELECT id, name FROM supplier WHERE is_deleted = 0")
        .map_err(|e| AppError::db("Error al verificar proveedores existentes", e))?;
    let existing = dup_stmt
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
        .map_err(|e| AppError::db("Error al leer proveedores existentes", e))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| AppError::db("Error al mapear proveedores existentes", e))?;

    if let Some((existing_id, existing_name)) = existing
        .into_iter()
        .find(|(_, existing_name)| util::normalize_supplier_name(existing_name) == target_norm)
    {
        return Err(AppError::supplier_duplicate(&existing_id, &existing_name));
    }

    let phone = input
        .phone
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let notes = input
        .notes
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    let id = db::new_id();
    let created_at =
        db::now_utc_iso(conn).map_err(|e| AppError::db("Error al obtener fecha UTC", e))?;

    if let Err(err) = conn.execute(
        "INSERT INTO supplier (id, name, phone, notes, is_deleted, created_at)
         VALUES (?1, ?2, ?3, ?4, 0, ?5)",
        (&id, &name, &phone, &notes, &created_at),
    ) {
        if let rusqlite::Error::SqliteFailure(sqlite_err, _) = &err {
            if sqlite_err.code == rusqlite::ErrorCode::ConstraintViolation {
                return Err(AppError::supplier_duplicate("", &name));
            }
        }
        return Err(AppError::db("Error al crear proveedor", err));
    }

    Ok(SupplierDto {
        id,
        name,
        phone,
        notes,
        is_system: false,
        created_at,
    })
}

#[tauri::command]
pub fn supplier_list(db: State<'_, Db>) -> AppResult<Vec<SupplierDto>> {
    let conn = db
        .0
        .lock()
        .map_err(|_| AppError::new("DB_ERROR", "No se pudo bloquear la base de datos."))?;
    list_suppliers_svc(&conn)
}

#[tauri::command]
pub fn supplier_create(
    db: State<'_, Db>,
    input: CreateSupplierInput,
) -> AppResult<SupplierDto> {
    let conn = db
        .0
        .lock()
        .map_err(|_| AppError::new("DB_ERROR", "No se pudo bloquear la base de datos."))?;
    create_supplier_svc(&conn, input)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;

    #[test]
    fn supplier_create_and_list_work() {
        let db = Db::open_in_memory().unwrap();
        let conn = db.0.lock().unwrap();

        // Migration 0001 seeds "Stock inicial"
        let seeded = list_suppliers_svc(&conn).unwrap();
        assert_eq!(seeded.len(), 1);
        assert_eq!(seeded[0].name, "Stock inicial");

        let err = create_supplier_svc(
            &conn,
            CreateSupplierInput {
                name: "   ".to_string(),
                phone: None,
                notes: None,
            },
        )
        .unwrap_err();
        assert_eq!(err.code, "VALIDATION_ERROR");

        // Rejects duplicate against seeded "Stock inicial" regardless of case/spacing
        let dup_seeded = create_supplier_svc(
            &conn,
            CreateSupplierInput {
                name: "  STOCK   INICIAL ".to_string(),
                phone: None,
                notes: None,
            },
        )
        .unwrap_err();
        assert_eq!(dup_seeded.code, "SUPPLIER_DUPLICATE");
        assert_eq!(
            dup_seeded
                .details
                .as_ref()
                .and_then(|d| d.get("existingSupplierName"))
                .and_then(|v| v.as_str()),
            Some("Stock inicial")
        );

        let created = create_supplier_svc(
            &conn,
            CreateSupplierInput {
                name: "  Distribuidora   Córdoba  ".to_string(),
                phone: Some(" 11-4444-5555 ".to_string()),
                notes: None,
            },
        )
        .unwrap();
        assert_eq!(created.name, "Distribuidora Córdoba");
        assert_eq!(created.phone.as_deref(), Some("11-4444-5555"));

        // Rejects accent/case/whitespace duplicate against newly created supplier
        let dup_accent = create_supplier_svc(
            &conn,
            CreateSupplierInput {
                name: "distribuidora cordoba".to_string(),
                phone: None,
                notes: None,
            },
        )
        .unwrap_err();
        assert_eq!(dup_accent.code, "SUPPLIER_DUPLICATE");
        assert_eq!(
            dup_accent
                .details
                .as_ref()
                .and_then(|d| d.get("existingSupplierId"))
                .and_then(|v| v.as_str()),
            Some(created.id.as_str())
        );

        let all = list_suppliers_svc(&conn).unwrap();
        assert_eq!(all.len(), 2);
    }
}
