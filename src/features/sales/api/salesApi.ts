import { invoke } from "@tauri-apps/api/core";

export interface SalesScannerOptionDto {
  id: string;
  name: string;
  code: string;
  isDeleted: boolean;
}

export type SalesStatusFilter =
  | "ALL"
  | "COMPLETED"
  | "WITH_RETURNS"
  | "CANCELLED";

export interface SalesListFilter {
  query?: string | null;
  scannerId?: string | null;
  status?: SalesStatusFilter;
  dateFrom?: string | null;
  dateTo?: string | null;
  page?: number;
  pageSize?: number;
}

export interface SaleListItemSummaryDto {
  productName: string;
  presentationName: string;
  unitsPerPack: number;
  packCount: number;
  quantity: number;
  unitSymbol: string;
  unitScale: number;
  chargedPriceCents: number;
}

export interface SaleListItemDto {
  id: string;
  scannerId: string;
  scannerName: string;
  totalCents: number;
  refundedCents: number;
  netTotalCents: number;
  status: "COMPLETED" | "CANCELLED" | string;
  createdAt: string;
  cancelledAt: string | null;
  itemCount: number;
  hasReturns: boolean;
  isReplacementSale: boolean;
  itemsSummary: SaleListItemSummaryDto[];
  costCents?: number;
  profitCents?: number;
  marginPct?: number;
}

export interface SalesPeriodSummaryDto {
  totalSalesCount: number;
  completedCount: number;
  cancelledCount: number;
  withReturnsCount: number;
  grossSalesCents: number;
  totalRefundedCents: number;
  netSalesCents: number;
  averageTicketCents: number;
  totalCostCents?: number;
  grossProfitCents?: number;
  grossMarginPct?: number;
}

export interface SalesListResultDto {
  items: SaleListItemDto[];
  summary: SalesPeriodSummaryDto;
  totalCount: number;
  page: number;
  pageSize: number;
}

export interface SaleItemBatchSliceDto {
  batchId: string;
  expiryDate: string | null;
  quantity: number;
  unitCostCents?: number;
  sliceCostCents?: number;
}

export interface SaleFullDetailItemDto {
  id: string;
  productId: string;
  productName: string;
  productBrand: string | null;
  productBarcode: string | null;
  presentationId: string;
  presentationName: string;
  unitsPerPack: number;
  packCount: number;
  unitCode: string;
  unitSymbol: string;
  unitScale: number;
  quantity: number;
  returnedQuantity: number;
  listPriceCents: number;
  chargedPriceCents: number;
  subtotalCents: number;
  hasPriceOverride: boolean;
  batches: SaleItemBatchSliceDto[];
  costCents?: number;
  profitCents?: number;
  marginPct?: number;
}

export interface SaleFullReturnItemDto {
  id: string;
  saleItemId: string;
  productName: string;
  unitSymbol: string;
  unitScale: number;
  batchExpiryDate: string | null;
  quantity: number;
  reason: string;
  destination: string;
  refundCents: number;
}

export interface SaleFullReturnDto {
  id: string;
  replacementSaleId: string | null;
  scannerName: string;
  note: string | null;
  createdAt: string;
  totalRefundCents: number;
  items: SaleFullReturnItemDto[];
}

export interface SaleFullDetailDto {
  id: string;
  scannerId: string;
  scannerName: string;
  totalCents: number;
  refundedCents: number;
  netTotalCents: number;
  status: "COMPLETED" | "CANCELLED" | string;
  createdAt: string;
  cancelledAt: string | null;
  replacedFromSaleId: string | null;
  hasReturns: boolean;
  items: SaleFullDetailItemDto[];
  returns: SaleFullReturnDto[];
  totalCostCents?: number;
  profitCents?: number;
  marginPct?: number;
}

export const salesApi = {
  salesListScanners: () =>
    invoke<SalesScannerOptionDto[]>("sales_list_scanners"),

  salesList: (filter: SalesListFilter = {}) =>
    invoke<SalesListResultDto>("sales_list", { filter }),

  salesGetDetail: (saleId: string) =>
    invoke<SaleFullDetailDto>("sales_get_detail", { saleId }),
};
