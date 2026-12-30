use std::fmt;

use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppError {
    pub code: &'static str,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub details: Option<serde_json::Value>,
}

impl AppError {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            details: None,
        }
    }

    pub fn with_details(
        code: &'static str,
        message: impl Into<String>,
        details: serde_json::Value,
    ) -> Self {
        Self {
            code,
            message: message.into(),
            details: Some(details),
        }
    }

    pub fn draft_not_found() -> Self {
        Self::new("DRAFT_NOT_FOUND", "El borrador de ingreso no existe.")
    }

    pub fn draft_not_open() -> Self {
        Self::new(
            "DRAFT_NOT_OPEN",
            "El borrador de ingreso ya fue cerrado o descartado.",
        )
    }

    pub fn draft_empty() -> Self {
        Self::new(
            "DRAFT_EMPTY",
            "Agregá al menos una línea antes de cerrar el ingreso.",
        )
    }

    pub fn supplier_not_found() -> Self {
        Self::new(
            "SUPPLIER_NOT_FOUND",
            "Seleccioná un proveedor válido para cerrar el ingreso.",
        )
    }

    pub fn supplier_duplicate(existing_id: &str, existing_name: &str) -> Self {
        Self::with_details(
            "SUPPLIER_DUPLICATE",
            format!("Ya existe ese proveedor ('{existing_name}'). Podés seleccionarlo de la lista."),
            serde_json::json!({
                "existingSupplierId": existing_id,
                "existingSupplierName": existing_name,
            }),
        )
    }

    pub fn expiry_required(product_name: &str) -> Self {
        Self::with_details(
            "EXPIRY_REQUIRED",
            format!("El producto perecedero '{product_name}' requiere fecha de vencimiento."),
            serde_json::json!({ "productName": product_name }),
        )
    }

    pub fn expiry_invalid(raw: &str) -> Self {
        Self::with_details(
            "EXPIRY_INVALID",
            format!("La fecha de vencimiento '{raw}' no tiene un formato válido (YYYY-MM-DD)."),
            serde_json::json!({ "value": raw }),
        )
    }

    pub fn expiry_in_past(date_iso: &str) -> Self {
        Self::with_details(
            "EXPIRY_IN_PAST",
            format!("La fecha de vencimiento '{date_iso}' debe ser posterior a hoy."),
            serde_json::json!({ "expiryDate": date_iso }),
        )
    }

    pub fn cost_mismatch(product_name: &str) -> Self {
        Self::with_details(
            "COST_MISMATCH",
            format!(
                "Ya existe una línea para '{product_name}' con el mismo vencimiento y distinto costo."
            ),
            serde_json::json!({ "productName": product_name }),
        )
    }

    pub fn price_change_invalid(message: impl Into<String>) -> Self {
        Self::new("PRICE_CHANGE_INVALID", message)
    }

    pub fn barcode_duplicate(existing_product_name: &str, barcode: &str) -> Self {
        Self::with_details(
            "BARCODE_DUPLICATE",
            format!(
                "El código '{barcode}' ya pertenece al producto '{existing_product_name}'."
            ),
            serde_json::json!({
                "existingProductName": existing_product_name,
                "barcode": barcode,
            }),
        )
    }

    pub fn invalid_quantity(message: impl Into<String>) -> Self {
        Self::new("INVALID_QUANTITY", message)
    }

    pub fn invalid_price(message: impl Into<String>) -> Self {
        Self::new("INVALID_PRICE", message)
    }

    pub fn item_not_found() -> Self {
        Self::new("ITEM_NOT_FOUND", "La línea del borrador no existe.")
    }

    pub fn unit_not_found() -> Self {
        Self::new("UNIT_NOT_FOUND", "La unidad de medida indicada no existe.")
    }

    pub fn validation(message: impl Into<String>) -> Self {
        Self::new("VALIDATION_ERROR", message)
    }

    pub fn product_barcode_exists() -> Self {
        Self::new(
            "PRODUCT_BARCODE_EXISTS",
            "Este producto ya tiene un código de barras de unidad asignado.",
        )
    }

    pub fn presentation_locked(message: impl Into<String>) -> Self {
        Self::new("PRESENTATION_LOCKED", message)
    }

    pub fn perishable_locked() -> Self {
        Self::new(
            "PERISHABLE_LOCKED",
            "No se puede cambiar si el producto es perecedero porque ya tiene lotes registrados.",
        )
    }

    pub fn base_presentation_protected() -> Self {
        Self::new(
            "BASE_PRESENTATION_PROTECTED",
            "La presentación base no se puede archivar ni cambiar de factor (siempre equivale a 1).",
        )
    }

    pub fn product_has_stock(stock: i64) -> Self {
        Self::with_details(
            "PRODUCT_HAS_STOCK",
            format!("No se puede archivar el producto porque todavía tiene stock ({stock})."),
            serde_json::json!({ "stockQuantity": stock }),
        )
    }

    pub fn purchase_not_cancellable(
        message: impl Into<String>,
        blocking_batches: serde_json::Value,
    ) -> Self {
        Self::with_details(
            "PURCHASE_NOT_CANCELLABLE",
            message,
            serde_json::json!({ "blockingBatches": blocking_batches }),
        )
    }

    pub fn admin_required() -> Self {
        Self::new(
            "ADMIN_REQUIRED",
            "Esta acción requiere activar el modo administrador.",
        )
    }

    pub fn admin_not_configured() -> Self {
        Self::new(
            "ADMIN_NOT_CONFIGURED",
            "Todavía no hay una clave de administrador configurada.",
        )
    }

    pub fn admin_wrong_password(attempts_left: u32) -> Self {
        Self::with_details(
            "ADMIN_WRONG_PASSWORD",
            if attempts_left > 0 {
                format!(
                    "Clave de administrador incorrecta. Te {word} {attempts_left} {noun}.",
                    word = if attempts_left == 1 { "queda" } else { "quedan" },
                    noun = if attempts_left == 1 { "intento" } else { "intentos" },
                )
            } else {
                "Clave de administrador incorrecta.".to_string()
            },
            serde_json::json!({ "attemptsLeft": attempts_left }),
        )
    }

    pub fn admin_locked_out(seconds_left: u64) -> Self {
        Self::with_details(
            "ADMIN_LOCKED_OUT",
            format!(
                "Demasiados intentos fallidos. Esperá {seconds_left} segundos para volver a intentar."
            ),
            serde_json::json!({ "secondsLeft": seconds_left }),
        )
    }

    pub fn adjustment_empty() -> Self {
        Self::new(
            "ADJUSTMENT_EMPTY",
            "El ajuste masivo no modifica ningún precio vigente.",
        )
    }

    pub fn db(context: &str, err: impl fmt::Display) -> Self {
        eprintln!("[DB_ERROR] {context}: {err}");
        Self::new("DB_ERROR", format!("{context}: {err}"))
    }
}

impl fmt::Display for AppError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}] {}", self.code, self.message)
    }
}

impl std::error::Error for AppError {}

pub type AppResult<T> = Result<T, AppError>;
