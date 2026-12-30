import { describe, expect, it } from "vitest";
import {
  defaultBoxPresentationName,
  evaluateBoxPricing,
  isAutoBoxPresentationName,
  shouldSearchExistingProducts,
} from "./boxPricing";

describe("boxPricing helpers", () => {
  it("formats reference comparison and avoids BOX_PRICIER when box is cheaper per unit", () => {
    const res = evaluateBoxPricing({
      unitsPerPack: 10,
      unitPriceCents: 500,
      boxPriceCents: 3000,
    });
    expect(res).not.toBeNull();
    expect(res?.referenceText).toBe(
      "10 sueltas a $5 = $50. La caja a $30 sale $3 por unidad (−40% respecto de la suelta)",
    );
    expect(res?.isBoxPricier).toBe(false);
    expect(res?.warningCode).toBeNull();
  });

  it("flags BOX_PRICIER when box costs more per unit than loose units", () => {
    const res = evaluateBoxPricing({
      unitsPerPack: 10,
      unitPriceCents: 500,
      boxPriceCents: 6000,
    });
    expect(res).not.toBeNull();
    expect(res?.isBoxPricier).toBe(true);
    expect(res?.warningCode).toBe("BOX_PRICIER");
    expect(res?.referenceText).toContain("+20%");
  });

  it("handles equal total, fractional cents and $0 unit price cleanly", () => {
    const equal = evaluateBoxPricing({
      unitsPerPack: 12,
      unitPriceCents: 10000,
      boxPriceCents: 120000,
    });
    expect(equal?.isBoxPricier).toBe(false);
    expect(equal?.pctLabel).toBe("0%");

    const frac = evaluateBoxPricing({
      unitsPerPack: 12,
      unitPriceCents: 10000,
      boxPriceCents: 100000,
    });
    expect(frac?.perUnitInBoxCents).toBe(8333);
    expect(frac?.referenceText).toContain("$83,33 por unidad");

    const zeroUnit = evaluateBoxPricing({
      unitsPerPack: 6,
      unitPriceCents: 0,
      boxPriceCents: 1000,
    });
    expect(zeroUnit?.isBoxPricier).toBe(true);
    expect(zeroUnit?.warningCode).toBe("BOX_PRICIER");
    expect(zeroUnit?.pctLabel).toBeNull();
  });

  it("requires at least 2 characters before searching existing products", () => {
    expect(shouldSearchExistingProducts("")).toBe(false);
    expect(shouldSearchExistingProducts("   ")).toBe(false);
    expect(shouldSearchExistingProducts("a")).toBe(false);
    expect(shouldSearchExistingProducts("ab")).toBe(true);
    expect(shouldSearchExistingProducts("77")).toBe(true);
  });

  it("generates and detects default 'Caja x N' names without clobbering custom names", () => {
    expect(defaultBoxPresentationName("24")).toBe("Caja x 24");
    expect(defaultBoxPresentationName("")).toBe("Caja x 12");
    expect(isAutoBoxPresentationName("Caja x12")).toBe(true);
    expect(isAutoBoxPresentationName("Caja x 24")).toBe(true);
    expect(isAutoBoxPresentationName("Pack promocional")).toBe(false);
  });
});
