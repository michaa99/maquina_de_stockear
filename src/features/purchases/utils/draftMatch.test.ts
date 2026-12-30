import { describe, expect, it, vi } from "vitest";
import type {
  DraftPurchaseItemDto,
  LookupBarcodeResult,
  NewProductInput,
} from "../api/purchasesApi";
import {
  draftItemProductKey,
  findDraftMatchesForScan,
  getProductLinesInDraft,
  matchesBarcodeClient,
  processPurchaseScan,
} from "./draftMatch";

function makeDraftItem(
  overrides: Partial<DraftPurchaseItemDto> = {},
): DraftPurchaseItemDto {
  return {
    id: "item-1",
    draftId: "draft-1",
    barcode: "7791234567890",
    productId: null,
    presentationId: "pres-base",
    newProduct: null,
    newPresentation: null,
    isNewProduct: false,
    isNewPresentation: false,
    productName: "Producto Test",
    presentationName: "Unidad",
    unitsPerPack: 1,
    isBasePresentation: true,
    salePriceCents: 150000,
    unitId: "unit-1",
    unitCode: "UNIT",
    unitSymbol: "un",
    unitScale: 1,
    isPerishable: true,
    imagePreviewPath: null,
    packCount: 10,
    packCostCents: 100000,
    costInputMode: "PACK",
    costInputCents: 100000,
    discountBps: 0,
    ivaBps: 0,
    quantityBase: 10,
    lineTotalCents: 1000000,
    unitCostMcents: 100000000,
    currentUnitCostMcents: null,
    currentCostFromSystem: false,
    costAlertPct: 5,
    expiryDate: "2027-06-01",
    createdAt: "2026-12-07T00:00:00Z",
    ...overrides,
  };
}

function makeNewProduct(overrides: Partial<NewProductInput> = {}): NewProductInput {
  return {
    name: "Galletitas",
    unitId: "unit-1",
    isPerishable: true,
    imageSourcePath: null,
    unitBarcodeIsNull: false,
    presentations: [
      {
        id: "pres-base",
        name: "Unidad",
        unitsPerPack: 1,
        barcode: null,
        isBase: true,
        salePriceCents: 150000,
      },
      {
        id: "pres-box",
        name: "Caja x12",
        unitsPerPack: 12,
        barcode: "7799999000111",
        isBase: false,
        salePriceCents: 1600000,
      },
    ],
    ...overrides,
  };
}

const existingLookup: LookupBarcodeResult = {
  kind: "existing",
  productId: "prod-1",
  name: "Leche",
  barcode: "7790001112223",
  unitId: "unit-1",
  unitCode: "UNIT",
  unitSymbol: "un",
  unitScale: 1,
  isPerishable: true,
  unitCostMcents: 100000000,
  unitCostFromSystemSupplier: false,
  costAlertPct: 5,
  stockQuantity: 12,
  imagePath: null,
  matchedPresentationId: "pres-db-1",
  presentations: [
    {
      id: "pres-db-1",
      productId: "prod-1",
      name: "Unidad",
      unitsPerPack: 1,
      barcode: "7790001112223",
      isBase: true,
      salePriceCents: 180000,
    },
  ],
};

describe("draftMatch", () => {
  it("normalizes leading zeros when matching barcodes", () => {
    expect(matchesBarcodeClient("00779123", "779123")).toBe(true);
    expect(matchesBarcodeClient(" 779123 ", "0779123")).toBe(true);
    expect(matchesBarcodeClient("", "779123")).toBe(false);
    expect(matchesBarcodeClient(null, "779123")).toBe(false);
  });

  it("returns matched: false when no lines in draft match", () => {
    const items = [makeDraftItem({ id: "i1", productId: "other-prod" })];
    expect(
      findDraftMatchesForScan(items, "7790001112223", existingLookup),
    ).toEqual({ matched: false });
  });

  it("matches existing product lines (1 or multiple) by productId", () => {
    const line1 = makeDraftItem({
      id: "i1",
      productId: "prod-1",
      presentationId: "pres-db-1",
      expiryDate: "2027-03-01",
    });
    const line2 = makeDraftItem({
      id: "i2",
      productId: "prod-1",
      presentationId: "pres-db-2",
      expiryDate: "2027-04-01",
    });
    const other = makeDraftItem({ id: "i3", productId: "prod-2" });

    const single = findDraftMatchesForScan(
      [line1, other],
      "7790001112223",
      existingLookup,
      { "prod-1": "pres-db-1" },
    );
    expect(single.matched).toBe(true);
    if (single.matched) {
      expect(single.items).toEqual([line1]);
      expect(single.addMode.lastUsedPresentationId).toBe("pres-db-1");
    }

    const multi = findDraftMatchesForScan(
      [line1, other, line2],
      "7790001112223",
      existingLookup,
    );
    expect(multi.matched).toBe(true);
    if (multi.matched) {
      expect(multi.items).toEqual([line1, line2]);
    }
  });

  it("matches new product by unit barcode (even with leading zeros) and preserves canonical draft barcode", () => {
    const np = makeNewProduct();
    const line1 = makeDraftItem({
      id: "n1",
      barcode: "007791234567890",
      isNewProduct: true,
      newProduct: np,
      presentationId: "pres-base",
    });
    const line2 = makeDraftItem({
      id: "n2",
      barcode: "007791234567890",
      isNewProduct: true,
      newProduct: np,
      presentationId: "pres-box",
    });

    const unknownLookup: LookupBarcodeResult = {
      kind: "unknown",
      barcode: "7791234567890",
      barcodeNorm: "7791234567890",
      imagePath: null,
    };

    const res = findDraftMatchesForScan(
      [line1, line2],
      "7791234567890",
      unknownLookup,
    );
    expect(res.matched).toBe(true);
    if (res.matched) {
      expect(res.items).toEqual([line1, line2]);
      expect(res.addMode.lookup.barcode).toBe("007791234567890");
      expect(res.addMode.reusedNewProduct).toBe(np);
      expect(res.addMode.reusedNewPresentationId).toBe("pres-base");
    }
  });

  it("matches new product by box barcode, respects unitBarcodeIsNull, and preserves canonical draft barcode", () => {
    const np = makeNewProduct({ unitBarcodeIsNull: true });
    const lineUnit = makeDraftItem({
      id: "n1",
      barcode: "7799999000111",
      isNewProduct: true,
      newProduct: np,
      presentationId: "pres-box",
    });
    const lineBox = makeDraftItem({
      id: "n2",
      barcode: "7799999000111",
      isNewProduct: true,
      newProduct: np,
      presentationId: "pres-base",
    });

    const res = findDraftMatchesForScan([lineUnit, lineBox], "07799999000111", {
      kind: "unknown",
      barcode: "07799999000111",
      barcodeNorm: "7799999000111",
      imagePath: null,
    });
    expect(res.matched).toBe(true);
    if (res.matched) {
      expect(res.items).toEqual([lineUnit, lineBox]);
      expect(res.addMode.reusedNewPresentationId).toBe("pres-box");
      expect(res.addMode.lookup.barcode).toBe("7799999000111");
    }

    // When unitBarcodeIsNull is true and a hypothetical unrelated item barcode is checked
    // (only presentation barcodes should match, not row.barcode when unitBarcodeIsNull is true)
    const npNoBoxCode = makeNewProduct({
      unitBarcodeIsNull: true,
      presentations: [
        {
          id: "pres-base",
          name: "Unidad",
          unitsPerPack: 1,
          barcode: null,
          isBase: true,
          salePriceCents: 150000,
        },
        {
          id: "pres-box",
          name: "Caja x12",
          unitsPerPack: 12,
          barcode: "8888888888888",
          isBase: false,
          salePriceCents: 1600000,
        },
      ],
    });
    const rowWithUnitNull = makeDraftItem({
      id: "n3",
      barcode: "7791234567890",
      isNewProduct: true,
      newProduct: npNoBoxCode,
    });
    expect(
      findDraftMatchesForScan([rowWithUnitNull], "7791234567890", {
        kind: "unknown",
        barcode: "7791234567890",
        barcodeNorm: "7791234567890",
        imagePath: null,
      }),
    ).toEqual({ matched: false });
  });

  it("matches existing product inline newPresentation barcode and groups all lines of that product", () => {
    const inlinePres = {
      id: "new-pres-1",
      name: "Caja x6",
      unitsPerPack: 6,
      barcode: "7795555666777",
      salePriceCents: 900000,
    };
    const line1 = makeDraftItem({
      id: "e1",
      productId: "prod-1",
      presentationId: "pres-db-1",
      barcode: "7790001112223",
    });
    const line2 = makeDraftItem({
      id: "e2",
      productId: "prod-1",
      presentationId: null,
      isNewPresentation: true,
      newPresentation: inlinePres,
      presentationName: "Caja x6",
      unitsPerPack: 6,
      barcode: "7795555666777",
    });

    const res = findDraftMatchesForScan([line1, line2], "7795555666777", {
      kind: "unknown",
      barcode: "7795555666777",
      barcodeNorm: "7795555666777",
      imagePath: null,
    });

    expect(res.matched).toBe(true);
    if (res.matched) {
      expect(res.items).toEqual([line1, line2]);
      expect(res.addMode.reusedExistingBox?.productId).toBe("prod-1");
      expect(res.addMode.reusedExistingBox?.newPresentation).toEqual(inlinePres);
    }

    expect(draftItemProductKey(line1)).toBe("P:prod-1");
    expect(getProductLinesInDraft([line1, line2], line1)).toEqual([
      line1,
      line2,
    ]);
  });

  describe("processPurchaseScan", () => {
    it("opens prefilled edit mode when 1 line matches without incrementing quantity", async () => {
      const line1 = makeDraftItem({
        id: "e1",
        productId: "prod-1",
        presentationId: "pres-db-1",
        packCount: 7,
        expiryDate: "2027-08-15",
      });
      const lookupBarcode = vi.fn().mockResolvedValue(existingLookup);

      const action = await processPurchaseScan({
        rawCode: "7790001112223",
        isBusy: false,
        isOverlayOpen: false,
        draftStatus: "OPEN",
        draftItems: [line1],
        lastUsedPresentationByProduct: { "prod-1": "pres-db-1" },
        lookupBarcode,
      });

      expect(lookupBarcode).toHaveBeenCalledWith("7790001112223");
      expect(action.type).toBe("open_edit");
      if (action.type === "open_edit") {
        expect(action.item).toEqual(line1);
        expect(action.item.packCount).toBe(7);
        expect(action.addAnotherMode.initialEmptyQuantity).toBe(true);
      }
    });

    it("opens picker modal when 2 lines match", async () => {
      const line1 = makeDraftItem({
        id: "e1",
        productId: "prod-1",
        presentationId: "pres-db-1",
        expiryDate: "2027-08-15",
      });
      const line2 = makeDraftItem({
        id: "e2",
        productId: "prod-1",
        presentationId: "pres-db-1",
        expiryDate: "2027-09-20",
      });
      const lookupBarcode = vi.fn().mockResolvedValue(existingLookup);

      const action = await processPurchaseScan({
        rawCode: "7790001112223",
        isBusy: false,
        isOverlayOpen: false,
        draftStatus: "OPEN",
        draftItems: [line1, line2],
        lastUsedPresentationByProduct: {},
        lookupBarcode,
      });

      expect(action.type).toBe("open_picker");
      if (action.type === "open_picker") {
        expect(action.items).toEqual([line1, line2]);
        expect(action.addMode.initialEmptyQuantity).toBe(true);
      }
    });

    it("ignores scan when form/modal is open without calling lookupBarcode", async () => {
      const line1 = makeDraftItem({ id: "e1", productId: "prod-1" });
      const lookupBarcode = vi.fn().mockResolvedValue(existingLookup);

      const action = await processPurchaseScan({
        rawCode: "7790001112223",
        isBusy: false,
        isOverlayOpen: true,
        draftStatus: "OPEN",
        draftItems: [line1],
        lastUsedPresentationByProduct: {},
        lookupBarcode,
      });

      expect(action).toEqual({ type: "ignored" });
      expect(lookupBarcode).not.toHaveBeenCalled();
    });

    it("ignores scan when draft is not OPEN", async () => {
      const lookupBarcode = vi.fn().mockResolvedValue(existingLookup);

      expect(
        await processPurchaseScan({
          rawCode: "7790001112223",
          isBusy: false,
          isOverlayOpen: false,
          draftStatus: "CONFIRMED",
          draftItems: [],
          lastUsedPresentationByProduct: {},
          lookupBarcode,
        }),
      ).toEqual({ type: "ignored" });

      expect(
        await processPurchaseScan({
          rawCode: "7790001112223",
          isBusy: false,
          isOverlayOpen: false,
          draftStatus: "DISCARDED",
          draftItems: [],
          lastUsedPresentationByProduct: {},
          lookupBarcode,
        }),
      ).toEqual({ type: "ignored" });

      expect(lookupBarcode).not.toHaveBeenCalled();
    });

    it("matches a box-scanned new product in draft by its optional unit barcode (ignoring leading zeros)", () => {
      const boxLine = makeDraftItem({
        id: "new-box-1",
        barcode: "7799000012001",
        presentationId: "pres-box",
        isNewProduct: true,
        newProduct: makeNewProduct({
          barcode: "7799000012999",
          unitBarcodeIsNull: true,
          presentations: [
            {
              id: "pres-base",
              name: "Unidad",
              unitsPerPack: 1,
              barcode: null,
              isBase: true,
              salePriceCents: 80000,
            },
            {
              id: "pres-box",
              name: "Caja x12",
              unitsPerPack: 12,
              barcode: "7799000012001",
              isBase: false,
              salePriceCents: 850000,
            },
          ],
        }),
      });

      const unknownLookupForOptUnit: LookupBarcodeResult = {
        kind: "unknown",
        barcode: "007799000012999",
        barcodeNorm: "7799000012999",
        imagePath: null,
      };

      const matchByOptUnit = findDraftMatchesForScan(
        [boxLine],
        "007799000012999",
        unknownLookupForOptUnit,
      );
      expect(matchByOptUnit.matched).toBe(true);
      if (matchByOptUnit.matched) {
        expect(matchByOptUnit.addMode.reusedNewPresentationId).toBe(
          "pres-base",
        );
      }

      const matchByBox = findDraftMatchesForScan([boxLine], "7799000012001", {
        kind: "unknown",
        barcode: "7799000012001",
        barcodeNorm: "7799000012001",
        imagePath: null,
      });
      expect(matchByBox.matched).toBe(true);
      if (matchByBox.matched) {
        expect(matchByBox.addMode.reusedNewPresentationId).toBe("pres-box");
      }
    });
  });
});
