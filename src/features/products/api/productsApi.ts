import { invoke } from "@tauri-apps/api/core";
import type { PresentationDto } from "../../purchases/api/purchasesApi";

export type MarginStatus = "NEGATIVE" | "LOW" | "OK";

export type ProductStockFilter =
  | "ALL"
  | "LOW_STOCK"
  | "OUT_OF_STOCK"
  | "PERISHABLE"
  | "EXPIRING_SOON";

export type ProductSortOption =
  | "NAME_ASC"
  | "NAME_DESC"
  | "STOCK_ASC"
  | "STOCK_DESC"
  | "PRICE_ASC"
  | "PRICE_DESC"
  | "MARGIN_ASC"
  | "MARGIN_DESC";

export interface ProductListFilter {
  query?: string | null;
  stockFilter?: ProductStockFilter;
  sort?: ProductSortOption;
  page?: number;
  pageSize?: number;
}

export interface ProductPresentationListDto {
  id: string;
  name: string;
  unitsPerPack: number;
  barcode: string | null;
  isBase: boolean;
  salePriceCents: number | null;
  // Financial fields are omitted by backend when admin mode is locked
  costCents?: number;
  marginPct?: number;
  marginStatus?: MarginStatus;
}

export interface ProductListItemDto {
  id: string;
  name: string;
  brand: string | null;
  barcode: string | null;
  unitId: string;
  unitCode: string;
  unitSymbol: string;
  unitScale: number;
  isPerishable: boolean;
  minStock: number;
  stockQuantity: number;
  baseSalePriceCents: number | null;
  presentationsCount: number;
  imagePreviewPath: string | null;
  isLowStock: boolean;
  isOutOfStock: boolean;
  isExpiringSoon: boolean;
  nearestExpiryDate: string | null;
  matchedPresentationId: string | null;
  presentations: ProductPresentationListDto[];
  // Financial fields are omitted by backend when admin mode is locked
  baseCostCents?: number;
  baseMarginPct?: number;
  baseMarginStatus?: MarginStatus;
  costIsEstimated?: boolean;
}

export interface ProductListResultDto {
  items: ProductListItemDto[];
  totalCount: number;
  page: number;
  pageSize: number;
  matchedPresentationId: string | null;
  expiryAlertDays: number;
  lowMarginPct?: number;
}

export interface SalePriceHistoryDto {
  id: string;
  priceCents: number;
  startDate: string;
  endDate: string | null;
  purchaseId: string | null;
  purchaseDate: string | null;
  documentNumber: string | null;
  adjustmentId: string | null;
  adjustmentDescription: string | null;
  originKind: "INITIAL" | "PURCHASE" | "MANUAL" | "BULK";
}

export interface ProductPresentationDetailDto {
  id: string;
  productId: string;
  name: string;
  unitsPerPack: number;
  barcode: string | null;
  isBase: boolean;
  salePriceCents: number | null;
  isUsed: boolean;
  salePriceHistory: SalePriceHistoryDto[];
  costCents?: number;
  marginPct?: number;
  marginStatus?: MarginStatus;
}

export interface ProductBatchDto {
  id: string;
  expiryDate: string | null;
  quantity: number;
  unitCostMcents?: number;
  receivedAt: string;
}

export interface ProductCostHistoryDto {
  id: string;
  unitCostMcents: number;
  startDate: string;
  endDate: string | null;
  purchaseId: string | null;
  purchaseDate: string | null;
  documentNumber: string | null;
  supplierName: string | null;
  isSystemSupplier: boolean;
}

export interface ProductDetailDto {
  id: string;
  name: string;
  brand: string | null;
  description: string | null;
  barcode: string | null;
  unitId: string;
  unitCode: string;
  unitName: string;
  unitSymbol: string;
  unitScale: number;
  isPerishable: boolean;
  minStock: number;
  stockQuantity: number;
  imagePreviewPath: string | null;
  hasStockMovements: boolean;
  hasBatches: boolean;
  canEditUnit: boolean;
  canEditPerishable: boolean;
  canArchive: boolean;
  presentations: ProductPresentationDetailDto[];
  batches: ProductBatchDto[];
  unitCostMcents?: number;
  costIsEstimated?: boolean;
  lowMarginPct?: number;
  costHistory?: ProductCostHistoryDto[];
}

export interface UpdateProductInput {
  name: string;
  brand: string | null;
  description: string | null;
  minStock: number;
  barcode: string | null;
  unitId: string;
  isPerishable: boolean;
}

export interface CreatePresentationInput {
  productId: string;
  name: string;
  unitsPerPack: number;
  barcode: string | null;
  salePriceCents: number;
}

export interface UpdatePresentationInput {
  name: string;
  unitsPerPack: number;
  barcode: string | null;
  salePriceCents: number;
}

export interface PriceUpdateResultDto {
  presentationId: string;
  productId: string;
  priceCents: number;
  previousPriceCents: number | null;
  changed: boolean;
  costCents?: number;
  marginPct?: number;
  marginStatus?: MarginStatus;
  belowCostWarning?: boolean;
}

export interface BulkScopeInput {
  mode: "FILTER" | "SELECTED";
  filter: ProductListFilter | null;
  productIds: string[] | null;
  presentationFilter: "ALL" | "BASE_ONLY" | "BOXES_ONLY";
}

export interface RoundingInput {
  stepCents: 0 | 100 | 1000 | 5000 | 10000;
  direction: "NEAREST" | "UP";
}

export interface PriceWarningDto {
  code: "BOX_PRICIER" | "BELOW_COST";
  presentationId: string;
  presentationName: string;
  message: string;
}

export interface PriceCheckResultDto {
  warnings: PriceWarningDto[];
}

export interface PriceAdjustPreviewRowDto {
  productId: string;
  productName: string;
  brand: string | null;
  presentationId: string;
  presentationName: string;
  isBase: boolean;
  unitsPerPack: number;
  currentPriceCents: number;
  newPriceCents: number;
  diffCents: number;
  unchanged: boolean;
  costCents: number | null;
  belowCost: boolean;
  boxPricier: boolean;
}

export interface PriceAdjustOmittedDto {
  productId: string;
  productName: string;
  presentationId: string;
  presentationName: string;
  reason: string;
}

export interface PriceAdjustPreviewDto {
  description: string;
  roundingCode: string;
  scopeSummary: string;
  rows: PriceAdjustPreviewRowDto[];
  omitted: PriceAdjustOmittedDto[];
  totalEvaluated: number;
  affectedCount: number;
  unchangedCount: number;
  belowCostCount: number;
  boxPricierCount: number;
}

export interface PriceAdjustmentSummaryDto {
  id: string;
  createdAt: string;
  description: string;
  percent: number;
  rounding: string;
  scopeSummary: string | null;
  affectedCount: number;
  undoneAt: string | null;
}

export interface PriceAdjustUndoResultDto {
  adjustment: PriceAdjustmentSummaryDto;
  revertedCount: number;
  skippedCount: number;
}

export const productsApi = {
  productList: (filter: ProductListFilter = {}) =>
    invoke<ProductListResultDto>("product_list", { filter }),

  productGet: (productId: string) =>
    invoke<ProductDetailDto>("product_get", { productId }),

  productCostHistory: (productId: string) =>
    invoke<ProductCostHistoryDto[]>("product_cost_history", { productId }),

  productUpdate: (productId: string, input: UpdateProductInput) =>
    invoke<ProductDetailDto>("product_update", { productId, input }),

  productArchive: (productId: string) =>
    invoke<void>("product_archive", { productId }),

  priceCheck: (
    productId: string,
    prices: Record<string, number>,
    context: "INGRESO" | "PRODUCTOS",
  ) =>
    invoke<PriceCheckResultDto>("price_check", {
      productId,
      prices,
      context,
    }),

  priceUpdate: (presentationId: string, priceCents: number) =>
    invoke<PriceUpdateResultDto>("price_update", {
      presentationId,
      priceCents,
    }),

  priceAdjustPreview: (
    scope: BulkScopeInput,
    percent: number,
    rounding: RoundingInput,
  ) =>
    invoke<PriceAdjustPreviewDto>("price_adjust_preview", {
      scope,
      percent,
      rounding,
    }),

  priceAdjustApply: (
    scope: BulkScopeInput,
    percent: number,
    rounding: RoundingInput,
  ) =>
    invoke<PriceAdjustmentSummaryDto>("price_adjust_apply", {
      scope,
      percent,
      rounding,
    }),

  priceAdjustList: () =>
    invoke<PriceAdjustmentSummaryDto[]>("price_adjust_list"),

  priceAdjustUndo: (adjustmentId: string) =>
    invoke<PriceAdjustUndoResultDto>("price_adjust_undo", { adjustmentId }),

  presentationCreate: (input: CreatePresentationInput) =>
    invoke<PresentationDto>("presentation_create", { input }),

  presentationUpdate: (
    presentationId: string,
    input: UpdatePresentationInput,
  ) =>
    invoke<PresentationDto>("presentation_update", { presentationId, input }),

  presentationArchive: (presentationId: string) =>
    invoke<void>("presentation_archive", { presentationId }),
};
