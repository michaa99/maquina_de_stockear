import { formatQty } from "../../../api/tauri";

export interface MovementReasonMeta {
  label: string;
  badgeClass: string;
}

export const MOVEMENT_REASON_META: Record<string, MovementReasonMeta> = {
  PURCHASE: {
    label: "Compra",
    badgeClass: "bg-emerald-100 text-emerald-800",
  },
  SALE: {
    label: "Venta",
    badgeClass: "bg-sky-100 text-sky-800",
  },
  SALE_CANCEL: {
    label: "Anulación venta",
    badgeClass: "bg-indigo-100 text-indigo-800",
  },
  PURCHASE_CANCEL: {
    label: "Anulación compra",
    badgeClass: "bg-violet-100 text-violet-800",
  },
  RETURN_RESTOCK: {
    label: "Devolución",
    badgeClass: "bg-teal-100 text-teal-800",
  },
  WASTE_EXPIRED: {
    label: "Merma vencimiento",
    badgeClass: "bg-red-100 text-red-800",
  },
  WASTE_DAMAGED: {
    label: "Merma rotura",
    badgeClass: "bg-rose-100 text-rose-800",
  },
  COUNT_ADJUSTMENT: {
    label: "Conteo físico",
    badgeClass: "bg-amber-100 text-amber-900",
  },
  MANUAL_ADJUSTMENT: {
    label: "Ajuste manual",
    badgeClass: "bg-slate-200 text-slate-800",
  },
};

export function getMovementReasonMeta(reason: string): MovementReasonMeta {
  return (
    MOVEMENT_REASON_META[reason] ?? {
      label: reason,
      badgeClass: "bg-slate-100 text-slate-700",
    }
  );
}

/**
 * Parses a user-entered quantity string into integer base units.
 * - For `unitScale <= 1`, only non-negative integers are allowed.
 * - For `unitScale > 1` (e.g. 1000 for kg/l), allows up to 3 decimal places (`.` or `,`).
 */
export function qtyInputToBaseUnits(
  raw: string,
  unitScale: number,
): number | null {
  const cleaned = raw.trim().replace(",", ".");
  if (!cleaned) return null;

  if (unitScale <= 1) {
    if (!/^\d+$/.test(cleaned)) return null;
    const n = Number.parseInt(cleaned, 10);
    return Number.isSafeInteger(n) && n >= 0 ? n : null;
  }

  if (!/^\d+(\.\d{1,3})?$/.test(cleaned)) return null;
  const num = Number(cleaned);
  if (!Number.isFinite(num) || num < 0) return null;
  const base = Math.round(num * unitScale);
  return Number.isSafeInteger(base) && base >= 0 ? base : null;
}

/**
 * Formats integer base units back into an input string (`.` decimal separator for `<input type="number">`).
 */
export function baseUnitsToQtyInput(qty: number, unitScale: number): string {
  if (unitScale <= 1) {
    return String(Math.round(qty));
  }
  const value = qty / unitScale;
  if (Number.isInteger(value)) {
    return String(value);
  }
  return value.toFixed(3).replace(/0+$/, "").replace(/\.$/, "");
}

export function formatSignedQty(
  delta: number,
  unitScale: number,
  unitSymbol: string,
): string {
  if (delta === 0) {
    return `0 ${unitSymbol}`;
  }
  const sign = delta > 0 ? "+" : "-";
  return `${sign}${formatQty(Math.abs(delta), unitScale, unitSymbol)}`;
}

export function formatUtcToLocalDateTime(isoUtc: string): string {
  const parsed = new Date(isoUtc);
  if (Number.isNaN(parsed.getTime())) {
    return isoUtc;
  }
  const dd = String(parsed.getDate()).padStart(2, "0");
  const mm = String(parsed.getMonth() + 1).padStart(2, "0");
  const yyyy = parsed.getFullYear();
  const hh = String(parsed.getHours()).padStart(2, "0");
  const min = String(parsed.getMinutes()).padStart(2, "0");
  return `${dd}/${mm}/${yyyy} ${hh}:${min}`;
}

export function isAdminRequiredError(err: unknown): boolean {
  if (typeof err === "object" && err !== null && "code" in err) {
    return (err as { code?: unknown }).code === "ADMIN_REQUIRED";
  }
  const text = String(err ?? "");
  return text.includes("ADMIN_REQUIRED");
}
