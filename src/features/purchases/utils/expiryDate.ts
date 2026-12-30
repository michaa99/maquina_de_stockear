export type ParseExpiryResult =
  | { ok: true; isoDate: string }
  | {
      ok: false;
      error: string;
      reason?: "empty" | "format" | "calendar" | "not_future";
      code?: "EXPIRY_REQUIRED" | "EXPIRY_INVALID" | "EXPIRY_IN_PAST";
    };

export interface ExpiryFieldValidationError {
  code: "EXPIRY_INVALID" | "EXPIRY_IN_PAST";
  error: string;
}

export interface ParseExpiryOptions {
  mustBeAfterToday?: boolean;
  todayIso?: string;
}

export function getTodayLocalIso(now: Date = new Date()): string {
  const yyyy = String(now.getFullYear()).padStart(4, "0");
  const mm = String(now.getMonth() + 1).padStart(2, "0");
  const dd = String(now.getDate()).padStart(2, "0");
  return `${yyyy}-${mm}-${dd}`;
}

export function formatExpiryDateInput(
  nextValue: string,
  prevValue = "",
): string {
  const isoMatch = /^(\d{4})-(\d{2})-(\d{2})$/.exec(nextValue.trim());
  if (isoMatch) {
    return `${isoMatch[3]}/${isoMatch[2]}/${isoMatch[1]}`;
  }

  const isDeleting = nextValue.length < prevValue.length;

  if (!isDeleting) {
    const singleDayMatch = /^(\d)[/-]$/.exec(nextValue);
    if (singleDayMatch) {
      return `0${singleDayMatch[1]}/`;
    }
    const singleMonthMatch = /^(\d{2})[/-](\d)[/-]$/.exec(nextValue);
    if (singleMonthMatch) {
      return `${singleMonthMatch[1]}/0${singleMonthMatch[2]}/`;
    }
  }

  const digits = nextValue.replace(/\D/g, "").slice(0, 8);
  const prevDigits = prevValue.replace(/\D/g, "");
  const shouldAppendTrailingSlash =
    !isDeleting &&
    (digits.length > prevDigits.length ||
      nextValue.endsWith("/") ||
      nextValue.endsWith("-") ||
      prevValue.endsWith("/"));

  if (digits.length === 0) return "";
  if (digits.length === 1) return digits;
  if (digits.length === 2) {
    return shouldAppendTrailingSlash ? `${digits}/` : digits;
  }
  if (digits.length === 3) {
    return `${digits.slice(0, 2)}/${digits.slice(2)}`;
  }
  if (digits.length === 4) {
    return shouldAppendTrailingSlash
      ? `${digits.slice(0, 2)}/${digits.slice(2)}/`
      : `${digits.slice(0, 2)}/${digits.slice(2)}`;
  }
  return `${digits.slice(0, 2)}/${digits.slice(2, 4)}/${digits.slice(4)}`;
}

function isLeapYear(year: number): boolean {
  return (year % 4 === 0 && year % 100 !== 0) || year % 400 === 0;
}

function daysInMonth(year: number, month: number): number | null {
  switch (month) {
    case 1:
    case 3:
    case 5:
    case 7:
    case 8:
    case 10:
    case 12:
      return 31;
    case 4:
    case 6:
    case 9:
    case 11:
      return 30;
    case 2:
      return isLeapYear(year) ? 29 : 28;
    default:
      return null;
  }
}

function validateYmd(
  year: number,
  month: number,
  day: number,
  options?: ParseExpiryOptions,
): ParseExpiryResult {
  if (year < 1900 || year > 2100) {
    return {
      ok: false,
      error: "Año fuera de rango válido.",
      reason: "calendar",
      code: "EXPIRY_INVALID",
    };
  }
  const maxDay = daysInMonth(year, month);
  if (maxDay === null || day < 1 || day > maxDay) {
    return {
      ok: false,
      error: "Fecha de vencimiento inexistente en el calendario.",
      reason: "calendar",
      code: "EXPIRY_INVALID",
    };
  }
  const yyyy = String(year).padStart(4, "0");
  const mm = String(month).padStart(2, "0");
  const dd = String(day).padStart(2, "0");
  const isoDate = `${yyyy}-${mm}-${dd}`;

  if (options?.mustBeAfterToday) {
    const todayIso = options.todayIso ?? getTodayLocalIso();
    if (isoDate <= todayIso) {
      return {
        ok: false,
        error: "La fecha de vencimiento debe ser posterior a hoy.",
        reason: "not_future",
        code: "EXPIRY_IN_PAST",
      };
    }
  }

  return { ok: true, isoDate };
}

/**
 * Parses quick expiry inputs:
 * - `ddmmaa` (6 digits -> 20aa)
 * - `ddmmaaaa` (8 digits)
 * - `dd/mm/aaaa` or `dd-mm-aaaa` (also supports 2-digit year `dd/mm/aa`)
 * - `yyyy-mm-dd`
 */
export function parseFastExpiryDate(
  raw: string,
  options?: ParseExpiryOptions,
): ParseExpiryResult {
  const trimmed = raw.trim();
  if (!trimmed) {
    return {
      ok: false,
      error: "Ingresá una fecha de vencimiento.",
      reason: "empty",
      code: "EXPIRY_REQUIRED",
    };
  }

  const isoMatch = /^(\d{4})-(\d{2})-(\d{2})$/.exec(trimmed);
  if (isoMatch) {
    return validateYmd(
      Number(isoMatch[1]),
      Number(isoMatch[2]),
      Number(isoMatch[3]),
      options,
    );
  }

  const digitsOnly = /^(\d{6}|\d{8})$/.exec(trimmed);
  if (digitsOnly) {
    const day = Number(trimmed.slice(0, 2));
    const month = Number(trimmed.slice(2, 4));
    const yearRaw = trimmed.slice(4);
    const year = yearRaw.length === 2 ? 2000 + Number(yearRaw) : Number(yearRaw);
    return validateYmd(year, month, day, options);
  }

  const slashMatch = /^(\d{1,2})[/-](\d{1,2})[/-](\d{2}|\d{4})$/.exec(trimmed);
  if (slashMatch) {
    const day = Number(slashMatch[1]);
    const month = Number(slashMatch[2]);
    const yearStr = slashMatch[3];
    const year = yearStr.length === 2 ? 2000 + Number(yearStr) : Number(yearStr);
    return validateYmd(year, month, day, options);
  }

  return {
    ok: false,
    error: "Formato inválido. Usá dd/mm/aa o dd/mm/aaaa.",
    reason: "format",
    code: "EXPIRY_INVALID",
  };
}

export function validateExpiryFieldOnBlurWithCode(
  raw: string,
  options?: ParseExpiryOptions,
): ExpiryFieldValidationError | null {
  if (raw.trim() === "") return null;
  const res = parseFastExpiryDate(raw, {
    mustBeAfterToday: true,
    ...options,
  });
  if (res.ok) return null;
  return {
    code: res.reason === "not_future" ? "EXPIRY_IN_PAST" : "EXPIRY_INVALID",
    error: res.error,
  };
}

export function validateExpiryFieldOnBlur(
  raw: string,
  options?: ParseExpiryOptions,
): string | null {
  return validateExpiryFieldOnBlurWithCode(raw, options)?.error ?? null;
}

export function isoDateToDisplay(isoDate: string | null | undefined): string {
  if (!isoDate) return "";
  const match = /^(\d{4})-(\d{2})-(\d{2})$/.exec(isoDate.trim());
  if (!match) return isoDate;
  return `${match[3]}/${match[2]}/${match[1]}`;
}

export function toBaseQuantity(displayQty: number, unitScale: number): number {
  if (unitScale <= 1) {
    return Math.round(displayQty);
  }
  return Math.round(displayQty * unitScale);
}

export function fromBaseQuantity(baseQty: number, unitScale: number): number {
  if (unitScale <= 1) return baseQty;
  return baseQty / unitScale;
}

export function pesosInputToCents(raw: string): number | null {
  const normalized = raw.trim().replace(",", ".");
  if (!normalized) return null;
  const val = Number.parseFloat(normalized);
  if (!Number.isFinite(val) || val < 0) return null;
  return Math.round(val * 100);
}

export function centsToPesosInput(cents: number): string {
  return (cents / 100).toFixed(2);
}

export function generateInternalBarcode(): string {
  const randomPart =
    typeof crypto !== "undefined" && typeof crypto.randomUUID === "function"
      ? crypto.randomUUID().replace(/-/g, "").slice(-10).toUpperCase()
      : Math.floor(1000000000 + Math.random() * 9000000000).toString();
  return `INT-${randomPart}`;
}

export function normalizeBarcodeClient(raw: string): string {
  const trimmed = raw.trim();
  if (!trimmed) return "";
  if (/^\d+$/.test(trimmed)) {
    const stripped = trimmed.replace(/^0+/, "");
    return stripped === "" ? "0" : stripped;
  }
  return trimmed;
}

export function computePurchaseLineTotalCents(
  quantityOrPackCount: number,
  packCostCents: number,
  unitScale: number,
): number {
  if (quantityOrPackCount <= 0 || packCostCents < 0) return 0;
  if (unitScale <= 1) {
    return Math.round(quantityOrPackCount * packCostCents);
  }
  return Math.round((quantityOrPackCount * packCostCents) / unitScale);
}

export function computeUnitCostMcents(
  lineTotalCents: number,
  quantityBase: number,
): number {
  if (quantityBase <= 0 || lineTotalCents <= 0) return 0;
  return Math.round((lineTotalCents * 1000) / quantityBase);
}

export function unitCostMcentsToSaleUnitCents(
  unitCostMcents: number,
  unitScale: number,
  unitsPerPack = 1,
): number {
  const scale = Math.max(1, unitScale);
  const pack = Math.max(1, unitsPerPack);
  return Math.round((unitCostMcents * scale * pack) / 1000);
}

export function formatMoneyCents(cents: number): string {
  const neg = cents < 0 ? "-" : "";
  const abs = Math.abs(Math.round(cents));
  const whole = Math.floor(abs / 100);
  const dec = String(abs % 100).padStart(2, "0");
  const wholeFormatted = whole.toLocaleString("es-AR");
  return `${neg}$${wholeFormatted},${dec}`;
}

export interface StockPackPresentationHint {
  name: string;
  unitsPerPack: number;
  isBase?: boolean;
}

export function formatStockWithPacks(
  stockBase: number,
  unitScale: number,
  unitSymbol: string,
  presentations: StockPackPresentationHint[] = [],
): string {
  if (unitScale > 1) {
    const displayQty = fromBaseQuantity(stockBase, unitScale);
    const formatted = displayQty.toLocaleString("es-AR", {
      maximumFractionDigits: 3,
    });
    return `${formatted} ${unitSymbol}`;
  }

  const baseText = `${stockBase} ${unitSymbol}`;
  if (stockBase <= 0) return baseText;

  const packCandidates = presentations
    .filter((p) => p.unitsPerPack > 1 && stockBase >= p.unitsPerPack)
    .sort((a, b) => b.unitsPerPack - a.unitsPerPack);

  const chosen = packCandidates[0];
  if (!chosen) return baseText;

  const packs = Math.floor(stockBase / chosen.unitsPerPack);
  const loose = stockBase % chosen.unitsPerPack;
  if (packs <= 0) return baseText;

  const packPart = `${packs} × ${chosen.name}`;
  return loose > 0
    ? `${baseText} (${packPart} y ${loose} sueltas)`
    : `${baseText} (${packPart})`;
}
