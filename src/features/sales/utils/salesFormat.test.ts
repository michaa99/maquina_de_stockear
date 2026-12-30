import { describe, expect, it } from "vitest";
import {
  RETURN_DESTINATION_LABELS,
  RETURN_REASON_LABELS,
  formatMarginPct,
  getDatePresetRange,
  shortSaleId,
} from "./salesFormat";

describe("salesFormat", () => {
  it("computes local date preset ranges across month and year boundaries", () => {
    const ref = new Date(2026, 0, 3); // 2026-01-03 local
    expect(getDatePresetRange("TODAY", ref)).toEqual({
      dateFrom: "2026-01-03",
      dateTo: "2026-01-03",
    });
    expect(getDatePresetRange("YESTERDAY", ref)).toEqual({
      dateFrom: "2026-01-02",
      dateTo: "2026-01-02",
    });
    expect(getDatePresetRange("LAST_7_DAYS", ref)).toEqual({
      dateFrom: "2025-12-28",
      dateTo: "2026-01-03",
    });
    expect(getDatePresetRange("THIS_MONTH", ref)).toEqual({
      dateFrom: "2026-01-01",
      dateTo: "2026-01-03",
    });
    expect(getDatePresetRange("ALL", ref)).toEqual({
      dateFrom: "",
      dateTo: "",
    });
  });

  it("formats short sale ids and margin percentages", () => {
    expect(shortSaleId("0192f3a0-1234-7000-8000-abcdef123456")).toBe(
      "EF123456",
    );
    expect(shortSaleId("sale-1")).toBe("SALE1");
    expect(formatMarginPct(34.5)).toBe("34,5%");
    expect(formatMarginPct(-2.0)).toBe("-2,0%");
  });

  it("exposes Spanish labels for return reasons and destinations", () => {
    expect(RETURN_REASON_LABELS.EXCHANGE).toBe("Cambio");
    expect(RETURN_REASON_LABELS.DAMAGED).toBe("Dañado / Roto");
    expect(RETURN_DESTINATION_LABELS.RESTOCK).toBe("Reingresado al stock");
    expect(RETURN_DESTINATION_LABELS.DISCARD).toBe("Descartado");
  });
});
