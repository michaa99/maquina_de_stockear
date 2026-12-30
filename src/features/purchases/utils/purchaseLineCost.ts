import {
  computePurchaseLineTotalCents,
  computeUnitCostMcents,
  unitCostMcentsToSaleUnitCents,
} from "./expiryDate";

export type CostInputMode = "PACK" | "UNIT" | "SUBTOTAL";
export type IvaBps = 0 | 1050 | 2100;

export const IVA_OPTIONS: ReadonlyArray<{
  value: IvaBps;
  shortLabel: string;
  headerLabel: string;
}> = [
  { value: 0, shortLabel: "Incluido", headerLabel: "IVA incluido" },
  { value: 2100, shortLabel: "+21%", headerLabel: "Factura A (+21%)" },
  { value: 1050, shortLabel: "+10,5%", headerLabel: "Factura A (+10,5%)" },
];

export interface PurchaseLineCostBreakdown {
  grossLineCents: number;
  discountCents: number;
  netAfterDiscountCents: number;
  ivaCents: number;
  lineTotalCents: number;
  effectivePackCostCents: number;
  unitCostMcents: number;
}

/**
 * Parses a percentage input string (e.g. "10", "14", "12,5") into basis points (`0..=10000`).
 * Returns `0` for empty strings and `null` for invalid or out-of-range inputs.
 */
export function percentInputToBps(raw: string): number | null {
  const normalized = raw.trim().replace(",", ".");
  if (!normalized) return 0;
  const val = Number.parseFloat(normalized);
  if (!Number.isFinite(val) || val < 0 || val > 100) return null;
  return Math.round(val * 100);
}

/**
 * Formats basis points for an `<input>` value (`0` -> `""`, `1000` -> `"10"`, `1050` -> `"10.5"`).
 */
export function bpsToPercentInput(bps: number): string {
  if (!Number.isFinite(bps) || bps <= 0) return "";
  const pct = bps / 100;
  return Number.isInteger(pct) ? String(pct) : String(pct);
}

/**
 * Formats basis points for compact display (`1000` -> `"10%"`, `1050` -> `"10,5%"`, `2100` -> `"21%"`).
 */
export function formatBpsPercent(bps: number): string {
  const pct = bps / 100;
  const formatted = new Intl.NumberFormat("es-AR", {
    minimumFractionDigits: 0,
    maximumFractionDigits: 2,
  }).format(pct);
  return `${formatted}%`;
}

/**
 * Converts a final IVA-included cost back to a net input cost for a given IVA rate,
 * avoiding double-applying IVA when prefilling an existing product's last cost.
 */
export function netInputForTargetFinalCents(
  finalCents: number,
  ivaBps: IvaBps,
): number {
  if (ivaBps <= 0 || finalCents <= 0) return Math.max(0, Math.round(finalCents));
  return Math.round((finalCents * 10000) / (10000 + ivaBps));
}

function roundDivHalfUp(numerator: bigint, denominator: bigint): bigint {
  return (numerator + denominator / 2n) / denominator;
}

/**
 * Computes exact purchase line totals, discount, IVA, effective pack cost, and unit cost
 * in millicents using BigInt arithmetic with half-up rounding, matching Rust 1:1.
 */
export function computePurchaseLineCost(params: {
  packCount: number;
  unitsPerPack: number;
  unitScale: number;
  costInputMode: CostInputMode;
  costInputCents: number;
  discountBps: number;
  ivaBps: IvaBps | number;
}): PurchaseLineCostBreakdown {
  const scale = Math.max(1, Math.round(params.unitScale));
  const safePackCount = Math.max(1, Math.round(params.packCount));
  const upp = scale > 1 ? 1 : Math.max(1, Math.round(params.unitsPerPack));
  const quantityBase = scale > 1 ? safePackCount : safePackCount * upp;
  const safeCostInput = Math.max(0, Math.round(params.costInputCents));

  let grossLineCents: bigint;
  if (params.costInputMode === "SUBTOTAL") {
    grossLineCents = BigInt(safeCostInput);
  } else if (params.costInputMode === "UNIT" && scale <= 1) {
    grossLineCents = BigInt(quantityBase) * BigInt(safeCostInput);
  } else {
    grossLineCents = BigInt(
      computePurchaseLineTotalCents(safePackCount, safeCostInput, scale),
    );
  }

  const disc = BigInt(Math.min(10000, Math.max(0, Math.round(params.discountBps))));
  const netAfterDiscount = roundDivHalfUp(
    grossLineCents * (10000n - disc),
    10000n,
  );
  const discountCents = grossLineCents - netAfterDiscount;

  const iva = BigInt(Math.max(0, Math.round(params.ivaBps)));
  const lineTotal = roundDivHalfUp(netAfterDiscount * (10000n + iva), 10000n);
  const ivaCents = lineTotal - netAfterDiscount;

  const lineTotalNum = Number(lineTotal);
  const unitCostMcents = computeUnitCostMcents(lineTotalNum, quantityBase);
  const effectivePackCostCents =
    scale > 1
      ? unitCostMcentsToSaleUnitCents(unitCostMcents, scale, 1)
      : Number(roundDivHalfUp(lineTotal, BigInt(safePackCount)));

  return {
    grossLineCents: Number(grossLineCents),
    discountCents: Number(discountCents),
    netAfterDiscountCents: Number(netAfterDiscount),
    ivaCents: Number(ivaCents),
    lineTotalCents: lineTotalNum,
    effectivePackCostCents,
    unitCostMcents,
  };
}
