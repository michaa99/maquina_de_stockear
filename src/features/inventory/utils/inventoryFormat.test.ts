import { describe, expect, it } from "vitest";
import {
  baseUnitsToQtyInput,
  formatSignedQty,
  getMovementReasonMeta,
  isAdminRequiredError,
  qtyInputToBaseUnits,
} from "./inventoryFormat";

describe("inventoryFormat", () => {
  it("parses unit and decimal quantities into base units", () => {
    expect(qtyInputToBaseUnits("0", 1)).toBe(0);
    expect(qtyInputToBaseUnits("12", 1)).toBe(12);
    expect(qtyInputToBaseUnits("1.5", 1)).toBeNull();
    expect(qtyInputToBaseUnits("-3", 1)).toBeNull();

    expect(qtyInputToBaseUnits("1.25", 1000)).toBe(1250);
    expect(qtyInputToBaseUnits("1,5", 1000)).toBe(1500);
    expect(qtyInputToBaseUnits("0.005", 1000)).toBe(5);
    expect(qtyInputToBaseUnits("1.2345", 1000)).toBeNull();
    expect(qtyInputToBaseUnits("", 1000)).toBeNull();
  });

  it("formats base units back to input strings", () => {
    expect(baseUnitsToQtyInput(10, 1)).toBe("10");
    expect(baseUnitsToQtyInput(2000, 1000)).toBe("2");
    expect(baseUnitsToQtyInput(1250, 1000)).toBe("1.25");
    expect(baseUnitsToQtyInput(5, 1000)).toBe("0.005");
  });

  it("formats signed quantities for units and weighted products", () => {
    expect(formatSignedQty(0, 1, "un")).toBe("0 un");
    expect(formatSignedQty(3, 1, "un")).toContain("+3");
    expect(formatSignedQty(-2, 1, "un")).toContain("-2");
    expect(formatSignedQty(-1500, 1000, "kg")).toContain("-1");
  });

  it("detects ADMIN_REQUIRED errors from objects and strings", () => {
    expect(isAdminRequiredError({ code: "ADMIN_REQUIRED", message: "x" })).toBe(
      true,
    );
    expect(isAdminRequiredError("[ADMIN_REQUIRED] Se requiere clave")).toBe(
      true,
    );
    expect(isAdminRequiredError({ code: "VALIDATION_ERROR" })).toBe(false);
    expect(isAdminRequiredError("otro error")).toBe(false);
  });

  it("returns metadata for known and unknown reasons", () => {
    expect(getMovementReasonMeta("WASTE_EXPIRED").label).toBe(
      "Merma vencimiento",
    );
    expect(getMovementReasonMeta("CUSTOM").label).toBe("CUSTOM");
  });
});
