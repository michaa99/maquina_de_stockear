import type { ProductForPresentationSearchDto } from "../api/purchasesApi";
import { defaultBoxPresentationName } from "./boxPricing";
import { normalizeBarcodeClient } from "./expiryDate";

export interface UnifiedPresRow {
  id: string;
  name: string;
  unitsPerPack: string;
  salePricePesos: string;
  barcode: string;
  isBase: boolean;
  isExisting: boolean;
  existingSalePriceCents: number | null;
}

export function createInitialNewProductRows(
  baseId: string,
  baseUnitName: string,
): UnifiedPresRow[] {
  return [
    {
      id: baseId,
      name: baseUnitName.trim() || "Unidad",
      unitsPerPack: "1",
      salePricePesos: "",
      barcode: "",
      isBase: true,
      isExisting: false,
      existingSalePriceCents: null,
    },
  ];
}

export function shouldShowScannedRadioColumn(rows: UnifiedPresRow[]): boolean {
  return rows.length >= 2;
}

export function canAddBoxRow(params: {
  unitScale: number;
  hasSelectedExistingProduct: boolean;
  rows: UnifiedPresRow[];
}): boolean {
  const { unitScale, hasSelectedExistingProduct, rows } = params;
  if (unitScale > 1) return false;
  if (hasSelectedExistingProduct) {
    return !rows.some((r) => !r.isExisting);
  }
  return true;
}

export function canAssignScannedBarcodeToRow(
  row: UnifiedPresRow,
  existingProductHasUnitBarcode: boolean,
): boolean {
  if (!row.isExisting) return true;
  return row.isBase && !existingProductHasUnitBarcode;
}

export function selectScannedRow(params: {
  targetRowId: string;
  rows: UnifiedPresRow[];
  existingProductHasUnitBarcode: boolean;
  currentScannedRowId: string | null;
}): { scannedRowId: string | null; arrivedPresId: string | null } {
  const { targetRowId, rows, existingProductHasUnitBarcode, currentScannedRowId } =
    params;
  const target = rows.find((r) => r.id === targetRowId);
  if (
    target &&
    canAssignScannedBarcodeToRow(target, existingProductHasUnitBarcode)
  ) {
    return { scannedRowId: targetRowId, arrivedPresId: targetRowId };
  }
  return {
    scannedRowId: currentScannedRowId,
    arrivedPresId: currentScannedRowId,
  };
}

export function addBoxRowToTable(params: {
  rows: UnifiedPresRow[];
  unitScale: number;
  hasSelectedExistingProduct: boolean;
  newRowId: string;
  defaultUnits?: string;
}): UnifiedPresRow[] {
  const {
    rows,
    unitScale,
    hasSelectedExistingProduct,
    newRowId,
    defaultUnits = "12",
  } = params;
  if (!canAddBoxRow({ unitScale, hasSelectedExistingProduct, rows })) {
    return rows;
  }
  return [
    ...rows,
    {
      id: newRowId,
      name: defaultBoxPresentationName(defaultUnits),
      unitsPerPack: defaultUnits,
      salePricePesos: "",
      barcode: "",
      isBase: false,
      isExisting: false,
      existingSalePriceCents: null,
    },
  ];
}

export function removeBoxRowFromTable(params: {
  rows: UnifiedPresRow[];
  removeId: string;
  scannedRowId: string | null;
  arrivedPresId: string | null;
  existingProductHasUnitBarcode: boolean;
}): {
  rows: UnifiedPresRow[];
  scannedRowId: string | null;
  arrivedPresId: string | null;
} {
  const {
    rows,
    removeId,
    scannedRowId,
    arrivedPresId,
    existingProductHasUnitBarcode,
  } = params;
  const target = rows.find((r) => r.id === removeId);
  if (!target || target.isBase || target.isExisting) {
    return { rows, scannedRowId, arrivedPresId };
  }

  const nextRows = rows.filter((r) => r.id !== removeId);
  let nextScannedRowId = scannedRowId;
  if (scannedRowId === removeId) {
    const fallback = nextRows.find((r) =>
      canAssignScannedBarcodeToRow(r, existingProductHasUnitBarcode),
    );
    nextScannedRowId = fallback?.id ?? null;
  }

  let nextArrivedPresId = arrivedPresId;
  if (arrivedPresId === removeId) {
    nextArrivedPresId = nextScannedRowId ?? nextRows[0]?.id ?? null;
  }

  return {
    rows: nextRows,
    scannedRowId: nextScannedRowId,
    arrivedPresId: nextArrivedPresId,
  };
}

export function buildRowsForSelectedExistingProduct(
  product: ProductForPresentationSearchDto,
  newBoxId: string,
): {
  rows: UnifiedPresRow[];
  scannedRowId: string | null;
  arrivedPresId: string | null;
} {
  const sorted = [...product.presentations].sort((a, b) => {
    if (a.isBase !== b.isBase) return a.isBase ? -1 : 1;
    if (a.unitsPerPack !== b.unitsPerPack) return a.unitsPerPack - b.unitsPerPack;
    return a.name.localeCompare(b.name);
  });

  const existingRows: UnifiedPresRow[] = sorted.map((pr) => ({
    id: pr.id,
    name: pr.name,
    unitsPerPack: String(pr.unitsPerPack),
    salePricePesos: "",
    barcode: (pr.isBase ? product.barcode : pr.barcode) ?? "",
    isBase: pr.isBase,
    isExisting: true,
    existingSalePriceCents: pr.salePriceCents,
  }));

  const hasUnitBarcode = Boolean(product.hasUnitBarcode ?? product.barcode);
  if (hasUnitBarcode) {
    const newBoxRow: UnifiedPresRow = {
      id: newBoxId,
      name: defaultBoxPresentationName("12"),
      unitsPerPack: "12",
      salePricePesos: "",
      barcode: "",
      isBase: false,
      isExisting: false,
      existingSalePriceCents: null,
    };
    return {
      rows: [...existingRows, newBoxRow],
      scannedRowId: newBoxId,
      arrivedPresId: newBoxId,
    };
  }

  const baseRow =
    existingRows.find((r) => r.isBase) ?? existingRows[0] ?? null;
  const fallbackId = baseRow?.id ?? null;
  return {
    rows: existingRows,
    scannedRowId: fallbackId,
    arrivedPresId: fallbackId,
  };
}

export function validateTableBarcodes(params: {
  rows: UnifiedPresRow[];
  scannedBarcode: string;
  scannedRowId: string | null;
}):
  | { ok: true; barcodesByRowId: Record<string, string | null> }
  | { ok: false; duplicateBarcode: string } {
  const { rows, scannedBarcode, scannedRowId } = params;
  const barcodesByRowId: Record<string, string | null> = {};
  const seen = new Set<string>();

  for (const row of rows) {
    const raw =
      row.id === scannedRowId ? scannedBarcode.trim() : row.barcode.trim();
    const effective = raw !== "" ? raw : null;
    barcodesByRowId[row.id] = effective;

    if (effective !== null) {
      const norm = normalizeBarcodeClient(effective);
      const dedupKey = norm !== "" ? norm : effective;
      if (seen.has(dedupKey)) {
        return { ok: false, duplicateBarcode: effective };
      }
      seen.add(dedupKey);
    }
  }

  return { ok: true, barcodesByRowId };
}
