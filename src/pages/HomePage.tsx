import { useCallback, useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import {
  CheckCircleIcon,
  ExclamationTriangleIcon,
  PrinterIcon,
  SparklesIcon,
  XMarkIcon,
} from "@heroicons/react/24/outline";
import { api, formatCents } from "../api/tauri";
import { ExpiringModal } from "../components/ExpiringPanel";
import { LinkScannerModal } from "../components/LinkScannerModal";
import { ReturnExchangeModal } from "../components/ReturnExchangeModal";
import { ScannerCartsSection } from "../components/ScannerCartsSection";
import { TodaySalesSection } from "../components/TodaySalesSection";
import {
  AlertDialog,
  parseScannerAlertMessage,
} from "../shared/components/AlertDialog";
import { requestPrintSaleReceipt } from "../shared/utils/printReceipt";
import type {
  ActiveCart,
  AppConfigSummary,
  CreateSaleReturnInput,
  ExpiringBatch,
  ScanFeedbackEvent,
  Scanner,
  TodaySale,
  UsbDeviceArrivedEvent,
} from "../types/domain";

interface HomePageProps {
  config: AppConfigSummary;
  onConfigUpdated: () => Promise<void>;
  onGoToAllSales: () => void;
}

export function HomePage({
  config,
  onConfigUpdated,
  onGoToAllSales,
}: HomePageProps) {
  const [carts, setCarts] = useState<ActiveCart[]>([]);
  const [expiring, setExpiring] = useState<ExpiringBatch[]>([]);
  const [todaySales, setTodaySales] = useState<TodaySale[]>([]);
  const [scanners, setScanners] = useState<Scanner[]>([]);
  const [loading, setLoading] = useState(true);

  const [busyScannerId, setBusyScannerId] = useState<string | null>(null);
  const [busyBatchId, setBusyBatchId] = useState<string | null>(null);
  const [busySaleId, setBusySaleId] = useState<string | null>(null);
  const [seedingDemo, setSeedingDemo] = useState(false);

  const [linkModalOpen, setLinkModalOpen] = useState(false);
  const [arrivedDevice, setArrivedDevice] =
    useState<UsbDeviceArrivedEvent | null>(null);
  const [activatingArrived, setActivatingArrived] = useState(false);
  const [returnSaleId, setReturnSaleId] = useState<string | null>(null);
  const [expiringModalOpen, setExpiringModalOpen] = useState(false);
  const [expiringBannerDismissed, setExpiringBannerDismissed] = useState(false);
  const [successFeedback, setSuccessFeedback] = useState<{
    id: number;
    text: string;
    saleId?: string;
  } | null>(null);
  const [errorAlert, setErrorAlert] = useState<string | null>(null);

  const expiredCount = expiring.filter((b) => b.isExpired).length;
  const soonCount = expiring.length - expiredCount;

  const refreshAll = useCallback(async () => {
    const [nextCarts, nextExpiring, nextSales, nextScanners] = await Promise.all(
      [
        api.getActiveCarts(),
        api.getExpiringBatches(),
        api.getTodaySales(),
        api.listScanners(),
      ],
    );
    setCarts(nextCarts);
    setExpiring(nextExpiring);
    setTodaySales(nextSales);
    setScanners(nextScanners);
  }, []);

  useEffect(() => {
    setLoading(true);
    refreshAll()
      .catch((err) => setErrorAlert(String(err)))
      .finally(() => setLoading(false));
  }, [refreshAll]);

  useEffect(() => {
    const unlistenChanges = listen("scanners-changed", () => {
      void refreshAll();
    });
    const unlistenCarts = listen("carts-updated", () => {
      void refreshAll();
    });
    const unlistenFeedback = listen<ScanFeedbackEvent>(
      "scanner-scan-feedback",
      (event) => {
        const ev = event.payload;
        if (ev.ok) {
          notifySuccess(ev.message);
        } else {
          setErrorAlert(ev.message);
        }
      },
    );
    const unlistenArrived = listen<UsbDeviceArrivedEvent>(
      "usb-device-arrived",
      (event) => {
        setArrivedDevice(event.payload);
      },
    );

    return () => {
      void unlistenChanges.then((fn) => fn());
      void unlistenCarts.then((fn) => fn());
      void unlistenFeedback.then((fn) => fn());
      void unlistenArrived.then((fn) => fn());
    };
  }, [refreshAll]);

  useEffect(() => {
    if (!successFeedback) return;
    const timer = window.setTimeout(() => {
      setSuccessFeedback(null);
    }, 4000);
    return () => window.clearTimeout(timer);
  }, [successFeedback]);

  function notifySuccess(text: string, saleId?: string) {
    setSuccessFeedback({ id: Date.now(), text, saleId });
  }

  function notifyError(err: unknown) {
    setErrorAlert(String(err));
  }

  async function handleChangeAlertDays(days: number) {
    try {
      await api.setExpiryAlertDays(days);
      await Promise.all([onConfigUpdated(), refreshAll()]);
      notifySuccess(`Plazo de vencimientos actualizado a ${days} días.`);
    } catch (err) {
      notifyError(err);
    }
  }

  async function handleWriteOffBatch(batch: ExpiringBatch) {
    setBusyBatchId(batch.batchId);
    try {
      await api.writeOffExpiredBatch({
        batchId: batch.batchId,
        note: `Baja por vencimiento desde Inicio (${batch.expiryDate})`,
      });
      await refreshAll();
      notifySuccess(`Lote de "${batch.productName}" dado de baja.`);
    } catch (err) {
      notifyError(err);
    } finally {
      setBusyBatchId(null);
    }
  }

  async function handleScanBarcode(scannerId: string, barcode: string) {
    setBusyScannerId(scannerId);
    try {
      await api.cartScanBarcode(scannerId, barcode);
      await refreshAll();
      setSuccessFeedback(null);
    } catch (err) {
      notifyError(err);
    } finally {
      setBusyScannerId(null);
    }
  }

  async function handleAddProduct(
    scannerId: string,
    productId: string,
    quantity: number,
    presentationId: string,
  ) {
    setBusyScannerId(scannerId);
    try {
      await api.cartAddProduct(scannerId, productId, quantity, presentationId);
      await refreshAll();
      setSuccessFeedback(null);
    } finally {
      setBusyScannerId(null);
    }
  }

  async function handleUpdateItem(
    scannerId: string,
    productId: string,
    presentationId: string,
    quantity: number,
    chargedPriceCents?: number | null,
  ) {
    setBusyScannerId(scannerId);
    try {
      await api.cartUpdateItem(
        scannerId,
        productId,
        quantity,
        chargedPriceCents,
        presentationId,
      );
      await refreshAll();
      setSuccessFeedback(null);
    } catch (err) {
      notifyError(err);
    } finally {
      setBusyScannerId(null);
    }
  }

  async function handleChangeItemPresentation(
    scannerId: string,
    fromPresentationId: string,
    toPresentationId: string,
  ) {
    setBusyScannerId(scannerId);
    try {
      await api.cartChangeItemPresentation(
        scannerId,
        fromPresentationId,
        toPresentationId,
      );
      await refreshAll();
      setSuccessFeedback(null);
    } catch (err) {
      notifyError(err);
    } finally {
      setBusyScannerId(null);
    }
  }

  async function handleRemoveItem(
    scannerId: string,
    productId: string,
    presentationId: string,
  ) {
    setBusyScannerId(scannerId);
    try {
      await api.cartRemoveItem(scannerId, productId, presentationId);
      await refreshAll();
    } catch (err) {
      notifyError(err);
    } finally {
      setBusyScannerId(null);
    }
  }

  async function handleCancelCart(scannerId: string) {
    setBusyScannerId(scannerId);
    try {
      await api.cartCancel(scannerId);
      await refreshAll();
      notifySuccess("Carrito vaciado.");
    } catch (err) {
      notifyError(err);
    } finally {
      setBusyScannerId(null);
    }
  }

  async function handleCheckoutCart(scannerId: string) {
    setBusyScannerId(scannerId);
    try {
      const res = await api.cartCheckout(scannerId);
      await refreshAll();
      notifySuccess(
        `Venta registrada por ${formatCents(res.totalCents)} (FEFO aplicado).`,
        res.saleId,
      );
    } catch (err) {
      notifyError(err);
    } finally {
      setBusyScannerId(null);
    }
  }

  async function handleUnlinkScanner(scannerId: string) {
    setBusyScannerId(scannerId);
    try {
      await api.unlinkScanner(scannerId);
      await refreshAll();
      notifySuccess("Scanner desvinculado.");
    } catch (err) {
      notifyError(err);
    } finally {
      setBusyScannerId(null);
    }
  }

  async function handleCancelSale(saleId: string) {
    setBusySaleId(saleId);
    try {
      await api.cancelSale(saleId, "Anulada desde Inicio");
      await refreshAll();
      notifySuccess("Venta anulada y stock repuesto en lotes.");
    } catch (err) {
      notifyError(err);
    } finally {
      setBusySaleId(null);
    }
  }

  async function handleCreateReturn(input: CreateSaleReturnInput) {
    const res = await api.createSaleReturn(input);
    await refreshAll();
    notifySuccess(
      res.replacementSaleId
        ? `Cambio registrado (reemplazo ${formatCents(res.replacementTotalCents)}).`
        : "Devolución registrada correctamente.",
    );
  }

  async function handleSeedDemo() {
    setSeedingDemo(true);
    try {
      await api.seedDemoData();
      await refreshAll();
      notifySuccess(
        "Datos de prueba cargados: 2 scanners, 4 productos y lotes próximos a vencer.",
      );
    } catch (err) {
      notifyError(err);
    } finally {
      setSeedingDemo(false);
    }
  }

  async function handleActivateArrivedDevice() {
    if (!arrivedDevice) return;
    setActivatingArrived(true);
    try {
      const label =
        arrivedDevice.productName ||
        (arrivedDevice.likelyScanner
          ? `Scanner ${arrivedDevice.vid ?? ""}:${arrivedDevice.pid ?? ""}`.replace(
              /:$/,
              "",
            )
          : arrivedDevice.displayLabel);
      await api.createScanner(label, arrivedDevice.deviceCode);
      setArrivedDevice(null);
      await refreshAll();
      notifySuccess(`Scanner "${label}" activado y listo para usar.`);
    } catch (err) {
      notifyError(err);
    } finally {
      setActivatingArrived(false);
    }
  }

  return (
    <div className="relative h-full">
      {successFeedback && (
        <div className="pointer-events-none absolute inset-x-0 top-6 z-40 flex justify-center px-6">
          <div
            role="status"
            aria-live="polite"
            className="pointer-events-auto flex max-w-xl flex-wrap items-center gap-2 rounded-xl border border-emerald-200 bg-emerald-50/95 px-3.5 py-2 text-xs font-medium text-emerald-900 shadow-lg backdrop-blur-xs"
          >
            <CheckCircleIcon className="h-4 w-4 shrink-0 text-emerald-600" />
            <span>{successFeedback.text}</span>
            {successFeedback.saleId && (
              <button
                type="button"
                onClick={() => requestPrintSaleReceipt(successFeedback.saleId!)}
                className="inline-flex shrink-0 items-center gap-1 rounded-md border border-emerald-300 bg-white px-2 py-0.5 text-[11px] font-semibold text-emerald-900 hover:bg-emerald-100"
              >
                <PrinterIcon className="h-3.5 w-3.5" />
                Imprimir comprobante
              </button>
            )}
            <button
              type="button"
              onClick={() => setSuccessFeedback(null)}
              aria-label="Cerrar notificación"
              className="ml-1 shrink-0 rounded-md p-0.5 text-emerald-700/70 transition-colors hover:bg-emerald-100 hover:text-emerald-900"
            >
              <XMarkIcon className="h-4 w-4" />
            </button>
          </div>
        </div>
      )}

      <div className="flex h-full flex-col gap-4 overflow-y-auto p-6">
        <header className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="text-xl font-bold text-slate-900">Inicio</h1>
          <p className="text-xs text-slate-500">
            Operación diaria: scanners activos, ventas del día y control de
            vencimientos
          </p>
        </div>

        <div className="flex items-center gap-2">
          <button
            type="button"
            onClick={() => setExpiringModalOpen(true)}
            className={`inline-flex items-center gap-1.5 rounded-lg border px-3 py-2 text-xs font-semibold shadow-xs transition-colors ${
              expiredCount > 0
                ? "border-red-200 bg-red-50 text-red-700 hover:bg-red-100"
                : expiring.length > 0
                  ? "border-amber-200 bg-amber-50 text-amber-800 hover:bg-amber-100"
                  : "border-slate-200 bg-white text-slate-700 hover:bg-slate-100"
            }`}
          >
            <ExclamationTriangleIcon
              className={`h-4 w-4 ${
                expiredCount > 0
                  ? "text-red-600"
                  : expiring.length > 0
                    ? "text-amber-500"
                    : "text-slate-400"
              }`}
            />
            <span>Vencimientos</span>
            <span
              className={`rounded-full px-1.5 py-0.5 text-[11px] font-semibold ${
                expiredCount > 0
                  ? "bg-red-200/80 text-red-900"
                  : expiring.length > 0
                    ? "bg-amber-200/80 text-amber-900"
                    : "bg-slate-100 text-slate-600"
              }`}
            >
              {expiring.length}
            </span>
          </button>

          {import.meta.env.DEV && scanners.length === 0 && !loading && (
            <button
              type="button"
              disabled={seedingDemo}
              onClick={handleSeedDemo}
              className="inline-flex items-center gap-1.5 rounded-lg border border-slate-300 bg-white px-3.5 py-2 text-xs font-semibold text-slate-800 shadow-xs hover:bg-slate-100 disabled:opacity-50"
            >
              <SparklesIcon className="h-4 w-4 text-amber-500" />
              {seedingDemo ? "Cargando..." : "Cargar datos de prueba"}
            </button>
          )}
        </div>
      </header>

      {expiring.length > 0 && !expiringBannerDismissed && !loading && (
        <div
          className={`flex flex-wrap items-center justify-between gap-3 rounded-lg border px-4 py-2 text-xs ${
            expiredCount > 0
              ? "border-red-200 bg-red-50 text-red-800"
              : "border-amber-200 bg-amber-50 text-amber-900"
          }`}
        >
          <div className="flex min-w-0 items-center gap-2">
            <ExclamationTriangleIcon
              className={`h-4 w-4 shrink-0 ${
                expiredCount > 0 ? "text-red-600" : "text-amber-600"
              }`}
            />
            <span className="font-medium">
              {expiredCount > 0 && soonCount > 0
                ? `${expiredCount} ${expiredCount === 1 ? "lote vencido" : "lotes vencidos"} y ${soonCount} por vencer en ${config.expiryAlertDays} ${config.expiryAlertDays === 1 ? "día" : "días"}.`
                : expiredCount > 0
                  ? `${expiredCount} ${expiredCount === 1 ? "lote vencido" : "lotes vencidos"} requieren atención.`
                  : `${soonCount} ${soonCount === 1 ? "lote por vencer" : "lotes por vencer"} en los próximos ${config.expiryAlertDays} ${config.expiryAlertDays === 1 ? "día" : "días"}.`}
            </span>
          </div>
          <div className="flex shrink-0 items-center gap-2">
            <button
              type="button"
              onClick={() => setExpiringModalOpen(true)}
              className={`rounded-md border bg-white px-2.5 py-1 font-semibold transition-colors ${
                expiredCount > 0
                  ? "border-red-300 text-red-700 hover:bg-red-100"
                  : "border-amber-300 text-amber-900 hover:bg-amber-100"
              }`}
            >
              Ver vencimientos
            </button>
            <button
              type="button"
              onClick={() => setExpiringBannerDismissed(true)}
              aria-label="Ocultar aviso de vencimientos"
              className={`rounded-md p-1 transition-colors ${
                expiredCount > 0
                  ? "text-red-600 hover:bg-red-100"
                  : "text-amber-700 hover:bg-amber-100"
              }`}
            >
              <XMarkIcon className="h-4 w-4" />
            </button>
          </div>
        </div>
      )}

      {loading ? (
        <div className="rounded-xl border border-slate-200 bg-white p-10 text-center text-sm text-slate-500">
          Cargando panel operativo...
        </div>
      ) : (
        <div className="min-w-0 flex-1 space-y-5">
          {arrivedDevice && (
            <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-emerald-300 bg-emerald-50 px-4 py-3 text-xs">
              <div className="min-w-0 flex-1">
                <div className="flex flex-wrap items-center gap-2">
                  <span className="font-semibold text-emerald-900">
                    Nuevo dispositivo USB conectado:{" "}
                    {arrivedDevice.displayLabel}
                  </span>
                  <span className="rounded-full bg-emerald-200/80 px-2 py-0.5 text-[11px] font-medium text-emerald-900">
                    {arrivedDevice.deviceKindLabel}
                  </span>
                </div>
                <p className="mt-0.5 truncate font-mono text-[11px] text-emerald-700">
                  {arrivedDevice.deviceCode}
                </p>
              </div>
              <div className="flex items-center gap-2">
                <button
                  type="button"
                  disabled={activatingArrived}
                  onClick={() => void handleActivateArrivedDevice()}
                  className="inline-flex items-center gap-1 rounded-lg bg-emerald-600 px-3 py-1.5 font-semibold text-white hover:bg-emerald-700 disabled:opacity-50"
                >
                  <CheckCircleIcon className="h-4 w-4" />
                  {activatingArrived
                    ? "Activando..."
                    : "Activar como scanner"}
                </button>
                <button
                  type="button"
                  onClick={() => setArrivedDevice(null)}
                  className="rounded-lg px-2.5 py-1.5 font-medium text-emerald-800 hover:bg-emerald-100"
                >
                  Ignorar
                </button>
              </div>
            </div>
          )}

          <ScannerCartsSection
            carts={carts}
            busyScannerId={busyScannerId}
            onScanBarcode={handleScanBarcode}
            onAddProduct={handleAddProduct}
            onUpdateItem={handleUpdateItem}
            onChangeItemPresentation={handleChangeItemPresentation}
            onRemoveItem={handleRemoveItem}
            onCancelCart={handleCancelCart}
            onCheckoutCart={handleCheckoutCart}
            onOpenLinkScanner={() => setLinkModalOpen(true)}
            onUnlinkScanner={handleUnlinkScanner}
          />

          <TodaySalesSection
            sales={todaySales}
            busySaleId={busySaleId}
            onOpenReturnModal={(saleId) => setReturnSaleId(saleId)}
            onCancelSale={handleCancelSale}
            onGoToAllSales={onGoToAllSales}
          />
        </div>
      )}

      <ExpiringModal
        open={expiringModalOpen}
        onClose={() => setExpiringModalOpen(false)}
        batches={expiring}
        alertDays={config.expiryAlertDays}
        busyBatchId={busyBatchId}
        onChangeAlertDays={handleChangeAlertDays}
        onWriteOffBatch={handleWriteOffBatch}
      />

      <LinkScannerModal
        open={linkModalOpen}
        onClose={() => setLinkModalOpen(false)}
        onLinked={refreshAll}
      />

      <ReturnExchangeModal
        saleId={returnSaleId}
        scanners={scanners}
        onClose={() => setReturnSaleId(null)}
        onSubmit={handleCreateReturn}
      />

      {(() => {
        const parsed = errorAlert ? parseScannerAlertMessage(errorAlert) : null;
        return (
          <AlertDialog
            open={errorAlert !== null}
            title={parsed?.title ?? "Atención"}
            message={parsed?.message ?? ""}
            variant="error"
            onClose={() => setErrorAlert(null)}
          />
        );
      })()}
      </div>
    </div>
  );
}
