export type NavSection =
  | "inicio"
  | "productos"
  | "inventario"
  | "compras"
  | "ventas"
  | "finanzas"
  | "configuracion";

export interface AppConfigSummary {
  businessName: string | null;
  expiryAlertDays: number;
  hasAdminPassword: boolean;
}

export interface ExpiringBatch {
  batchId: string;
  productId: string;
  productName: string;
  barcode: string | null;
  unitCode: string;
  unitSymbol: string;
  unitScale: number;
  expiryDate: string;
  quantity: number;
  daysUntilExpiry: number;
  isExpired: boolean;
}

export interface Scanner {
  id: string;
  name: string;
  code: string;
  createdAt: string;
}

export interface SalePresentation {
  id: string;
  name: string;
  unitsPerPack: number;
  barcode: string | null;
  isBase: boolean;
  salePriceCents: number | null;
}

export interface ProductSearch {
  id: string;
  name: string;
  brand?: string | null;
  barcode: string | null;
  sku: string | null;
  unitCode: string;
  unitSymbol: string;
  unitScale: number;
  isPerishable: boolean;
  salePriceCents: number | null;
  stockQuantity: number;
  imagePreviewPath?: string | null;
  presentations: SalePresentation[];
}

export interface CartItem {
  productId: string;
  productName: string;
  presentationId: string;
  presentationName: string;
  unitsPerPack: number;
  isBasePresentation: boolean;
  packCount: number;
  barcode: string | null;
  sku: string | null;
  unitCode: string;
  unitSymbol: string;
  unitScale: number;
  quantity: number;
  listPriceCents: number;
  chargedPriceCents: number;
  subtotalCents: number;
  availableStock: number;
  imagePreviewPath?: string | null;
  availablePresentations: SalePresentation[];
}

export interface ActiveCart {
  scannerId: string;
  scannerName: string;
  scannerCode: string;
  connected: boolean;
  items: CartItem[];
  totalCents: number;
  totalItems: number;
}

export interface DetectedUsbDevice {
  deviceCode: string;
  vid: string | null;
  pid: string | null;
  instanceId: string;
  manufacturer: string | null;
  productName: string | null;
  serialNumber: string | null;
  likelyScanner: boolean;
  deviceKindLabel: string;
  displayLabel: string;
  alreadyLinked: boolean;
  linkedScannerId: string | null;
  linkedScannerName: string | null;
}

export interface UsbDeviceArrivedEvent {
  deviceCode: string;
  vid: string | null;
  pid: string | null;
  instanceId: string;
  manufacturer: string | null;
  productName: string | null;
  serialNumber: string | null;
  likelyScanner: boolean;
  deviceKindLabel: string;
  displayLabel: string;
}

export interface ScanFeedbackEvent {
  scannerId: string;
  scannerName: string;
  code: string;
  ok: boolean;
  message: string;
}

export interface PairingDetectedEvent {
  deviceCode: string;
  vid: string | null;
  pid: string | null;
  scannedSample: string;
}

export interface CheckoutResult {
  saleId: string;
  totalCents: number;
  createdAt: string;
}

export interface TodaySaleItemSummary {
  productName: string;
  presentationName: string;
  unitsPerPack: number;
  packCount: number;
  quantity: number;
  unitSymbol: string;
  unitScale: number;
  chargedPriceCents: number;
}

export interface TodaySale {
  id: string;
  scannerId: string;
  scannerName: string;
  totalCents: number;
  status: "COMPLETED" | "CANCELLED";
  createdAt: string;
  cancelledAt: string | null;
  itemCount: number;
  hasReturns: boolean;
  itemsSummary: TodaySaleItemSummary[];
}

export interface SaleDetailItem {
  id: string;
  productId: string;
  productName: string;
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
}

export interface SaleReturnSummary {
  id: string;
  replacementSaleId: string | null;
  scannerName: string;
  note: string | null;
  createdAt: string;
  totalRefundCents: number;
}

export interface SaleDetail {
  id: string;
  scannerId: string;
  scannerName: string;
  totalCents: number;
  status: "COMPLETED" | "CANCELLED";
  createdAt: string;
  cancelledAt: string | null;
  items: SaleDetailItem[];
  returns: SaleReturnSummary[];
}

export type ReturnReason = "EXCHANGE" | "EXPIRED" | "DAMAGED" | "OTHER";
export type ReturnDestination = "RESTOCK" | "DISCARD";

export interface ReturnItemInput {
  saleItemId: string;
  quantity: number;
  reason: ReturnReason;
  destination: ReturnDestination;
  refundCents: number;
}

export interface SaleItemInput {
  productId: string;
  presentationId?: string | null;
  packCount?: number | null;
  quantity: number;
  chargedPriceCents?: number | null;
}

export interface CreateSaleReturnInput {
  saleId: string;
  scannerId: string;
  note: string | null;
  items: ReturnItemInput[];
  replacementItems: SaleItemInput[];
}

export interface CreateSaleReturnResult {
  returnId: string;
  replacementSaleId: string | null;
  replacementTotalCents: number;
  totalRefundCents: number;
}
