import { invoke } from "@tauri-apps/api/core";

export interface FinanceFilter {
  dateFrom?: string | null;
  dateTo?: string | null;
}

export interface FinancePnlDto {
  salesCount: number;
  cancelledSalesCount: number;
  returnsCount: number;
  averageTicketCents: number;
  grossSalesCents: number;
  refundsCents: number;
  netSalesCents: number;
  grossCogsCents: number;
  restockedReturnsCostCents: number;
  netCogsCents: number;
  grossProfitCents: number;
  grossMarginPct: number | null;
  wasteExpiredCents: number;
  wasteDamagedCents: number;
  totalWasteCents: number;
  returnDiscardCostCents: number;
  adjustmentsNetCents: number;
  operatingResultCents: number;
  purchasesCount: number;
  purchasesTotalCents: number;
  currentInventoryValuationCents: number;
}

export interface FinanceDailyPointDto {
  date: string;
  salesCount: number;
  netSalesCents: number;
  netCogsCents: number;
  grossProfitCents: number;
  wasteCents: number;
}

export interface FinanceProductRankDto {
  productId: string;
  productName: string;
  productBrand: string | null;
  unitSymbol: string;
  unitScale: number;
  quantitySold: number;
  revenueCents: number;
  cogsCents: number;
  profitCents: number;
  marginPct: number | null;
}

export interface FinanceWasteItemDto {
  productId: string;
  productName: string;
  unitSymbol: string;
  unitScale: number;
  expiredQty: number;
  expiredCostCents: number;
  damagedQty: number;
  damagedCostCents: number;
  totalWasteCostCents: number;
}

export interface FinanceSupplierSpendDto {
  supplierId: string;
  supplierName: string;
  purchasesCount: number;
  totalCents: number;
}

export interface FinanceOverviewDto {
  pnl: FinancePnlDto;
  dailySeries: FinanceDailyPointDto[];
  productProfitability: FinanceProductRankDto[];
  wasteByProduct: FinanceWasteItemDto[];
  purchasesBySupplier: FinanceSupplierSpendDto[];
}

export const financeApi = {
  financeOverview: (filter: FinanceFilter = {}) =>
    invoke<FinanceOverviewDto>("finance_overview", { filter }),
};
