import type { ProductPresentationListDto } from "../api/productsApi";

export const MAX_SALE_PRICE_CENTS = 10_000_000_000;

/**
 * Parses a price string like "1500", "1500,50", or "1500.50" (optionally with "$")
 * into integer cents, enforcing 0 <= cents < 10_000_000_000 ($100.000.000).
 */
export function parsePriceInputToCents(raw: string): number | null {
  let cleaned = raw.trim().replace(/\$/g, "").replace(/\s+/g, "");
  if (!cleaned) return null;
  if (cleaned.startsWith("-")) return null;

  const hasComma = cleaned.includes(",");
  const hasDot = cleaned.includes(".");
  if (hasComma && hasDot) {
    // Support Argentine thousand separators "1.500,50"
    if (cleaned.lastIndexOf(",") > cleaned.lastIndexOf(".")) {
      cleaned = cleaned.replace(/\./g, "").replace(",", ".");
    } else {
      cleaned = cleaned.replace(/,/g, "");
    }
  } else if (hasComma) {
    cleaned = cleaned.replace(",", ".");
  }

  if (!/^\d+(\.\d{1,2})?$/.test(cleaned)) {
    return null;
  }

  const parsed = Number.parseFloat(cleaned);
  if (!Number.isFinite(parsed) || parsed < 0) return null;
  const cents = Math.round(parsed * 100);
  if (!Number.isSafeInteger(cents) || cents < 0 || cents >= MAX_SALE_PRICE_CENTS) {
    return null;
  }
  return cents;
}

/**
 * Formats stock in base units and appends the box/loose breakdown when applicable,
 * e.g. "38 un · 3 cajas y 2 sueltas".
 */
export function formatStockWithBoxEquivalent(
  stockBase: number,
  unitScale: number,
  unitSymbol: string,
  presentations: Pick<ProductPresentationListDto, "unitsPerPack" | "isBase">[],
): { main: string; boxNote: string | null } {
  if (unitScale > 1) {
    const val = (stockBase / unitScale).toLocaleString("es-AR", {
      minimumFractionDigits: stockBase % unitScale === 0 ? 0 : 2,
      maximumFractionDigits: 3,
    });
    return { main: `${val} ${unitSymbol}`, boxNote: null };
  }

  const main = `${stockBase.toLocaleString("es-AR")} ${unitSymbol}`;
  if (stockBase <= 0) {
    return { main, boxNote: null };
  }

  const boxPres = presentations
    .filter((p) => !p.isBase && p.unitsPerPack > 1)
    .sort((a, b) => a.unitsPerPack - b.unitsPerPack)[0];

  if (!boxPres) {
    return { main, boxNote: null };
  }

  const boxes = Math.floor(stockBase / boxPres.unitsPerPack);
  const loose = stockBase % boxPres.unitsPerPack;
  if (boxes === 0) {
    return { main, boxNote: null };
  }

  const boxLabel = boxes === 1 ? "1 caja" : `${boxes} cajas`;
  const looseLabel =
    loose === 0
      ? null
      : loose === 1
        ? "1 suelta"
        : `${loose} sueltas`;

  return {
    main,
    boxNote: looseLabel ? `${boxLabel} y ${looseLabel}` : boxLabel,
  };
}
