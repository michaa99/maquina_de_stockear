import { describe, expect, it } from "vitest";
import { ALLOW_PRODUCTS_WITHOUT_BARCODE } from "../constants";
import { evaluateCostAlert } from "./costAlert";

describe("costAlert and barcode feature flag", () => {
  it("triggers alert at +12% and converts to selected box presentation", () => {
    // Prev unit = $100.00 (10_000_000 mcents). New box x12 = $1.344,00 -> $112.00/u (+12%)
    const res = evaluateCostAlert({
      prevUnitCostMcents: 10_000_000,
      newUnitCostMcents: 11_200_000,
      fromSystemSupplier: false,
      thresholdPct: 5,
      unitScale: 1,
      unitsPerPack: 12,
    });
    expect(res).not.toBeNull();
    expect(res?.roundedPct).toBe(12);
    expect(res?.prevDisplayCents).toBe(120000);
    expect(res?.newDisplayCents).toBe(134400);
    expect(res?.message).toContain("+12%");
    expect(res?.message).toContain("¿Revisar el precio de venta?");
  });

  it("does not trigger below threshold (+2%) and triggers at exact threshold (+5%)", () => {
    expect(
      evaluateCostAlert({
        prevUnitCostMcents: 10_000_000,
        newUnitCostMcents: 10_200_000,
        fromSystemSupplier: false,
        thresholdPct: 5,
        unitScale: 1,
        unitsPerPack: 1,
      }),
    ).toBeNull();

    const exact = evaluateCostAlert({
      prevUnitCostMcents: 10_000_000,
      newUnitCostMcents: 10_500_000,
      fromSystemSupplier: false,
      thresholdPct: 5,
      unitScale: 1,
      unitsPerPack: 1,
    });
    expect(exact?.roundedPct).toBe(5);
  });

  it("does not trigger when previous cost came from system supplier (Stock inicial)", () => {
    expect(
      evaluateCostAlert({
        prevUnitCostMcents: 10_000_000,
        newUnitCostMcents: 15_000_000,
        fromSystemSupplier: true,
        thresholdPct: 5,
        unitScale: 1,
        unitsPerPack: 1,
      }),
    ).toBeNull();
  });

  it("keeps ALLOW_PRODUCTS_WITHOUT_BARCODE disabled by default", () => {
    expect(ALLOW_PRODUCTS_WITHOUT_BARCODE).toBe(false);
  });
});
