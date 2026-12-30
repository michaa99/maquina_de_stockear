import type {
  DraftPurchaseItemDto,
  LookupBarcodeResult,
  NewPresentationInput,
  NewProductInput,
} from "../api/purchasesApi";
import { normalizeBarcodeClient } from "./expiryDate";

export interface ReusedExistingBoxMatch {
  productId: string;
  productName: string;
  unitId: string;
  unitCode: string;
  unitSymbol: string;
  unitScale: number;
  isPerishable: boolean;
  newPresentation: NewPresentationInput;
}

export interface DraftAddModalMode {
  type: "add";
  lookup: LookupBarcodeResult;
  reusedNewProduct: NewProductInput | null;
  reusedNewPresentationId: string | null;
  reusedExistingBox: ReusedExistingBoxMatch | null;
  lastUsedPresentationId: string | null;
  initialEmptyQuantity?: boolean;
}

export type DraftScanMatchResult =
  | {
      matched: true;
      items: DraftPurchaseItemDto[];
      addMode: DraftAddModalMode;
    }
  | { matched: false };

export interface ProcessPurchaseScanParams {
  rawCode: string;
  isBusy: boolean;
  isOverlayOpen: boolean;
  draftStatus?: "OPEN" | "CONFIRMED" | "DISCARDED";
  draftItems: DraftPurchaseItemDto[];
  lastUsedPresentationByProduct: Record<string, string>;
  lookupBarcode: (barcode: string) => Promise<LookupBarcodeResult>;
}

export type ProcessPurchaseScanAction =
  | { type: "ignored" }
  | {
      type: "open_edit";
      item: DraftPurchaseItemDto;
      addAnotherMode: DraftAddModalMode;
    }
  | {
      type: "open_picker";
      scannedBarcode: string;
      items: DraftPurchaseItemDto[];
      addMode: DraftAddModalMode;
    }
  | { type: "open_add"; addMode: DraftAddModalMode };

export function matchesBarcodeClient(
  candidate: string | null | undefined,
  targetRaw: string,
): boolean {
  if (!candidate) return false;
  const cTrim = candidate.trim();
  const tTrim = targetRaw.trim();
  if (!cTrim || !tTrim) return false;
  if (cTrim === tTrim) return true;
  const cNorm = normalizeBarcodeClient(cTrim);
  const tNorm = normalizeBarcodeClient(tTrim);
  return cNorm !== "" && cNorm === tNorm;
}

/**
 * Mirrors Rust `product_key_for_draft_item` so lines belonging to the same
 * existing or new product in the draft are grouped identically on client & server.
 */
export function draftItemProductKey(item: DraftPurchaseItemDto): string {
  if (item.productId) {
    return `P:${item.productId}`;
  }
  const norm = normalizeBarcodeClient(item.barcode);
  if (norm === "") {
    return `N_RAW:${item.barcode.trim()}`;
  }
  return `N:${norm}`;
}

export function getProductLinesInDraft(
  draftItems: DraftPurchaseItemDto[],
  target: DraftPurchaseItemDto,
): DraftPurchaseItemDto[] {
  const key = draftItemProductKey(target);
  return draftItems.filter((it) => draftItemProductKey(it) === key);
}

export function findDraftMatchesForScan(
  draftItems: DraftPurchaseItemDto[],
  scannedCode: string,
  lookup: LookupBarcodeResult,
  lastUsedPresentationByProduct: Record<string, string> = {},
): DraftScanMatchResult {
  if (lookup.kind === "existing") {
    const items = draftItems.filter((it) => it.productId === lookup.productId);
    if (items.length === 0) {
      return { matched: false };
    }
    return {
      matched: true,
      items,
      addMode: {
        type: "add",
        lookup,
        reusedNewProduct: null,
        reusedNewPresentationId: null,
        reusedExistingBox: null,
        lastUsedPresentationId:
          lastUsedPresentationByProduct[lookup.productId] ?? null,
        initialEmptyQuantity: true,
      },
    };
  }

  for (const it of draftItems) {
    if (it.isNewProduct && it.newProduct) {
      let matchedPresId: string | null | undefined;
      const matchedPres = it.newProduct.presentations.find((p) =>
        matchesBarcodeClient(p.barcode, scannedCode),
      );
      const effectiveUnitBarcode =
        it.newProduct.barcode?.trim() ||
        (it.newProduct.unitBarcodeIsNull ? null : it.barcode);
      if (matchedPres) {
        matchedPresId = matchedPres.id;
      } else if (matchesBarcodeClient(effectiveUnitBarcode, scannedCode)) {
        const basePres =
          it.newProduct.presentations.find((p) => p.isBase) ??
          it.newProduct.presentations[0];
        matchedPresId = basePres?.id ?? null;
      }

      if (matchedPresId !== undefined) {
        const items = getProductLinesInDraft(draftItems, it);
        const canonicalNorm = normalizeBarcodeClient(it.barcode);
        return {
          matched: true,
          items,
          addMode: {
            type: "add",
            lookup: {
              ...lookup,
              barcode: it.barcode,
              barcodeNorm: canonicalNorm || it.barcode.trim(),
            },
            reusedNewProduct: it.newProduct,
            reusedNewPresentationId: matchedPresId,
            reusedExistingBox: null,
            lastUsedPresentationId: null,
            initialEmptyQuantity: true,
          },
        };
      }
    } else if (
      !it.isNewProduct &&
      it.productId &&
      it.newPresentation &&
      matchesBarcodeClient(it.newPresentation.barcode, scannedCode)
    ) {
      const items = draftItems.filter((d) => d.productId === it.productId);
      return {
        matched: true,
        items,
        addMode: {
          type: "add",
          lookup,
          reusedNewProduct: null,
          reusedNewPresentationId: null,
          reusedExistingBox: {
            productId: it.productId,
            productName: it.productName,
            unitId: it.unitId,
            unitCode: it.unitCode,
            unitSymbol: it.unitSymbol,
            unitScale: it.unitScale,
            isPerishable: it.isPerishable,
            newPresentation: it.newPresentation,
          },
          lastUsedPresentationId: null,
          initialEmptyQuantity: true,
        },
      };
    }
  }

  return { matched: false };
}

export async function processPurchaseScan(
  params: ProcessPurchaseScanParams,
): Promise<ProcessPurchaseScanAction> {
  const code = params.rawCode.trim();
  if (
    !code ||
    params.isBusy ||
    params.isOverlayOpen ||
    (params.draftStatus && params.draftStatus !== "OPEN")
  ) {
    return { type: "ignored" };
  }

  const lookup = await params.lookupBarcode(code);
  const match = findDraftMatchesForScan(
    params.draftItems,
    code,
    lookup,
    params.lastUsedPresentationByProduct,
  );

  if (match.matched) {
    if (match.items.length === 1) {
      return {
        type: "open_edit",
        item: match.items[0],
        addAnotherMode: match.addMode,
      };
    }
    return {
      type: "open_picker",
      scannedBarcode: code,
      items: match.items,
      addMode: match.addMode,
    };
  }

  return {
    type: "open_add",
    addMode: {
      type: "add",
      lookup,
      reusedNewProduct: null,
      reusedNewPresentationId: null,
      reusedExistingBox: null,
      lastUsedPresentationId:
        lookup.kind === "existing"
          ? (params.lastUsedPresentationByProduct[lookup.productId] ?? null)
          : null,
    },
  };
}
