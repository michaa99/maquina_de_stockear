import { invoke } from "@tauri-apps/api/core";

export interface InventorySummaryDto {
  totalProducts: number;
  productsWithStock: number;
  lowStockCount: number;
  outOfStockCount: number;
  expiredBatchesCount: number;
  expiringSoonBatchesCount: number;
  expiryAlertDays: number;
  hasOpenStockCount: boolean;
  openStockCountId: string | null;
  totalValuationCents?: number;
}

export interface InventoryPresentationMiniDto {
  id: string;
  name: string;
  unitsPerPack: number;
  isBase: boolean;
}

export interface InventoryBatchDto {
  id: string;
  productId: string;
  expiryDate: string | null;
  quantity: number;
  receivedAt: string;
  daysUntilExpiry: number | null;
  isExpired: boolean;
  isExpiringSoon: boolean;
  sourceKind: "PURCHASE" | "MANUAL" | string;
  unitCostMcents?: number;
  unitCostCents?: number;
  valuationCents?: number;
}

export interface InventoryStockItemDto {
  productId: string;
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
  activeBatchesCount: number;
  isLowStock: boolean;
  isOutOfStock: boolean;
  hasExpiredBatch: boolean;
  hasExpiringSoonBatch: boolean;
  nearestExpiryDate: string | null;
  imagePreviewPath: string | null;
  presentations: InventoryPresentationMiniDto[];
  batches: InventoryBatchDto[];
  valuationCents?: number;
  lastUnitCostCents?: number;
}

export type InventoryStockFilterKey =
  | "ALL"
  | "WITH_STOCK"
  | "LOW_STOCK"
  | "OUT_OF_STOCK"
  | "EXPIRED"
  | "EXPIRING_SOON";

export type InventoryStockSortKey =
  | "NAME_ASC"
  | "NAME_DESC"
  | "STOCK_ASC"
  | "STOCK_DESC"
  | "EXPIRY_ASC";

export interface InventoryStockListFilter {
  query?: string | null;
  filter?: InventoryStockFilterKey;
  sort?: InventoryStockSortKey;
  page?: number;
  pageSize?: number;
}

export interface InventoryStockListResultDto {
  items: InventoryStockItemDto[];
  totalCount: number;
  page: number;
  pageSize: number;
  expiryAlertDays: number;
}

export type InventoryBatchActionKind =
  | "WASTE_EXPIRED"
  | "WASTE_DAMAGED"
  | "MANUAL_ADJUSTMENT";

export interface InventoryBatchActionInput {
  batchId: string;
  kind: InventoryBatchActionKind;
  quantity?: number | null;
  newQuantity?: number | null;
  note?: string | null;
}

export interface InventoryAddManualBatchInput {
  productId: string;
  quantity: number;
  expiryDate?: string | null;
  unitCostCents?: number | null;
  note: string;
}

export interface InventorySetMinStockInput {
  productId: string;
  minStock: number;
}

export interface StockMovementFilter {
  query?: string | null;
  productId?: string | null;
  reason?: string | null;
  dateFrom?: string | null;
  dateTo?: string | null;
  page?: number;
  pageSize?: number;
}

export interface StockMovementDto {
  id: string;
  productId: string;
  productName: string;
  productBrand: string | null;
  productBarcode: string | null;
  unitSymbol: string;
  unitScale: number;
  batchId: string;
  batchExpiryDate: string | null;
  quantityDelta: number;
  reason: string;
  scannerName: string | null;
  referenceType: string | null;
  referenceId: string | null;
  note: string | null;
  createdAt: string;
  costImpactCents?: number;
}

export interface StockMovementListResultDto {
  items: StockMovementDto[];
  totalCount: number;
  page: number;
  pageSize: number;
}

export interface StockCountItemDto {
  id: string;
  countId: string;
  batchId: string;
  productId: string;
  productName: string;
  productBrand: string | null;
  productBarcode: string | null;
  unitSymbol: string;
  unitScale: number;
  expiryDate: string | null;
  expectedQty: number;
  currentQty: number;
  countedQty: number;
  diffQty: number;
  stockChangedSinceSnapshot: boolean;
  diffCostCents?: number;
}

export interface StockCountDetailDto {
  id: string;
  status: "OPEN" | "CLOSED" | "CANCELLED" | string;
  note: string | null;
  startedAt: string;
  closedAt: string | null;
  totalItems: number;
  itemsWithDiff: number;
  surplusItems: number;
  shortageItems: number;
  netDiffCostCents?: number;
  items: StockCountItemDto[];
}

export interface StockCountSummaryDto {
  id: string;
  status: "OPEN" | "CLOSED" | "CANCELLED" | string;
  note: string | null;
  startedAt: string;
  closedAt: string | null;
  totalItems: number;
  itemsWithDiff: number;
  netDiffCostCents?: number;
}

export interface StockCountScanResultDto {
  detail: StockCountDetailDto;
  matchedProductId: string;
  matchedProductName: string;
}

export const inventoryApi = {
  inventorySummary: () =>
    invoke<InventorySummaryDto>("inventory_summary"),

  inventoryStockList: (filter: InventoryStockListFilter = {}) =>
    invoke<InventoryStockListResultDto>("inventory_stock_list", { filter }),

  inventoryBatchAction: (input: InventoryBatchActionInput) =>
    invoke<void>("inventory_batch_action", { input }),

  inventoryAddManualBatch: (input: InventoryAddManualBatchInput) =>
    invoke<string>("inventory_add_manual_batch", { input }),

  inventorySetMinStock: (input: InventorySetMinStockInput) =>
    invoke<void>("inventory_set_min_stock", { input }),

  inventoryMovementList: (filter: StockMovementFilter = {}) =>
    invoke<StockMovementListResultDto>("inventory_movement_list", { filter }),

  stockCountGetOpen: () =>
    invoke<StockCountDetailDto | null>("stock_count_get_open"),

  stockCountOpen: (input: { scope: "ALL_WITH_STOCK" | "EMPTY"; note?: string | null }) =>
    invoke<StockCountDetailDto>("stock_count_open", { input }),

  stockCountAddProduct: (input: { countId: string; productId: string }) =>
    invoke<StockCountDetailDto>("stock_count_add_product", { input }),

  stockCountScanBarcode: (input: { countId: string; barcode: string }) =>
    invoke<StockCountScanResultDto>("stock_count_scan_barcode", { input }),

  stockCountSetItem: (input: { countId: string; batchId: string; countedQty: number }) =>
    invoke<StockCountDetailDto>("stock_count_set_item", { input }),

  stockCountRemoveItem: (input: { countId: string; batchId: string }) =>
    invoke<StockCountDetailDto>("stock_count_remove_item", { input }),

  stockCountUpdateNote: (input: { countId: string; note?: string | null }) =>
    invoke<StockCountDetailDto>("stock_count_update_note", { input }),

  stockCountClose: (input: { countId: string; note?: string | null }) =>
    invoke<StockCountDetailDto>("stock_count_close", { input }),

  stockCountCancel: (input: { countId: string }) =>
    invoke<StockCountDetailDto>("stock_count_cancel", { input }),

  stockCountList: () =>
    invoke<StockCountSummaryDto[]>("stock_count_list"),

  stockCountGet: (countId: string) =>
    invoke<StockCountDetailDto>("stock_count_get", { countId }),
};
