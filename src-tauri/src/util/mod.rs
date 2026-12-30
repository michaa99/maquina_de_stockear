use std::path::{Component, Path, PathBuf};

use crate::db;
use crate::error::{AppError, AppResult};

/// Normalizes a filesystem path into a clean absolute path without `..` or Windows `\\?\` prefixes.
pub fn clean_abs_path(path: &Path) -> PathBuf {
    let resolved = if let Ok(canon) = std::fs::canonicalize(path) {
        canon
    } else {
        let joined = if path.is_relative() {
            std::env::current_dir()
                .map(|cwd| cwd.join(path))
                .unwrap_or_else(|_| path.to_path_buf())
        } else {
            path.to_path_buf()
        };
        let mut stack = PathBuf::new();
        for comp in joined.components() {
            match comp {
                Component::CurDir => {}
                Component::ParentDir => {
                    stack.pop();
                }
                other => stack.push(other.as_os_str()),
            }
        }
        stack
    };

    #[cfg(windows)]
    {
        let raw = resolved.to_string_lossy();
        if let Some(unc_rest) = raw.strip_prefix(r"\\?\UNC\") {
            return PathBuf::from(format!(r"\\{unc_rest}"));
        }
        if let Some(drive_rest) = raw.strip_prefix(r"\\?\") {
            return PathBuf::from(drive_rest);
        }
    }

    resolved
}

/// Trims whitespace and strips leading zeros so scanner reads with/without leading zeros match.
pub fn normalize_barcode(raw: &str) -> String {
    raw.trim().trim_start_matches('0').to_string()
}

/// Collapses extra whitespace and lowercases a document number for duplicate detection.
pub fn normalize_document_number(raw: &str) -> String {
    raw.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// Normalizes text for case-, accent-, and whitespace-insensitive search and matching.
pub fn normalize_search_text(raw: &str) -> String {
    let collapsed = raw
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    let mut out = String::with_capacity(collapsed.len());
    for ch in collapsed.chars() {
        let mapped = match ch {
            'á' | 'à' | 'â' | 'ä' | 'ã' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'ö' | 'õ' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ý' | 'ÿ' => 'y',
            'ç' => 'c',
            other => other,
        };
        out.push(mapped);
    }
    out
}

/// Normalizes a supplier name for case-, accent-, and whitespace-insensitive comparison.
pub fn normalize_supplier_name(raw: &str) -> String {
    normalize_search_text(raw)
}

/// Reads `cost_alert_pct` from `app_config` (defaults to 5.0%).
pub fn get_cost_alert_pct(conn: &rusqlite::Connection) -> f64 {
    let raw: Option<String> = conn
        .query_row(
            "SELECT value FROM app_config WHERE key = 'cost_alert_pct'",
            [],
            |r| r.get(0),
        )
        .ok();
    raw.and_then(|s| s.trim().parse::<f64>().ok())
        .filter(|v| v.is_finite() && *v >= 0.0)
        .unwrap_or(5.0)
}

/// Computes positive cost increase percentage (`((new - prev) * 100) / prev`), or `None`
/// if `prev_mcents <= 0` or `new_mcents <= prev_mcents`.
pub fn compute_cost_increase_pct(prev_mcents: i64, new_mcents: i64) -> Option<f64> {
    if prev_mcents <= 0 || new_mcents <= prev_mcents {
        return None;
    }
    Some(((new_mcents - prev_mcents) as f64) * 100.0 / (prev_mcents as f64))
}

/// Generates an internal unique barcode for products that don't have one printed.
pub fn generate_internal_barcode() -> String {
    let id = db::new_id().replace('-', "");
    format!("INT-{}", &id[id.len() - 10..].to_uppercase())
}

/// Exact integer multiplication for line totals (`quantity_base * unit_price_cents / unit_scale`),
/// rounded half-up to the nearest cent.
pub fn compute_line_total_cents(quantity_base: i64, unit_price_cents: i64, unit_scale: i64) -> i64 {
    db::compute_line_total_cents(quantity_base, unit_price_cents, unit_scale)
}

/// Computes exact purchase line total in cents from `pack_count` and `pack_cost_cents`.
/// For `unit_scale <= 1`, `pack_count * pack_cost_cents` is exact;
/// for `unit_scale > 1` (kg/liter), `pack_count` holds base units so it divides by `unit_scale` half-up.
pub fn compute_purchase_line_total_cents(
    pack_count: i64,
    pack_cost_cents: i64,
    unit_scale: i64,
) -> i64 {
    if unit_scale <= 1 {
        ((pack_count as i128) * (pack_cost_cents as i128)) as i64
    } else {
        let scale = unit_scale as i128;
        ((pack_count as i128 * pack_cost_cents as i128 + scale / 2) / scale) as i64
    }
}

/// Computes unit cost in millicents per base unit: `round(line_total_cents * 1000 / quantity_base)`.
pub fn compute_unit_cost_mcents(line_total_cents: i64, quantity_base: i64) -> i64 {
    let qty = quantity_base.max(1) as i128;
    ((line_total_cents as i128 * 1000 + qty / 2) / qty) as i64
}

/// Computes cost in cents for a sold batch slice once per line:
/// `round(quantity_base * unit_cost_mcents / 1000)`.
pub fn compute_slice_cost_cents(quantity_base: i64, unit_cost_mcents: i64) -> i64 {
    ((quantity_base as i128 * unit_cost_mcents as i128 + 500) / 1000) as i64
}

/// Validates purchase line cost input mode (`PACK`, `UNIT`, or `SUBTOTAL`).
pub fn validate_cost_input_mode(raw: &str) -> AppResult<&'static str> {
    match raw.trim().to_ascii_uppercase().as_str() {
        "PACK" => Ok("PACK"),
        "UNIT" => Ok("UNIT"),
        "SUBTOTAL" => Ok("SUBTOTAL"),
        _ => Err(AppError::validation(
            "El modo de carga de costo debe ser PACK, UNIT o SUBTOTAL.",
        )),
    }
}

/// Validates discount in basis points (`0..=10_000`, where `1000` = `10%`).
pub fn validate_discount_bps(discount_bps: i64) -> AppResult<i64> {
    if !(0..=10_000).contains(&discount_bps) {
        return Err(AppError::validation(
            "El descuento debe estar entre 0% y 100%.",
        ));
    }
    Ok(discount_bps)
}

/// Validates IVA rate in basis points (`0` = incluido, `1050` = +10,5%, `2100` = +21%).
pub fn validate_iva_bps(iva_bps: i64) -> AppResult<i64> {
    if !matches!(iva_bps, 0 | 1050 | 2100) {
        return Err(AppError::validation(
            "La alícuota de IVA debe ser 0%, 10,5% o 21%.",
        ));
    }
    Ok(iva_bps)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PurchaseLineCostBreakdown {
    pub gross_line_cents: i64,
    pub discount_cents: i64,
    pub net_after_discount_cents: i64,
    pub iva_cents: i64,
    pub line_total_cents: i64,
    pub effective_pack_cost_cents: i64,
    pub unit_cost_mcents: i64,
}

/// Computes exact purchase line totals, discount, IVA, effective pack cost, and unit cost
/// in millicents using `i128` arithmetic with half-up rounding.
pub fn compute_purchase_line_cost(
    pack_count: i64,
    units_per_pack: i64,
    unit_scale: i64,
    cost_input_mode: &str,
    cost_input_cents: i64,
    discount_bps: i64,
    iva_bps: i64,
) -> PurchaseLineCostBreakdown {
    let scale = unit_scale.max(1);
    let safe_pack_count = pack_count.max(1);
    let upp = if scale > 1 { 1 } else { units_per_pack.max(1) };
    let quantity_base = if scale > 1 {
        safe_pack_count
    } else {
        safe_pack_count.saturating_mul(upp)
    };

    let mode = cost_input_mode.trim().to_ascii_uppercase();
    let gross_line_i128: i128 = match mode.as_str() {
        "SUBTOTAL" => cost_input_cents.max(0) as i128,
        "UNIT" if scale <= 1 => (quantity_base as i128) * (cost_input_cents.max(0) as i128),
        _ => compute_purchase_line_total_cents(safe_pack_count, cost_input_cents.max(0), scale)
            as i128,
    };

    let disc = discount_bps.clamp(0, 10_000) as i128;
    let net_after_discount_i128 = (gross_line_i128 * (10_000 - disc) + 5_000) / 10_000;
    let discount_i128 = gross_line_i128 - net_after_discount_i128;

    let iva = iva_bps.max(0) as i128;
    let line_total_i128 = (net_after_discount_i128 * (10_000 + iva) + 5_000) / 10_000;
    let iva_i128 = line_total_i128 - net_after_discount_i128;

    let line_total_cents = line_total_i128 as i64;
    let unit_cost_mcents = compute_unit_cost_mcents(line_total_cents, quantity_base);

    let effective_pack_cost_cents = if scale > 1 {
        unit_cost_mcents_to_sale_unit_cents(unit_cost_mcents, scale)
    } else {
        ((line_total_i128 + (safe_pack_count as i128) / 2) / (safe_pack_count as i128)) as i64
    };

    PurchaseLineCostBreakdown {
        gross_line_cents: gross_line_i128 as i64,
        discount_cents: discount_i128 as i64,
        net_after_discount_cents: net_after_discount_i128 as i64,
        iva_cents: iva_i128 as i64,
        line_total_cents,
        effective_pack_cost_cents,
        unit_cost_mcents,
    }
}

/// Converts millicents per base unit into cents per sale unit (e.g., per kg or per unit).
pub fn unit_cost_mcents_to_sale_unit_cents(unit_cost_mcents: i64, unit_scale: i64) -> i64 {
    let scale = unit_scale.max(1) as i128;
    ((unit_cost_mcents as i128 * scale + 500) / 1000) as i64
}

fn is_leap_year(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0)
}

fn days_in_month(year: i32, month: u32) -> Option<u32> {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => Some(31),
        4 | 6 | 9 | 11 => Some(30),
        2 => Some(if is_leap_year(year) { 29 } else { 28 }),
        _ => None,
    }
}

/// Validates strict `YYYY-MM-DD` format and real calendar validity.
pub fn validate_iso_date_format(raw: &str) -> AppResult<()> {
    let trimmed = raw.trim();
    let bytes = trimmed.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return Err(AppError::expiry_invalid(raw));
    }
    let year: i32 = trimmed[0..4]
        .parse()
        .map_err(|_| AppError::expiry_invalid(raw))?;
    let month: u32 = trimmed[5..7]
        .parse()
        .map_err(|_| AppError::expiry_invalid(raw))?;
    let day: u32 = trimmed[8..10]
        .parse()
        .map_err(|_| AppError::expiry_invalid(raw))?;

    let max_day = days_in_month(year, month).ok_or_else(|| AppError::expiry_invalid(raw))?;
    if !(1..=max_day).contains(&day) || year < 1900 || year > 2100 {
        return Err(AppError::expiry_invalid(raw));
    }
    Ok(())
}

/// Validates expiry date format and ensures it is strictly after `today_iso` (`YYYY-MM-DD`).
pub fn validate_expiry_date(raw: &str, today_iso: &str) -> AppResult<String> {
    let trimmed = raw.trim().to_string();
    validate_iso_date_format(&trimmed)?;
    if trimmed.as_str() <= today_iso {
        return Err(AppError::expiry_in_past(&trimmed));
    }
    Ok(trimmed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn barcode_normalization_trims_and_strips_leading_zeros() {
        assert_eq!(normalize_barcode("  00779123456789 "), "779123456789");
        assert_eq!(normalize_barcode("000"), "");
        assert_eq!(
            normalize_document_number("  R   0001-00004521  "),
            "r 0001-00004521"
        );
    }

    #[test]
    fn line_total_and_millicent_rounding_are_exact() {
        // 2500 g at $4000.00/kg (400_000 cents) -> 1_000_000 cents
        assert_eq!(compute_line_total_cents(2500, 400_000, 1000), 1_000_000);
        assert_eq!(
            compute_purchase_line_total_cents(2500, 400_000, 1000),
            1_000_000
        );

        // Box of $1.000,00 (100_000 cents) with 12 units: 100_000 * 1000 / 12 = 8_333_333.33 -> 8_333_333
        assert_eq!(compute_unit_cost_mcents(100_000, 12), 8_333_333);
        // Box of $10.00 (1_000 cents) with 12 units: 1_000 * 1000 / 12 = 83_333.33 -> 83_333
        assert_eq!(compute_unit_cost_mcents(1_000, 12), 83_333);

        // Selling 12 units at 83_333 mcents: 12 * 83_333 = 999_996 -> /1000 rounded = 1_000
        assert_eq!(compute_slice_cost_cents(12, 83_333), 1_000);

        // Half-up tie check: 1 * 500 / 1000 = 0.5 -> 1
        assert_eq!(compute_slice_cost_cents(1, 500), 1);

        // Kg display conversion
        assert_eq!(unit_cost_mcents_to_sale_unit_cents(400_000, 1000), 400_000);
    }

    #[test]
    fn date_validation_handles_leap_years_and_past_dates() {
        assert!(validate_iso_date_format("2028-02-29").is_ok());
        assert_eq!(
            validate_iso_date_format("2027-02-29").unwrap_err().code,
            "EXPIRY_INVALID"
        );
        assert_eq!(
            validate_expiry_date("2026-12-01", "2026-12-06")
                .unwrap_err()
                .code,
            "EXPIRY_IN_PAST"
        );
        assert_eq!(
            validate_expiry_date("2026-12-06", "2026-12-06")
                .unwrap_err()
                .code,
            "EXPIRY_IN_PAST"
        );
        assert_eq!(
            validate_expiry_date("2026-12-07", "2026-12-06").unwrap(),
            "2026-12-07"
        );
    }

    #[test]
    fn purchase_line_cost_validators_and_invoice_cases() {
        assert_eq!(validate_cost_input_mode(" pack ").unwrap(), "PACK");
        assert_eq!(validate_cost_input_mode("unit").unwrap(), "UNIT");
        assert_eq!(validate_cost_input_mode("SUBTOTAL").unwrap(), "SUBTOTAL");
        assert!(validate_cost_input_mode("BOX").is_err());

        assert_eq!(validate_discount_bps(0).unwrap(), 0);
        assert_eq!(validate_discount_bps(10_000).unwrap(), 10_000);
        assert!(validate_discount_bps(-1).is_err());
        assert!(validate_discount_bps(10_001).is_err());

        assert_eq!(validate_iva_bps(0).unwrap(), 0);
        assert_eq!(validate_iva_bps(1050).unwrap(), 1050);
        assert_eq!(validate_iva_bps(2100).unwrap(), 2100);
        assert!(validate_iva_bps(1000).is_err());

        // Baggio: 2 x Caja x 8, SUBTOTAL = $41.416,03 (exact cent precision)
        let baggio = compute_purchase_line_cost(2, 8, 1, "SUBTOTAL", 4_141_603, 0, 0);
        assert_eq!(baggio.gross_line_cents, 4_141_603);
        assert_eq!(baggio.line_total_cents, 4_141_603);
        assert_eq!(baggio.unit_cost_mcents, 258_850_188);
        assert_eq!(baggio.effective_pack_cost_cents, 2_070_802);

        // Garrapinadas: 20 un, PACK = $599,70, DESC 10%
        let garra = compute_purchase_line_cost(20, 1, 1, "PACK", 59_970, 1000, 0);
        assert_eq!(garra.gross_line_cents, 1_199_400);
        assert_eq!(garra.discount_cents, 119_940);
        assert_eq!(garra.net_after_discount_cents, 1_079_460);
        assert_eq!(garra.iva_cents, 0);
        assert_eq!(garra.line_total_cents, 1_079_460);

        // Pan Dulce Veneziana: 2 x Caja x 6, UNIT = $2.616,47, DESC 14%
        let veneziana = compute_purchase_line_cost(2, 6, 1, "UNIT", 261_647, 1400, 0);
        assert_eq!(veneziana.gross_line_cents, 3_139_764);
        assert_eq!(veneziana.line_total_cents, 2_700_197);

        // Fetas Cheddar: 1 x Caja x 18, UNIT = $1.857,65, IVA +21%
        let cheddar = compute_purchase_line_cost(1, 18, 1, "UNIT", 185_765, 0, 2100);
        assert_eq!(cheddar.gross_line_cents, 3_343_770);
        assert_eq!(cheddar.iva_cents, 702_192);
        assert_eq!(cheddar.line_total_cents, 4_045_962);

        // Pesable: 14.6 kg (14600 g, scale 1000), PACK = $10.479,75/kg, DESC 10%, IVA +10.5%
        let dambo = compute_purchase_line_cost(14_600, 1, 1000, "PACK", 1_047_975, 1000, 1050);
        assert_eq!(dambo.gross_line_cents, 15_300_435);
        assert_eq!(dambo.net_after_discount_cents, 13_770_392);
        assert_eq!(dambo.iva_cents, 1_445_891);
        assert_eq!(dambo.line_total_cents, 15_216_283);

        // Legacy PACK without discount/IVA matches compute_purchase_line_total_cents
        let legacy = compute_purchase_line_cost(5, 12, 1, "PACK", 100_000, 0, 0);
        assert_eq!(
            legacy.line_total_cents,
            compute_purchase_line_total_cents(5, 100_000, 1)
        );
        assert_eq!(legacy.effective_pack_cost_cents, 100_000);
        assert_eq!(legacy.unit_cost_mcents, 8_333_333);
    }
}
