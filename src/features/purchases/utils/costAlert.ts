import {
  formatMoneyCents,
  unitCostMcentsToSaleUnitCents,
} from "./expiryDate";

export interface CostAlertInput {
  prevUnitCostMcents: number | null;
  newUnitCostMcents: number | null;
  fromSystemSupplier: boolean;
  thresholdPct: number;
  unitScale: number;
  unitsPerPack: number;
}

export interface CostAlertResult {
  prevDisplayCents: number;
  newDisplayCents: number;
  roundedPct: number;
  message: string;
}

export function evaluateCostAlert(
  input: CostAlertInput,
): CostAlertResult | null {
  if (input.fromSystemSupplier) return null;
  if (
    input.prevUnitCostMcents === null ||
    input.prevUnitCostMcents <= 0 ||
    input.newUnitCostMcents === null ||
    input.newUnitCostMcents <= input.prevUnitCostMcents
  ) {
    return null;
  }

  const pct =
    ((input.newUnitCostMcents - input.prevUnitCostMcents) * 100) /
    input.prevUnitCostMcents;

  if (pct + 1e-9 < input.thresholdPct) {
    return null;
  }

  const roundedPct = Math.max(1, Math.round(pct));
  const prevDisplayCents = unitCostMcentsToSaleUnitCents(
    input.prevUnitCostMcents,
    input.unitScale,
    input.unitsPerPack,
  );
  const newDisplayCents = unitCostMcentsToSaleUnitCents(
    input.newUnitCostMcents,
    input.unitScale,
    input.unitsPerPack,
  );

  return {
    prevDisplayCents,
    newDisplayCents,
    roundedPct,
    message: `Antes ${formatMoneyCents(prevDisplayCents)}, ahora ${formatMoneyCents(newDisplayCents)} (+${roundedPct}%). ¿Revisar el precio de venta?`,
  };
}
