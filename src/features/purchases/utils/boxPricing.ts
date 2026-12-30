export const MIN_PRODUCT_SEARCH_CHARS = 2;

export function shouldSearchExistingProducts(query: string): boolean {
  return query.trim().length >= MIN_PRODUCT_SEARCH_CHARS;
}

export function defaultBoxPresentationName(
  unitsInput: string | number,
): string {
  const parsed =
    typeof unitsInput === "number"
      ? unitsInput
      : Number.parseInt(String(unitsInput).trim(), 10);
  if (Number.isInteger(parsed) && parsed >= 2) {
    return `Caja x ${parsed}`;
  }
  return "Caja x 12";
}

export function isAutoBoxPresentationName(name: string): boolean {
  const trimmed = name.trim();
  return trimmed === "" || /^caja\s*x\s*\d*$/i.test(trimmed);
}

export function formatCompactPesos(cents: number): string {
  const pesos = cents / 100;
  const isWhole = cents % 100 === 0;
  const formatted = new Intl.NumberFormat("es-AR", {
    minimumFractionDigits: isWhole ? 0 : 2,
    maximumFractionDigits: isWhole ? 0 : 2,
  }).format(pesos);
  return `$${formatted}`;
}

export interface BoxPricingComparison {
  unitsPerPack: number;
  unitPriceCents: number;
  boxPriceCents: number;
  looseTotalCents: number;
  perUnitInBoxCents: number;
  diffPct: number | null;
  pctLabel: string | null;
  isBoxPricier: boolean;
  warningCode: "BOX_PRICIER" | null;
  referenceText: string;
}

export function evaluateBoxPricing(params: {
  unitsPerPack: number;
  unitPriceCents: number | null;
  boxPriceCents: number | null;
}): BoxPricingComparison | null {
  const { unitsPerPack, unitPriceCents, boxPriceCents } = params;
  if (
    !Number.isInteger(unitsPerPack) ||
    unitsPerPack < 2 ||
    unitPriceCents === null ||
    unitPriceCents < 0 ||
    boxPriceCents === null ||
    boxPriceCents < 0
  ) {
    return null;
  }

  const looseTotalCents = unitsPerPack * unitPriceCents;
  const perUnitInBoxCents = Math.round(boxPriceCents / unitsPerPack);
  const isBoxPricier = boxPriceCents > looseTotalCents;
  const warningCode: "BOX_PRICIER" | null = isBoxPricier ? "BOX_PRICIER" : null;

  let diffPct: number | null = null;
  let pctLabel: string | null = null;
  if (looseTotalCents > 0) {
    diffPct = Math.round(
      ((boxPriceCents - looseTotalCents) / looseTotalCents) * 100,
    );
    if (diffPct < 0) {
      pctLabel = `−${Math.abs(diffPct)}%`;
    } else if (diffPct > 0) {
      pctLabel = `+${diffPct}%`;
    } else {
      pctLabel = "0%";
    }
  }

  const baseText = `${unitsPerPack} sueltas a ${formatCompactPesos(unitPriceCents)} = ${formatCompactPesos(looseTotalCents)}. La caja a ${formatCompactPesos(boxPriceCents)} sale ${formatCompactPesos(perUnitInBoxCents)} por unidad`;
  const referenceText = pctLabel
    ? `${baseText} (${pctLabel} respecto de la suelta)`
    : baseText;

  return {
    unitsPerPack,
    unitPriceCents,
    boxPriceCents,
    looseTotalCents,
    perUnitInBoxCents,
    diffPct,
    pctLabel,
    isBoxPricier,
    warningCode,
    referenceText,
  };
}
