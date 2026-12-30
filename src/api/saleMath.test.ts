import { describe, expect, it } from "vitest";
import {
  computeProportionalRefundCents,
  computeSaleLineTotalCents,
} from "./tauri";

describe("saleMath", () => {
  it("computes exact sale line totals for unit, box, and weight items", () => {
    // 3 loose units at $1.000 each
    expect(computeSaleLineTotalCents(3, 3, 100_000, 1)).toBe(300_000);
    // 2 boxes x 12 (24 base units) at $10.000 per box
    expect(computeSaleLineTotalCents(2, 24, 1_000_000, 1)).toBe(2_000_000);
    // 1.5 kg (1500 g) at $9.800/kg
    expect(computeSaleLineTotalCents(1, 1500, 980_000, 1000)).toBe(1_470_000);
  });

  it("computes proportional refund for partial returns from boxes and weight items", () => {
    // Returning 2 units out of a unit sale at $1.000
    expect(computeProportionalRefundCents(2, 100_000, 1, 1)).toBe(200_000);
    // Returning 3 loose units out of a box x 12 sold at $10.000
    expect(computeProportionalRefundCents(3, 1_000_000, 12, 1)).toBe(250_000);
    // Returning 1 full box (12 units) at $10.000
    expect(computeProportionalRefundCents(12, 1_000_000, 12, 1)).toBe(1_000_000);
    // Returning 250 g of a product sold at $8.000/kg
    expect(computeProportionalRefundCents(250, 800_000, 1, 1000)).toBe(200_000);
  });
});
