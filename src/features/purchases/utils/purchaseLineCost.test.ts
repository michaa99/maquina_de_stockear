import { describe, expect, it } from "vitest";
import {
  bpsToPercentInput,
  computePurchaseLineCost,
  formatBpsPercent,
  netInputForTargetFinalCents,
  percentInputToBps,
} from "./purchaseLineCost";

describe("purchaseLineCost", () => {
  it("parses and formats percentage bps", () => {
    expect(percentInputToBps("")).toBe(0);
    expect(percentInputToBps("10")).toBe(1000);
    expect(percentInputToBps("14")).toBe(1400);
    expect(percentInputToBps("12,5")).toBe(1250);
    expect(percentInputToBps("12.5")).toBe(1250);
    expect(percentInputToBps("100")).toBe(10000);
    expect(percentInputToBps("-1")).toBeNull();
    expect(percentInputToBps("101")).toBeNull();
    expect(percentInputToBps("abc")).toBeNull();

    expect(bpsToPercentInput(0)).toBe("");
    expect(bpsToPercentInput(1000)).toBe("10");
    expect(bpsToPercentInput(1050)).toBe("10.5");
    expect(bpsToPercentInput(1250)).toBe("12.5");

    expect(formatBpsPercent(1000)).toBe("10%");
    expect(formatBpsPercent(1050)).toBe("10,5%");
    expect(formatBpsPercent(2100)).toBe("21%");
  });

  it("matches Rust math for real invoice examples", () => {
    // Baggio: 2 x Caja x 8, SUBTOTAL = $41.416,03 exact
    const baggio = computePurchaseLineCost({
      packCount: 2,
      unitsPerPack: 8,
      unitScale: 1,
      costInputMode: "SUBTOTAL",
      costInputCents: 4_141_603,
      discountBps: 0,
      ivaBps: 0,
    });
    expect(baggio.grossLineCents).toBe(4_141_603);
    expect(baggio.lineTotalCents).toBe(4_141_603);
    expect(baggio.unitCostMcents).toBe(258_850_188);
    expect(baggio.effectivePackCostCents).toBe(2_070_802);

    // Garrapiñadas: 20 un, PACK = $599,70, DESC 10%
    const garra = computePurchaseLineCost({
      packCount: 20,
      unitsPerPack: 1,
      unitScale: 1,
      costInputMode: "PACK",
      costInputCents: 59_970,
      discountBps: 1000,
      ivaBps: 0,
    });
    expect(garra.grossLineCents).toBe(1_199_400);
    expect(garra.discountCents).toBe(119_940);
    expect(garra.netAfterDiscountCents).toBe(1_079_460);
    expect(garra.ivaCents).toBe(0);
    expect(garra.lineTotalCents).toBe(1_079_460);

    // Pan Dulce Veneziana: 2 x Caja x 6, UNIT = $2.616,47, DESC 14%
    const veneziana = computePurchaseLineCost({
      packCount: 2,
      unitsPerPack: 6,
      unitScale: 1,
      costInputMode: "UNIT",
      costInputCents: 261_647,
      discountBps: 1400,
      ivaBps: 0,
    });
    expect(veneziana.grossLineCents).toBe(3_139_764);
    expect(veneziana.lineTotalCents).toBe(2_700_197);

    // Fetas Cheddar: 1 x Caja x 18, UNIT = $1.857,65, IVA +21%
    const cheddar = computePurchaseLineCost({
      packCount: 1,
      unitsPerPack: 18,
      unitScale: 1,
      costInputMode: "UNIT",
      costInputCents: 185_765,
      discountBps: 0,
      ivaBps: 2100,
    });
    expect(cheddar.grossLineCents).toBe(3_343_770);
    expect(cheddar.ivaCents).toBe(702_192);
    expect(cheddar.lineTotalCents).toBe(4_045_962);

    // Pesable: 14.6 kg (14600 g, scale 1000), PACK = $10.479,75/kg, DESC 10%, IVA +10.5%
    const dambo = computePurchaseLineCost({
      packCount: 14_600,
      unitsPerPack: 1,
      unitScale: 1000,
      costInputMode: "PACK",
      costInputCents: 1_047_975,
      discountBps: 1000,
      ivaBps: 1050,
    });
    expect(dambo.grossLineCents).toBe(15_300_435);
    expect(dambo.netAfterDiscountCents).toBe(13_770_392);
    expect(dambo.ivaCents).toBe(1_445_891);
    expect(dambo.lineTotalCents).toBe(15_216_283);
  });

  it("recovers net input cost to avoid double-applying IVA", () => {
    expect(netInputForTargetFinalCents(121_000, 0)).toBe(121_000);
    expect(netInputForTargetFinalCents(121_000, 2100)).toBe(100_000);
    expect(netInputForTargetFinalCents(110_500, 1050)).toBe(100_000);
  });
});
