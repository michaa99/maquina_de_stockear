import { describe, expect, it } from "vitest";
import {
  formatSignedCents,
  getFinanceDatePresetRange,
  shortLocalDateLabel,
} from "./financeFormat";

describe("financeFormat", () => {
  it("computes date presets including previous month across year boundary", () => {
    const ref = new Date(2026, 0, 15); // 2026-01-15
    expect(getFinanceDatePresetRange("TODAY", ref)).toEqual({
      dateFrom: "2026-01-15",
      dateTo: "2026-01-15",
    });
    expect(getFinanceDatePresetRange("LAST_7_DAYS", ref)).toEqual({
      dateFrom: "2026-01-09",
      dateTo: "2026-01-15",
    });
    expect(getFinanceDatePresetRange("LAST_30_DAYS", ref)).toEqual({
      dateFrom: "2025-12-17",
      dateTo: "2026-01-15",
    });
    expect(getFinanceDatePresetRange("THIS_MONTH", ref)).toEqual({
      dateFrom: "2026-01-01",
      dateTo: "2026-01-15",
    });
    expect(getFinanceDatePresetRange("PREV_MONTH", ref)).toEqual({
      dateFrom: "2025-12-01",
      dateTo: "2025-12-31",
    });
    expect(getFinanceDatePresetRange("ALL", ref)).toEqual({
      dateFrom: "",
      dateTo: "",
    });
  });

  it("formats signed cents and short date labels", () => {
    expect(formatSignedCents(1500).startsWith("+")).toBe(true);
    expect(formatSignedCents(-1500).startsWith("-")).toBe(true);
    expect(formatSignedCents(0).startsWith("+")).toBe(false);
    expect(shortLocalDateLabel("2026-12-30")).toBe("30/12");
  });
});
