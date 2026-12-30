import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import type {
  ActiveCart,
  AppConfigSummary,
  CheckoutResult,
  CreateSaleReturnInput,
  CreateSaleReturnResult,
  DetectedUsbDevice,
  ExpiringBatch,
  ProductSearch,
  SaleDetail,
  Scanner,
  TodaySale,
} from "../types/domain";

export const api = {
  getAppConfigSummary: () =>
    invoke<AppConfigSummary>("get_app_config_summary"),

  setExpiryAlertDays: (days: number) =>
    invoke<number>("set_expiry_alert_days", { days }),

  getExpiringBatches: (days?: number) =>
    invoke<ExpiringBatch[]>("get_expiring_batches", { days: days ?? null }),

  writeOffExpiredBatch: (params: {
    batchId: string;
    quantity?: number;
    scannerId?: string;
    note?: string;
  }) =>
    invoke<void>("write_off_expired_batch", {
      batchId: params.batchId,
      quantity: params.quantity ?? null,
      scannerId: params.scannerId ?? null,
      note: params.note ?? null,
    }),

  listScanners: () => invoke<Scanner[]>("list_scanners"),

  createScanner: (name: string, code: string) =>
    invoke<Scanner>("create_scanner", { name, code }),

  unlinkScanner: (scannerId: string) =>
    invoke<void>("unlink_scanner", { scannerId }),

  listDetectedUsbScanners: () =>
    invoke<DetectedUsbDevice[]>("list_detected_usb_scanners"),

  refreshUsbScanners: () => invoke<number>("refresh_usb_scanners"),

  setScannerPairingMode: (enabled: boolean) =>
    invoke<void>("set_scanner_pairing_mode", { enabled }),

  searchProductsForSale: (query: string) =>
    invoke<ProductSearch[]>("search_products_for_sale", { query }),

  getActiveCarts: () => invoke<ActiveCart[]>("get_active_carts"),

  cartScanBarcode: (scannerId: string, barcode: string, quantity?: number) =>
    invoke<void>("cart_scan_barcode", {
      scannerId,
      barcode,
      quantity: quantity ?? null,
    }),

  cartAddProduct: (
    scannerId: string,
    productId: string,
    quantity?: number,
    presentationId?: string | null,
  ) =>
    invoke<void>("cart_add_product", {
      scannerId,
      productId,
      quantity: quantity ?? null,
      presentationId: presentationId ?? null,
    }),

  cartUpdateItem: (
    scannerId: string,
    productId: string,
    quantity: number,
    chargedPriceCents?: number | null,
    presentationId?: string | null,
  ) =>
    invoke<void>("cart_update_item", {
      scannerId,
      productId,
      quantity,
      chargedPriceCents: chargedPriceCents ?? null,
      presentationId: presentationId ?? null,
    }),

  cartChangeItemPresentation: (
    scannerId: string,
    fromPresentationId: string,
    toPresentationId: string,
  ) =>
    invoke<void>("cart_change_item_presentation", {
      scannerId,
      fromPresentationId,
      toPresentationId,
    }),

  cartRemoveItem: (
    scannerId: string,
    productId: string,
    presentationId?: string | null,
  ) =>
    invoke<void>("cart_remove_item", {
      scannerId,
      productId,
      presentationId: presentationId ?? null,
    }),

  cartCancel: (scannerId: string) =>
    invoke<void>("cart_cancel", { scannerId }),

  cartCheckout: (scannerId: string) =>
    invoke<CheckoutResult>("cart_checkout", { scannerId }),

  getTodaySales: () => invoke<TodaySale[]>("get_today_sales"),

  getSaleDetail: (saleId: string) =>
    invoke<SaleDetail>("get_sale_detail", { saleId }),

  cancelSale: (saleId: string, note?: string) =>
    invoke<void>("cancel_sale", { saleId, note: note ?? null }),

  createSaleReturn: (input: CreateSaleReturnInput) =>
    invoke<CreateSaleReturnResult>("create_sale_return", { input }),

  seedDemoData: () => invoke<void>("seed_demo_data"),
};

const moneyFormatter = new Intl.NumberFormat("es-AR", {
  style: "currency",
  currency: "ARS",
  minimumFractionDigits: 2,
});

export function toLocalAssetUrl(
  absPath: string | null | undefined,
): string | null {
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

export function formatCents(cents: number): string {
  return moneyFormatter.format(cents / 100);
}

export function formatQty(qty: number, scale: number, symbol: string): string {
  if (scale <= 1) {
    return `${qty} ${symbol}`;
  }
  const value = qty / scale;
  const formatted = Number.isInteger(value)
    ? String(value)
    : value.toFixed(3).replace(/\.?0+$/, "");
  return `${formatted} ${symbol}`;
}

export function computeLineTotalCents(
  quantity: number,
  unitPriceCents: number,
  unitScale: number,
): number {
  const scale = Math.max(1, unitScale);
  return Math.round((quantity * unitPriceCents) / scale);
}

/**
 * Exact sale line total in cents:
 * - For `unitScale <= 1` (unit/box/pack): `packCount * chargedPriceCents`.
 * - For `unitScale > 1` (kg/liter): scales `quantityBase` by `unitScale`.
 */
export function computeSaleLineTotalCents(
  packCount: number,
  quantityBase: number,
  chargedPriceCents: number,
  unitScale: number,
): number {
  if (unitScale > 1) {
    return computeLineTotalCents(quantityBase, chargedPriceCents, unitScale);
  }
  return Math.round(packCount * chargedPriceCents);
}

/**
 * Computes proportional refund in cents when returning base units from a sold presentation
 * (e.g., returning 3 loose units out of a box of 12 sold at $10.000 -> $2.500).
 */
export function computeProportionalRefundCents(
  returnedBaseQty: number,
  chargedPriceCents: number,
  unitsPerPack: number,
  unitScale: number,
): number {
  const denom = Math.max(1, unitsPerPack) * Math.max(1, unitScale);
  return Math.round((returnedBaseQty * chargedPriceCents) / denom);
}

export function formatLocalTime(isoUtc: string): string {
  const d = new Date(isoUtc);
  if (Number.isNaN(d.getTime())) return isoUtc;
  return d.toLocaleTimeString("es-AR", {
    hour: "2-digit",
    minute: "2-digit",
  });
}

export function formatExpiryRelative(
  expiryDate: string,
  daysUntilExpiry: number,
): string {
  if (daysUntilExpiry < 0) {
    const abs = Math.abs(daysUntilExpiry);
    return `Venció hace ${abs} ${abs === 1 ? "día" : "días"} (${expiryDate})`;
  }
  if (daysUntilExpiry === 0) {
    return `Vence hoy (${expiryDate})`;
  }
  if (daysUntilExpiry === 1) {
    return `Vence mañana (${expiryDate})`;
  }
  return `Vence en ${daysUntilExpiry} días (${expiryDate})`;
}
