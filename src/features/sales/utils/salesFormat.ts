export type SaleDatePreset =
  | "TODAY"
  | "YESTERDAY"
  | "LAST_7_DAYS"
  | "THIS_MONTH"
  | "ALL";

function formatLocalIsoDate(date: Date): string {
  const yyyy = String(date.getFullYear()).padStart(4, "0");
  const mm = String(date.getMonth() + 1).padStart(2, "0");
  const dd = String(date.getDate()).padStart(2, "0");
  return `${yyyy}-${mm}-${dd}`;
}

export function getDatePresetRange(
  preset: SaleDatePreset,
  now: Date = new Date(),
): { dateFrom: string; dateTo: string } {
  if (preset === "ALL") {
    return { dateFrom: "", dateTo: "" };
  }

  const today = new Date(now.getFullYear(), now.getMonth(), now.getDate());
  const todayIso = formatLocalIsoDate(today);

  if (preset === "TODAY") {
    return { dateFrom: todayIso, dateTo: todayIso };
  }

  if (preset === "YESTERDAY") {
    const y = new Date(today);
    y.setDate(today.getDate() - 1);
    const yIso = formatLocalIsoDate(y);
    return { dateFrom: yIso, dateTo: yIso };
  }

  if (preset === "LAST_7_DAYS") {
    const start = new Date(today);
    start.setDate(today.getDate() - 6);
    return { dateFrom: formatLocalIsoDate(start), dateTo: todayIso };
  }

  // THIS_MONTH
  const firstOfMonth = new Date(today.getFullYear(), today.getMonth(), 1);
  return { dateFrom: formatLocalIsoDate(firstOfMonth), dateTo: todayIso };
}

export const RETURN_REASON_LABELS: Record<string, string> = {
  EXCHANGE: "Cambio",
  EXPIRED: "Vencido",
  DAMAGED: "Dañado / Roto",
  OTHER: "Otro motivo",
};

export const RETURN_DESTINATION_LABELS: Record<string, string> = {
  RESTOCK: "Reingresado al stock",
  DISCARD: "Descartado",
};

export function shortSaleId(id: string): string {
  const clean = id.replace(/-/g, "").trim();
  const tail = clean.length > 8 ? clean.slice(-8) : clean;
  return tail.toUpperCase();
}

export function formatMarginPct(pct: number): string {
  return `${pct.toFixed(1).replace(".", ",")}%`;
}
