import { formatCents } from "../../../api/tauri";

export type FinanceDatePreset =
  | "TODAY"
  | "LAST_7_DAYS"
  | "LAST_30_DAYS"
  | "THIS_MONTH"
  | "PREV_MONTH"
  | "ALL";

function formatLocalIsoDate(date: Date): string {
  const yyyy = String(date.getFullYear()).padStart(4, "0");
  const mm = String(date.getMonth() + 1).padStart(2, "0");
  const dd = String(date.getDate()).padStart(2, "0");
  return `${yyyy}-${mm}-${dd}`;
}

export function getFinanceDatePresetRange(
  preset: FinanceDatePreset,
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

  if (preset === "LAST_7_DAYS") {
    const start = new Date(today);
    start.setDate(today.getDate() - 6);
    return { dateFrom: formatLocalIsoDate(start), dateTo: todayIso };
  }

  if (preset === "LAST_30_DAYS") {
    const start = new Date(today);
    start.setDate(today.getDate() - 29);
    return { dateFrom: formatLocalIsoDate(start), dateTo: todayIso };
  }

  if (preset === "PREV_MONTH") {
    const firstPrev = new Date(today.getFullYear(), today.getMonth() - 1, 1);
    const lastPrev = new Date(today.getFullYear(), today.getMonth(), 0);
    return {
      dateFrom: formatLocalIsoDate(firstPrev),
      dateTo: formatLocalIsoDate(lastPrev),
    };
  }

  // THIS_MONTH
  const firstOfMonth = new Date(today.getFullYear(), today.getMonth(), 1);
  return { dateFrom: formatLocalIsoDate(firstOfMonth), dateTo: todayIso };
}

export function formatSignedCents(cents: number): string {
  if (cents === 0) return formatCents(0);
  const abs = Math.abs(cents);
  return cents > 0 ? `+${formatCents(abs)}` : `-${formatCents(abs)}`;
}

export function shortLocalDateLabel(isoDate: string): string {
  const parts = isoDate.split("-");
  if (parts.length !== 3) return isoDate;
  return `${parts[2]}/${parts[1]}`;
}
