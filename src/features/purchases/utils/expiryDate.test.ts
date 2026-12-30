import { describe, expect, it } from "vitest";
import {
  computePurchaseLineTotalCents,
  computeUnitCostMcents,
  formatExpiryDateInput,
  formatMoneyCents,
  formatStockWithPacks,
  fromBaseQuantity,
  getTodayLocalIso,
  isoDateToDisplay,
  parseFastExpiryDate,
  pesosInputToCents,
  toBaseQuantity,
  unitCostMcentsToSaleUnitCents,
  validateExpiryFieldOnBlur,
  validateExpiryFieldOnBlurWithCode,
} from "./expiryDate";

describe("parseFastExpiryDate", () => {
  it("parses ddmmaa into ISO YYYY-MM-DD", () => {
    expect(parseFastExpiryDate("150327")).toEqual({
      ok: true,
      isoDate: "2027-03-15",
    });
  });

  it("parses ddmmaaaa and dd/mm/aaaa into ISO YYYY-MM-DD", () => {
    expect(parseFastExpiryDate("05122028")).toEqual({
      ok: true,
      isoDate: "2028-12-05",
    });
    expect(parseFastExpiryDate("09/08/2027")).toEqual({
      ok: true,
      isoDate: "2027-08-09",
    });
    expect(parseFastExpiryDate("2028-02-29")).toEqual({
      ok: true,
      isoDate: "2028-02-29",
    });
  });

  it("rejects impossible calendar dates including non-leap Feb 29", () => {
    expect(parseFastExpiryDate("290227").ok).toBe(false);
    expect(parseFastExpiryDate("31/04/2027").ok).toBe(false);
    expect(parseFastExpiryDate("abc").ok).toBe(false);
  });

  it("enforces expiry dates strictly after today when mustBeAfterToday is enabled", () => {
    const opts = { mustBeAfterToday: true, todayIso: "2026-12-06" };

    expect(parseFastExpiryDate("05/12/2026", opts)).toEqual({
      ok: false,
      error: "La fecha de vencimiento debe ser posterior a hoy.",
      reason: "not_future",
      code: "EXPIRY_IN_PAST",
    });
    expect(parseFastExpiryDate("06/12/2026", opts)).toEqual({
      ok: false,
      error: "La fecha de vencimiento debe ser posterior a hoy.",
      reason: "not_future",
      code: "EXPIRY_IN_PAST",
    });
    expect(parseFastExpiryDate("061226", opts)).toEqual({
      ok: false,
      error: "La fecha de vencimiento debe ser posterior a hoy.",
      reason: "not_future",
      code: "EXPIRY_IN_PAST",
    });
    expect(parseFastExpiryDate("2026-12-06", opts)).toEqual({
      ok: false,
      error: "La fecha de vencimiento debe ser posterior a hoy.",
      reason: "not_future",
      code: "EXPIRY_IN_PAST",
    });

    expect(parseFastExpiryDate("07/12/2026", opts)).toEqual({
      ok: true,
      isoDate: "2026-12-07",
    });
    expect(parseFastExpiryDate("071226", opts)).toEqual({
      ok: true,
      isoDate: "2026-12-07",
    });
  });

  it("returns local YYYY-MM-DD from getTodayLocalIso without UTC shift", () => {
    expect(getTodayLocalIso(new Date(2026, 11, 6, 23, 55, 0))).toBe(
      "2026-12-06",
    );
  });

  it("auto-inserts slashes while typing and supports backspace cleanly", () => {
    // Forward typing: "" -> "0" -> "01/" -> "01/1" -> "01/12/" -> "01/12/2" -> "01/12/2027"
    let val = "";
    val = formatExpiryDateInput("0", val);
    expect(val).toBe("0");
    val = formatExpiryDateInput("01", val);
    expect(val).toBe("01/");
    val = formatExpiryDateInput("01/1", val);
    expect(val).toBe("01/1");
    val = formatExpiryDateInput("01/12", val);
    expect(val).toBe("01/12/");
    val = formatExpiryDateInput("01/12/2", val);
    expect(val).toBe("01/12/2");
    val = formatExpiryDateInput("01/12/20", val);
    expect(val).toBe("01/12/20");
    val = formatExpiryDateInput("01/12/202", val);
    expect(val).toBe("01/12/202");
    val = formatExpiryDateInput("01/12/2027", val);
    expect(val).toBe("01/12/2027");

    // Backspace progression without getting trapped on slashes
    val = formatExpiryDateInput("01/12/202", "01/12/2027");
    expect(val).toBe("01/12/202");
    val = formatExpiryDateInput("01/12/20", val);
    expect(val).toBe("01/12/20");
    val = formatExpiryDateInput("01/12/2", val);
    expect(val).toBe("01/12/2");
    val = formatExpiryDateInput("01/12/", val);
    expect(val).toBe("01/12");
    val = formatExpiryDateInput("01/1", val);
    expect(val).toBe("01/1");
    val = formatExpiryDateInput("01/", val);
    expect(val).toBe("01");
    val = formatExpiryDateInput("0", val);
    expect(val).toBe("0");
    val = formatExpiryDateInput("", val);
    expect(val).toBe("");

    // Deleting directly from trailing slash positions
    expect(formatExpiryDateInput("01", "01/")).toBe("01");
    expect(formatExpiryDateInput("0", "01")).toBe("0");
    expect(formatExpiryDateInput("01/12", "01/12/")).toBe("01/12");

    // Manual slash right after auto-slash and single-digit slash padding
    expect(formatExpiryDateInput("01//", "01/")).toBe("01/");
    expect(formatExpiryDateInput("01/12//", "01/12/")).toBe("01/12/");
    expect(formatExpiryDateInput("5/", "")).toBe("05/");
    expect(formatExpiryDateInput("05/3/", "05/3")).toBe("05/03/");

    // Pasting raw digits, ISO dates, and ignoring non-digits / extra digits
    expect(formatExpiryDateInput("01122027", "")).toBe("01/12/2027");
    expect(formatExpiryDateInput("011227", "")).toBe("01/12/27");
    expect(formatExpiryDateInput("2027-12-01", "")).toBe("01/12/2027");
    expect(formatExpiryDateInput("01a12b202799", "")).toBe("01/12/2027");
  });

  it("formats ISO dates and converts quantities/money cleanly", () => {
    expect(isoDateToDisplay("2027-03-15")).toBe("15/03/2027");
    expect(toBaseQuantity(2.5, 1000)).toBe(2500);
    expect(fromBaseQuantity(2500, 1000)).toBe(2.5);
    expect(pesosInputToCents("1234,56")).toBe(123456);
  });

  it("computes pack line totals, millicent unit costs, and pack stock breakdown", () => {
    // 5 boxes of 12 at $1.000,00 per box = $5.000,00 (500_000 cents) -> 60 base units -> 8_333_333 mcents ($83,33)
    const lineTotal = computePurchaseLineTotalCents(5, 100000, 1);
    expect(lineTotal).toBe(500000);
    const mcents = computeUnitCostMcents(lineTotal, 60);
    expect(mcents).toBe(8333333);
    expect(unitCostMcentsToSaleUnitCents(mcents, 1, 1)).toBe(8333);
    expect(unitCostMcentsToSaleUnitCents(mcents, 1, 12)).toBe(100000);
    expect(formatMoneyCents(8333)).toBe("$83,33");

    expect(
      formatStockWithPacks(38, 1, "un", [
        { name: "Unidad", unitsPerPack: 1, isBase: true },
        { name: "Caja x12", unitsPerPack: 12 },
      ]),
    ).toBe("38 un (3 × Caja x12 y 2 sueltas)");
    expect(formatStockWithPacks(2500, 1000, "kg", [])).toBe("2,5 kg");
  });

  it("validates expiry field on blur and rejects past dates, today, and invalid formats", () => {
    const opts = { todayIso: "2026-12-06" };
    expect(validateExpiryFieldOnBlur("", opts)).toBeNull();
    expect(validateExpiryFieldOnBlur("   ", opts)).toBeNull();
    expect(validateExpiryFieldOnBlur("05/12/2026", opts)).toBe(
      "La fecha de vencimiento debe ser posterior a hoy.",
    );
    expect(validateExpiryFieldOnBlur("06/12/2026", opts)).toBe(
      "La fecha de vencimiento debe ser posterior a hoy.",
    );
    expect(validateExpiryFieldOnBlur("31/02/2027", opts)).toBe(
      "Fecha de vencimiento inexistente en el calendario.",
    );
    expect(validateExpiryFieldOnBlur("abc", opts)).toBe(
      "Formato inválido. Usá dd/mm/aa o dd/mm/aaaa.",
    );
    expect(validateExpiryFieldOnBlur("07/12/2026", opts)).toBeNull();
    expect(validateExpiryFieldOnBlurWithCode("05/12/2026", opts)).toEqual({
      code: "EXPIRY_IN_PAST",
      error: "La fecha de vencimiento debe ser posterior a hoy.",
    });
    expect(validateExpiryFieldOnBlurWithCode("31/02/2027", opts)).toEqual({
      code: "EXPIRY_INVALID",
      error: "Fecha de vencimiento inexistente en el calendario.",
    });
    expect(validateExpiryFieldOnBlurWithCode("07/12/2026", opts)).toBeNull();
  });
});
