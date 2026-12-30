import { describe, expect, it } from "vitest";
import {
  createScannerBurstTracker,
  parseScannerPayload,
} from "./useBarcodeScanner";

describe("useBarcodeScanner burst tracker and payload parser", () => {
  it("detects a fast scanner burst terminated by Enter", () => {
    const tracker = createScannerBurstTracker({
      maxIntervalMs: 50,
      minLength: 6,
    });
    const code = "7791234567890";
    let t = 1000;
    for (const ch of code) {
      expect(tracker.pushKey(ch, t)).toBeNull();
      t += 12;
    }
    const result = tracker.pushKey("Enter", t);
    expect(result).toEqual({
      scannerCode: null,
      barcode: "7791234567890",
      isReservedCommand: false,
    });
  });

  it("ignores slow human typing (> 50ms between keystrokes)", () => {
    const tracker = createScannerBurstTracker({
      maxIntervalMs: 50,
      minLength: 6,
    });
    const code = "7791234567890";
    let t = 1000;
    for (const ch of code) {
      tracker.pushKey(ch, t);
      t += 120;
    }
    expect(tracker.pushKey("Enter", t)).toBeNull();
  });

  it("parses optional scanner prefix S1| and flags reserved CMD- codes", () => {
    expect(parseScannerPayload("S1|0011210007703")).toEqual({
      scannerCode: "S1",
      barcode: "0011210007703",
      isReservedCommand: false,
    });
    expect(parseScannerPayload("CMD-CERRAR")).toEqual({
      scannerCode: null,
      barcode: "CMD-CERRAR",
      isReservedCommand: true,
    });
  });
});
