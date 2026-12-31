import type { SaleFullDetailDto } from "../../features/sales/api/salesApi";

export const PRINT_RECEIPT_EVENT = "mstocker:print-receipt";

export type PrintReceiptPayload =
  | { saleId: string; detail?: undefined }
  | { detail: SaleFullDetailDto; saleId?: undefined };

export function requestPrintSaleReceipt(saleId: string): void {
  window.dispatchEvent(
    new CustomEvent<PrintReceiptPayload>(PRINT_RECEIPT_EVENT, {
      detail: { saleId },
    }),
  );
}

export function requestPrintSaleDetail(detail: SaleFullDetailDto): void {
  window.dispatchEvent(
    new CustomEvent<PrintReceiptPayload>(PRINT_RECEIPT_EVENT, {
      detail: { detail },
    }),
  );
}
