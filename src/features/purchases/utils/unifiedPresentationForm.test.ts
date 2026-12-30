import { describe, expect, it } from "vitest";
import type { ProductForPresentationSearchDto } from "../api/purchasesApi";
import {
  addBoxRowToTable,
  buildRowsForSelectedExistingProduct,
  canAddBoxRow,
  canAssignScannedBarcodeToRow,
  createInitialNewProductRows,
  removeBoxRowFromTable,
  selectScannedRow,
  shouldShowScannedRadioColumn,
  validateTableBarcodes,
} from "./unifiedPresentationForm";

function makeExistingProduct(
  overrides: Partial<ProductForPresentationSearchDto> = {},
): ProductForPresentationSearchDto {
  return {
    id: "prod-1",
    name: "Bombón",
    brand: null,
    barcode: "7790001112223",
    unitCode: "UNIT",
    unitSymbol: "un",
    unitScale: 1,
    isPerishable: true,
    stockQuantity: 24,
    unitPriceCents: 200_000,
    hasUnitBarcode: true,
    presentations: [
      {
        id: "pres-base",
        productId: "prod-1",
        name: "Unidad",
        unitsPerPack: 1,
        barcode: null,
        isBase: true,
        salePriceCents: 200_000,
      },
      {
        id: "pres-box-old",
        productId: "prod-1",
        name: "Caja x 24",
        unitsPerPack: 24,
        barcode: "7790009998887",
        isBase: false,
        salePriceCents: 4_000_000,
      },
    ],
    ...overrides,
  };
}

describe("unifiedPresentationForm helpers", () => {
  it("starts with 1 base row, hides radio, shows radio with 2+ rows, and moves scanned barcode uniquely", () => {
    const baseOnly = createInitialNewProductRows("base-1", "Unidad");
    expect(baseOnly).toHaveLength(1);
    expect(baseOnly[0].isBase).toBe(true);
    expect(shouldShowScannedRadioColumn(baseOnly)).toBe(false);

    const withBox = addBoxRowToTable({
      rows: baseOnly,
      unitScale: 1,
      hasSelectedExistingProduct: false,
      newRowId: "box-1",
      defaultUnits: "24",
    });
    expect(withBox).toHaveLength(2);
    expect(withBox[1].name).toBe("Caja x 24");
    expect(shouldShowScannedRadioColumn(withBox)).toBe(true);

    const moved = selectScannedRow({
      targetRowId: "box-1",
      rows: withBox,
      existingProductHasUnitBarcode: false,
      currentScannedRowId: "base-1",
    });
    expect(moved).toEqual({ scannedRowId: "box-1", arrivedPresId: "box-1" });

    const validated = validateTableBarcodes({
      rows: withBox,
      scannedBarcode: "7791112223334",
      scannedRowId: moved.scannedRowId,
    });
    expect(validated).toEqual({
      ok: true,
      barcodesByRowId: {
        "base-1": null,
        "box-1": "7791112223334",
      },
    });
  });

  it("blocks adding box rows for kg/liter products (unitScale > 1)", () => {
    const kgBase = createInitialNewProductRows("base-kg", "Kilo");
    expect(
      canAddBoxRow({
        unitScale: 1000,
        hasSelectedExistingProduct: false,
        rows: kgBase,
      }),
    ).toBe(false);

    const afterAttempt = addBoxRowToTable({
      rows: kgBase,
      unitScale: 1000,
      hasSelectedExistingProduct: false,
      newRowId: "box-kg",
    });
    expect(afterAttempt).toHaveLength(1);
  });

  it("auto-adds 1 new box row for existing product with unit barcode and prevents 2nd box or assigning to existing rows", () => {
    const existingWithUnit = makeExistingProduct();
    const res = buildRowsForSelectedExistingProduct(existingWithUnit, "new-box");

    expect(res.rows.map((r) => r.id)).toEqual([
      "pres-base",
      "pres-box-old",
      "new-box",
    ]);
    expect(res.scannedRowId).toBe("new-box");
    expect(res.arrivedPresId).toBe("new-box");

    // Max 1 new presentation per line
    expect(
      canAddBoxRow({
        unitScale: 1,
        hasSelectedExistingProduct: true,
        rows: res.rows,
      }),
    ).toBe(false);

    // Cannot move scanned barcode to base (already has unit barcode) or old box
    expect(canAssignScannedBarcodeToRow(res.rows[0], true)).toBe(false);
    expect(canAssignScannedBarcodeToRow(res.rows[1], true)).toBe(false);
    expect(canAssignScannedBarcodeToRow(res.rows[2], true)).toBe(true);

    const ignoredMove = selectScannedRow({
      targetRowId: "pres-base",
      rows: res.rows,
      existingProductHasUnitBarcode: true,
      currentScannedRowId: res.scannedRowId,
    });
    expect(ignoredMove).toEqual({
      scannedRowId: "new-box",
      arrivedPresId: "new-box",
    });
  });

  it("for existing product WITHOUT unit barcode, allows scanned barcode only on base or single new box", () => {
    const codelessUnitProd = makeExistingProduct({
      barcode: null,
      hasUnitBarcode: false,
      presentations: [
        {
          id: "pres-base",
          productId: "prod-1",
          name: "Unidad",
          unitsPerPack: 1,
          barcode: null,
          isBase: true,
          salePriceCents: 200_000,
        },
        {
          id: "pres-codeless-box",
          productId: "prod-1",
          name: "Caja x 6",
          unitsPerPack: 6,
          barcode: null,
          isBase: false,
          salePriceCents: 1_100_000,
        },
      ],
    });

    const initial = buildRowsForSelectedExistingProduct(
      codelessUnitProd,
      "new-box",
    );
    expect(initial.rows.map((r) => r.id)).toEqual([
      "pres-base",
      "pres-codeless-box",
    ]);
    expect(initial.scannedRowId).toBe("pres-base");
    expect(initial.arrivedPresId).toBe("pres-base");

    expect(canAssignScannedBarcodeToRow(initial.rows[0], false)).toBe(true);
    expect(canAssignScannedBarcodeToRow(initial.rows[1], false)).toBe(false);
    expect(
      canAddBoxRow({
        unitScale: 1,
        hasSelectedExistingProduct: true,
        rows: initial.rows,
      }),
    ).toBe(true);

    const withNewBox = addBoxRowToTable({
      rows: initial.rows,
      unitScale: 1,
      hasSelectedExistingProduct: true,
      newRowId: "new-box",
      defaultUnits: "12",
    });
    expect(withNewBox).toHaveLength(3);
    expect(
      canAddBoxRow({
        unitScale: 1,
        hasSelectedExistingProduct: true,
        rows: withNewBox,
      }),
    ).toBe(false);

    const movedToNewBox = selectScannedRow({
      targetRowId: "new-box",
      rows: withNewBox,
      existingProductHasUnitBarcode: false,
      currentScannedRowId: initial.scannedRowId,
    });
    expect(movedToNewBox).toEqual({
      scannedRowId: "new-box",
      arrivedPresId: "new-box",
    });
  });

  it("never removes base or existing rows and reassigns scanned/arrived row cleanly on removal", () => {
    const base = createInitialNewProductRows("base-1", "Unidad");
    const twoRows = addBoxRowToTable({
      rows: base,
      unitScale: 1,
      hasSelectedExistingProduct: false,
      newRowId: "box-1",
    });

    const refuseBase = removeBoxRowFromTable({
      rows: twoRows,
      removeId: "base-1",
      scannedRowId: "box-1",
      arrivedPresId: "box-1",
      existingProductHasUnitBarcode: false,
    });
    expect(refuseBase.rows).toHaveLength(2);

    const removedBox = removeBoxRowFromTable({
      rows: twoRows,
      removeId: "box-1",
      scannedRowId: "box-1",
      arrivedPresId: "box-1",
      existingProductHasUnitBarcode: false,
    });
    expect(removedBox.rows.map((r) => r.id)).toEqual(["base-1"]);
    expect(removedBox.scannedRowId).toBe("base-1");
    expect(removedBox.arrivedPresId).toBe("base-1");
  });

  it("detects duplicate barcodes including leading zeros and allows multiple empty optional barcodes", () => {
    const rows = [
      {
        id: "base-1",
        name: "Unidad",
        unitsPerPack: "1",
        salePricePesos: "100",
        barcode: "007791234",
        isBase: true,
        isExisting: false,
        existingSalePriceCents: null,
      },
      {
        id: "box-1",
        name: "Caja x 12",
        unitsPerPack: "12",
        salePricePesos: "1000",
        barcode: "",
        isBase: false,
        isExisting: false,
        existingSalePriceCents: null,
      },
      {
        id: "box-2",
        name: "Caja x 24",
        unitsPerPack: "24",
        salePricePesos: "1900",
        barcode: "",
        isBase: false,
        isExisting: false,
        existingSalePriceCents: null,
      },
    ];

    expect(
      validateTableBarcodes({
        rows,
        scannedBarcode: "7791234",
        scannedRowId: "box-1",
      }),
    ).toEqual({ ok: false, duplicateBarcode: "7791234" });

    const uniqueRows = rows.map((r) =>
      r.id === "base-1" ? { ...r, barcode: "" } : r,
    );
    expect(
      validateTableBarcodes({
        rows: uniqueRows,
        scannedBarcode: "7791234",
        scannedRowId: "box-1",
      }),
    ).toEqual({
      ok: true,
      barcodesByRowId: {
        "base-1": null,
        "box-1": "7791234",
        "box-2": null,
      },
    });
  });
});
