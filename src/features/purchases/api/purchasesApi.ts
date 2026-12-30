import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import type { CostInputMode } from "../utils/purchaseLineCost";

export interface UnitDto {
  id: string;
  code: string;
  name: string;
  symbol: string;
  scale: number;
}

export interface SupplierDto {
  id: string;
  name: string;
  phone: string | null;
  notes: string | null;
  isSystem: boolean;
  createdAt: string;
}

export interface CreateSupplierInput {
  name: string;
  phone: string | null;
  notes: string | null;
}

export interface PresentationDto {
  id: string;
  productId: string;
  name: string;
  unitsPerPack: number;
  barcode: string | null;
  isBase: boolean;
  salePriceCents: number | null;
}

export interface ProductForPresentationSearchDto {
  id: string;
  name: string;
  brand?: string | null;
  barcode: string | null;
  unitCode: string;
  unitSymbol: string;
  unitScale: number;
  isPerishable: boolean;
  stockQuantity: number;
  unitPriceCents?: number | null;
  hasUnitBarcode?: boolean;
  presentations: PresentationDto[];
}

export type LookupBarcodeResult =
  | {
      kind: "existing";
      productId: string;
      name: string;
      barcode: string;
      unitId: string;
      unitCode: string;
      unitSymbol: string;
      unitScale: number;
      isPerishable: boolean;
      unitCostMcents: number | null;
      unitCostFromSystemSupplier: boolean;
      costAlertPct: number;
      stockQuantity: number;
      imagePath: string | null;
      matchedPresentationId: string | null;
      presentations: PresentationDto[];
    }
  | {
      kind: "catalog";
      barcode: string;
      barcodeNorm: string;
      name: string;
      brand: string | null;
      quantity: string | null;
      categories: string | null;
      imagePath: string | null;
    }
  | {
      kind: "unknown";
      barcode: string;
      barcodeNorm: string;
      imagePath: string | null;
    };

export interface NewProductPresentationInput {
  id: string | null;
  name: string;
  unitsPerPack: number;
  barcode: string | null;
  isBase: boolean;
  salePriceCents: number;
}

export interface NewProductInput {
  name: string;
  brand?: string | null;
  barcode?: string | null;
  unitId: string;
  isPerishable: boolean;
  imageSourcePath: string | null;
  unitBarcodeIsNull?: boolean;
  presentations: NewProductPresentationInput[];
}

export interface NewPresentationInput {
  id: string | null;
  name: string;
  unitsPerPack: number;
  barcode: string | null;
  salePriceCents: number;
  productBarcode?: string | null;
}

export interface DraftPurchaseItemDto {
  id: string;
  draftId: string;
  barcode: string;
  productId: string | null;
  presentationId: string | null;
  newProduct: NewProductInput | null;
  newPresentation: NewPresentationInput | null;
  isNewProduct: boolean;
  isNewPresentation: boolean;
  productName: string;
  presentationName: string;
  unitsPerPack: number;
  isBasePresentation: boolean;
  salePriceCents: number;
  unitId: string;
  unitCode: string;
  unitSymbol: string;
  unitScale: number;
  isPerishable: boolean;
  imagePreviewPath: string | null;
  packCount: number;
  packCostCents: number;
  costInputMode: CostInputMode;
  costInputCents: number;
  discountBps: number;
  ivaBps: number;
  quantityBase: number;
  lineTotalCents: number;
  unitCostMcents: number;
  currentUnitCostMcents: number | null;
  currentCostFromSystem: boolean;
  costAlertPct: number;
  expiryDate: string | null;
  createdAt: string;
}

export interface DraftPriceChangeDto {
  draftId: string;
  productId: string;
  presentationId: string;
  newPriceCents: number;
}

export interface DraftPurchaseDto {
  id: string;
  status: "OPEN" | "CONFIRMED" | "DISCARDED";
  supplierId: string | null;
  supplierName: string | null;
  documentNumber: string | null;
  purchaseDate: string | null;
  defaultIvaBps: number;
  notes: string | null;
  createdAt: string;
  updatedAt: string;
  items: DraftPurchaseItemDto[];
  priceChanges: DraftPriceChangeDto[];
  totalCents: number;
}

export interface UpdateDraftHeaderInput {
  supplierId: string | null;
  documentNumber?: string | null;
  purchaseDate: string | null;
  notes: string | null;
  defaultIvaBps?: number;
}

export interface AddDraftItemInput {
  barcode: string;
  productId: string | null;
  presentationId: string | null;
  newProduct: NewProductInput | null;
  newPresentation: NewPresentationInput | null;
  packCount: number;
  packCostCents: number;
  costInputMode?: CostInputMode;
  costInputCents?: number;
  discountBps?: number;
  ivaBps?: number;
  expiryDate: string | null;
}

export interface UpdateDraftItemInput {
  presentationId: string | null;
  newProduct: NewProductInput | null;
  newPresentation: NewPresentationInput | null;
  packCount: number;
  packCostCents: number;
  costInputMode?: CostInputMode;
  costInputCents?: number;
  discountBps?: number;
  ivaBps?: number;
  expiryDate: string | null;
}

export interface PriceWarningDto {
  code: "BOX_PRICIER" | "BELOW_COST";
  presentationId: string;
  presentationName: string;
  message: string;
}

export interface CostAlertPresentationPreviewDto {
  presentationId: string;
  name: string;
  unitsPerPack: number;
  isBase: boolean;
  currentSalePriceCents: number | null;
  currentSalePriceSince: string | null;
  draftNewPriceCents: number | null;
  prevCostCents: number | null;
  newCostCents: number;
  suggestedSalePriceCents: number | null;
  warnings: Array<"BOX_PRICIER" | "BELOW_COST">;
}

export interface CostAlertPreviewDto {
  hasAlert: boolean;
  prevUnitCostCents: number | null;
  newUnitCostCents: number;
  unitSymbol: string;
  prevPackCostCents: number | null;
  newPackCostCents: number;
  increasePct: number | null;
  costAlertPct: number;
  fromSystemSupplier: boolean;
  presentations: CostAlertPresentationPreviewDto[];
  warnings: PriceWarningDto[];
}

export interface PurchaseConfirmResultDto {
  purchaseId: string;
  createdProductsCount: number;
  totalCents: number;
}

export interface DuplicatePurchaseDto {
  id: string;
  purchaseDate: string;
  totalCents: number;
  documentNumber: string;
}

export interface PurchaseListFilter {
  dateFrom?: string | null;
  dateTo?: string | null;
  supplierId?: string | null;
  documentNumberQuery?: string | null;
  productQuery?: string | null;
  status?: "ALL" | "COMPLETED" | "CANCELLED";
  page?: number;
  pageSize?: number;
}

export interface PurchaseSummaryDto {
  id: string;
  supplierId: string;
  supplierName: string;
  supplierIsSystem: boolean;
  documentNumber: string | null;
  purchaseDate: string;
  totalCents: number;
  status: "COMPLETED" | "CANCELLED";
  itemsCount: number;
  createdAt: string;
  cancelledAt: string | null;
  cancelReason: string | null;
  hasCostIncrease: boolean;
}

export interface PurchaseListResultDto {
  items: PurchaseSummaryDto[];
  totalCount: number;
  completedTotalCents: number;
  page: number;
  pageSize: number;
}

export interface PurchaseDetailItemDto {
  id: string;
  productId: string;
  productName: string;
  productBarcode: string | null;
  presentationId: string;
  presentationName: string;
  presentationBarcode: string | null;
  unitsPerPack: number;
  unitSymbol: string;
  unitScale: number;
  imagePreviewPath: string | null;
  packCount: number;
  quantity: number;
  packCostCents: number;
  discountBps: number;
  ivaBps: number;
  lineTotalCents: number;
  unitCostMcents: number;
  prevUnitCostMcents: number | null;
  costIncreasePct: number | null;
  expiryDate: string | null;
}

export interface PurchasePriceChangeDto {
  id: string;
  productId: string;
  productName: string;
  presentationId: string;
  presentationName: string;
  unitsPerPack: number;
  prevPriceCents: number;
  newPriceCents: number;
}

export interface PurchaseDetailDto {
  id: string;
  supplierId: string;
  supplierName: string;
  supplierIsSystem: boolean;
  documentNumber: string | null;
  purchaseDate: string;
  totalCents: number;
  status: "COMPLETED" | "CANCELLED";
  notes: string | null;
  createdAt: string;
  cancelledAt: string | null;
  cancelReason: string | null;
  costAlertPct: number;
  items: PurchaseDetailItemDto[];
  priceChanges: PurchasePriceChangeDto[];
}

export interface BlockingBatchDto {
  batchId: string;
  productId: string;
  productName: string;
  unitSymbol: string;
  unitScale: number;
  expiryDate: string | null;
  originalQuantity: number;
  currentQuantity: number;
  nonPurchaseMovementsCount: number;
}

export interface PurchaseCancelCheckDto {
  purchaseId: string;
  supplierName: string;
  documentNumber: string | null;
  purchaseDate: string;
  totalCents: number;
  status: string;
  canCancel: boolean;
  statusReason: string | null;
  affectedProducts: string[];
  blockingBatches: BlockingBatchDto[];
}

export interface RevertedCostDto {
  productId: string;
  productName: string;
  unitSymbol: string;
  unitScale: number;
  fromUnitCostMcents: number;
  toUnitCostMcents: number | null;
}

export interface RevertedSalePriceDto {
  productId: string;
  productName: string;
  presentationId: string;
  presentationName: string;
  fromPriceCents: number;
  toPriceCents: number | null;
}

export interface CancelReviewItemDto {
  productId: string;
  productName: string;
  unitSymbol: string;
  unitScale: number;
  fromUnitCostMcents: number;
  toUnitCostMcents: number | null;
  currentBaseSalePriceCents: number | null;
}

export interface CancelPurchaseResultDto {
  purchase: PurchaseDetailDto;
  revertedCosts: RevertedCostDto[];
  revertedSalePrices: RevertedSalePriceDto[];
  review: CancelReviewItemDto[];
}

export interface AppErrorShape {
  code: string;
  message: string;
  details?: Record<string, unknown>;
}

const ERROR_FALLBACKS: Record<string, string> = {
  DRAFT_NOT_FOUND: "No se encontró el borrador de ingreso.",
  DRAFT_NOT_OPEN: "Este borrador ya fue cerrado o descartado.",
  DRAFT_EMPTY: "Agregá al menos una línea antes de cerrar el ingreso.",
  SUPPLIER_NOT_FOUND: "Seleccioná un proveedor válido para continuar.",
  SUPPLIER_DUPLICATE: "Ya existe ese proveedor. Podés seleccionarlo de la lista.",
  EXPIRY_REQUIRED: "Este producto es perecedero y requiere fecha de vencimiento.",
  EXPIRY_INVALID: "La fecha de vencimiento no es válida.",
  EXPIRY_IN_PAST: "La fecha de vencimiento debe ser posterior a hoy.",
  COST_MISMATCH:
    "Ya hay una línea con el mismo producto y vencimiento pero distinto costo.",
  PRICE_CHANGE_INVALID:
    "El cambio de precio de venta no es válido para este borrador.",
  BARCODE_DUPLICATE: "Ese código de barras ya pertenece a otro producto o presentación.",
  PRODUCT_BARCODE_EXISTS:
    "Este producto ya tiene un código de barras de unidad asignado.",
  PRESENTATION_NOT_ALLOWED_FOR_UNIT:
    "Solo los productos por unidad pueden tener presentaciones adicionales.",
  INVALID_PRESENTATION: "Los datos de la presentación no son válidos.",
  INVALID_QUANTITY: "La cantidad ingresada debe ser mayor a cero.",
  INVALID_PRICE: "El costo o precio ingresado no es válido.",
  PRESENTATION_LOCKED:
    "No se puede cambiar el factor porque esta presentación ya fue usada.",
  PERISHABLE_LOCKED:
    "No se puede cambiar si es perecedero porque el producto ya tiene lotes.",
  BASE_PRESENTATION_PROTECTED:
    "La presentación base no se puede archivar ni cambiar de factor.",
  PRODUCT_HAS_STOCK:
    "No se puede archivar el producto porque todavía tiene stock.",
  PURCHASE_NOT_CANCELLABLE:
    "La compra no se puede anular porque uno o más lotes ya tuvieron movimientos.",
  ADMIN_REQUIRED: "Esta acción requiere activar el modo administrador.",
  ADMIN_NOT_CONFIGURED:
    "Todavía no hay una clave de administrador configurada.",
  ADMIN_WRONG_PASSWORD: "Clave de administrador incorrecta.",
  ADMIN_LOCKED_OUT:
    "Demasiados intentos fallidos. Esperá unos segundos para reintentar.",
  ADJUSTMENT_EMPTY: "El ajuste masivo no modifica ningún precio vigente.",
  DB_ERROR: "Ocurrió un error al acceder a la base de datos.",
};

export function extractAppError(err: unknown): AppErrorShape {
  if (typeof err === "object" && err !== null) {
    const maybe = err as Record<string, unknown>;
    if (typeof maybe.code === "string" && typeof maybe.message === "string") {
      return {
        code: maybe.code,
        message: maybe.message,
        details:
          typeof maybe.details === "object" && maybe.details !== null
            ? (maybe.details as Record<string, unknown>)
            : undefined,
      };
    }
  }
  if (typeof err === "string") {
    try {
      const parsed = JSON.parse(err) as unknown;
      if (typeof parsed === "object" && parsed !== null) {
        return extractAppError(parsed);
      }
    } catch {
      // plain string
    }
    return { code: "UNKNOWN", message: err };
  }
  return { code: "UNKNOWN", message: String(err) };
}

export function formatBackendError(err: unknown): string {
  const parsed = extractAppError(err);
  if (parsed.message) return parsed.message;
  return ERROR_FALLBACKS[parsed.code] ?? "Error inesperado.";
}

export function toLocalAssetUrl(absPath: string | null | undefined): string | null {
  if (!absPath) return null;
  let cleaned = absPath.trim();
  if (!cleaned) return null;
  if (cleaned.startsWith("\\\\?\\UNC\\")) {
    cleaned = `\\\\${cleaned.slice(8)}`;
  } else if (cleaned.startsWith("\\\\?\\")) {
    cleaned = cleaned.slice(4);
  }
  try {
    return convertFileSrc(cleaned);
  } catch {
    return null;
  }
}

export const purchasesApi = {
  lookupBarcode: (barcode: string) =>
    invoke<LookupBarcodeResult>("lookup_barcode", { barcode }),

  presentationList: (productId: string) =>
    invoke<PresentationDto[]>("presentation_list", { productId }),

  productSearchUnitOnly: (query: string) =>
    invoke<ProductForPresentationSearchDto[]>("product_search_unit_only", {
      query,
    }),

  productSearchForBox: (query: string) =>
    invoke<ProductForPresentationSearchDto[]>("product_search_for_box", {
      query,
    }),

  unitList: () => invoke<UnitDto[]>("unit_list"),

  supplierList: () => invoke<SupplierDto[]>("supplier_list"),

  supplierCreate: (input: CreateSupplierInput) =>
    invoke<SupplierDto>("supplier_create", { input }),

  draftPeekOpen: () => invoke<DraftPurchaseDto | null>("draft_peek_open"),

  draftOpen: () => invoke<DraftPurchaseDto>("draft_open"),

  draftUpdateHeader: (draftId: string, input: UpdateDraftHeaderInput) =>
    invoke<DraftPurchaseDto>("draft_update_header", { draftId, input }),

  draftAddItem: (draftId: string, input: AddDraftItemInput) =>
    invoke<DraftPurchaseItemDto>("draft_add_item", { draftId, input }),

  draftUpdateItem: (itemId: string, input: UpdateDraftItemInput) =>
    invoke<DraftPurchaseItemDto>("draft_update_item", { itemId, input }),

  draftRemoveItem: (itemId: string) =>
    invoke<void>("draft_remove_item", { itemId }),

  draftSetPrice: (
    draftId: string,
    presentationId: string,
    priceCents: number | null,
  ) =>
    invoke<DraftPriceChangeDto[]>("draft_set_price", {
      draftId,
      presentationId,
      priceCents,
    }),

  costAlertPreview: (
    productId: string,
    presentationId: string,
    packCostCents: number,
    draftId?: string | null,
    draftPrices?: Record<string, number> | null,
  ) =>
    invoke<CostAlertPreviewDto>("cost_alert_preview", {
      productId,
      presentationId,
      packCostCents,
      draftId: draftId ?? null,
      draftPrices: draftPrices ?? null,
    }),

  draftDiscard: (draftId?: string) =>
    invoke<void>("draft_discard", { draftId: draftId ?? null }),

  purchaseFindDuplicates: (supplierId: string, documentNumber: string) =>
    invoke<DuplicatePurchaseDto[]>("purchase_find_duplicates", {
      supplierId,
      documentNumber,
    }),

  purchaseConfirm: (draftId: string, documentNumber?: string | null) =>
    invoke<PurchaseConfirmResultDto>("purchase_confirm", {
      draftId,
      documentNumber: documentNumber ?? null,
    }),

  purchaseList: (filter: PurchaseListFilter) =>
    invoke<PurchaseListResultDto>("purchase_list", { filter }),

  purchaseGet: (purchaseId: string) =>
    invoke<PurchaseDetailDto>("purchase_get", { purchaseId }),

  purchaseCancelCheck: (purchaseId: string) =>
    invoke<PurchaseCancelCheckDto>("purchase_cancel_check", { purchaseId }),

  purchaseCancel: (purchaseId: string, reason: string) =>
    invoke<CancelPurchaseResultDto>("purchase_cancel", { purchaseId, reason }),
};
