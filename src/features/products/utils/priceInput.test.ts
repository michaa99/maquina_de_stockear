import { describe, expect, it } from "vitest";
import {
  formatStockWithBoxEquivalent,
  parsePriceInputToCents,
} from "./priceInput";

describe("parsePriceInputToCents", () => {
  it("parses whole numbers, commas, and dots into cents", () => {
    expect(parsePriceInputToCents("1500")).toBe(150_000);
    expect(parsePriceInputToCents("1500,50")).toBe(150_050);
    expect(parsePriceInputToCents("1500.50")).toBe(150_050);
    expect(parsePriceInputToCents("1.500,25")).toBe(150_025);
    expect(parsePriceInputToCents("0")).toBe(0);
  });

  it("rejects negatives, malformed strings, and values >= 100.000.000 pesos", () => {
    expect(parsePriceInputToCents("")).toBeNull();
    expect(parsePriceInputToCents("-10")).toBeNull();
    expect(parsePriceInputToCents("12,345")).toBeNull();
    expect(parsePriceInputToCents("100000000")).toBeNull();
    expect(parsePriceInputToCents("99999999.99")).toBe(9_999_999_999);
  });
});

describe("formatStockWithBoxEquivalent", () => {
  it("formats units with boxes and loose remainder", () => {
    const res = formatStockWithBoxEquivalent(38, 1, "un", [
      { unitsPerPack: 1, isBase: true },
      { unitsPerPack: 12, isBase: false },
    ]);
    expect(res).toEqual({ main: "38 un", boxNote: "3 cajas y 2 sueltas" });

    const exact = formatStockWithBoxEquivalent(12, 1, "un", [
      { unitsPerPack: 1, isBase: true },
      { unitsPerPack: 12, isBase: false },
    ]);
    expect(exact).toEqual({ main: "12 un", boxNote: "1 caja" });
  });

  it("formats fractional kg without box breakdown", () => {
    const kg = formatStockWithBoxEquivalent(2500, 1000, "kg", [
      { unitsPerPack: 1, isBase: true },
    ]);
    expect(kg.boxNote).toBeNull();
    expect(kg.main).toContain("kg");
  });
});
