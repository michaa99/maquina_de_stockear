import { useEffect, useState } from "react";
import {
  ArrowRightIcon,
  ArrowUturnLeftIcon,
  NoSymbolIcon,
  PrinterIcon,
  XMarkIcon,
} from "@heroicons/react/24/outline";
import { formatCents, formatQty } from "../../../api/tauri";
import { useAdmin } from "../../../shared/context/AdminContext";
import { requestPrintSaleDetail } from "../../../shared/utils/printReceipt";
import { formatUtcToLocalDateTime } from "../../inventory/utils/inventoryFormat";
import { formatBackendError } from "../../purchases/api/purchasesApi";
import { isoDateToDisplay } from "../../purchases/utils/expiryDate";
import { salesApi, type SaleFullDetailDto } from "../api/salesApi";
import {
  RETURN_DESTINATION_LABELS,
  RETURN_REASON_LABELS,
  formatMarginPct,
  shortSaleId,
} from "../utils/salesFormat";

interface SaleDetailModalProps {
  saleId: string | null;
  refreshKey: number;
  onClose: () => void;
  onSelectSale: (saleId: string) => void;
  onOpenReturn: (saleId: string) => void;
  onRequestCancel: (saleId: string) => void;
  onGoToProduct?: (productId: string) => void;
}

export function SaleDetailModal({
  saleId,
  refreshKey,
  onClose,
  onSelectSale,
  onOpenReturn,
  onRequestCancel,
  onGoToProduct,
}: SaleDetailModalProps) {
  const { status: adminStatus } = useAdmin();
  const [detail, setDetail] = useState<SaleFullDetailDto | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!saleId) {
      setDetail(null);
      return;
    }
    let cancelled = false;
    setLoading(true);
    setError(null);

    salesApi
      .salesGetDetail(saleId)
      .then((res) => {
        if (!cancelled) setDetail(res);
      })
      .catch((err) => {
        if (!cancelled) {
          setError(typeof err === "string" ? err : formatBackendError(err));
        }
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });

    return () => {
      cancelled = true;
    };
  }, [saleId, adminStatus.unlocked, refreshKey]);

  useEffect(() => {
    if (!saleId) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [saleId, onClose]);

  if (!saleId) return null;

  const hasReturnableQty = Boolean(
    detail &&
      detail.status === "COMPLETED" &&
      detail.items.some((it) => it.quantity > it.returnedQuantity),
  );

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-slate-900/50 p-4"
      onClick={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <div
        role="dialog"
        aria-modal="true"
        className="flex max-h-[90vh] w-full max-w-4xl flex-col rounded-xl border border-slate-200 bg-white shadow-xl"
      >
        <div className="flex items-start justify-between gap-3 border-b border-slate-200 px-5 py-4">
          <div className="space-y-1">
            <div className="flex flex-wrap items-center gap-2">
              <h3 className="text-base font-semibold text-slate-900">
                Venta #{shortSaleId(saleId)}
              </h3>
              {detail && (
                <>
                  <span
                    className={`rounded-full px-2.5 py-0.5 text-[11px] font-semibold ${
                      detail.status === "CANCELLED"
                        ? "bg-red-100 text-red-700"
                        : detail.hasReturns
                          ? "bg-amber-100 text-amber-900"
                          : "bg-emerald-100 text-emerald-800"
                    }`}
                  >
                    {detail.status === "CANCELLED"
                      ? "Anulada"
                      : detail.hasReturns
                        ? "Con devolución"
                        : "Completada"}
                  </span>
                  {detail.replacedFromSaleId && (
                    <button
                      type="button"
                      onClick={() => onSelectSale(detail.replacedFromSaleId!)}
                      className="inline-flex items-center gap-1 rounded-full border border-sky-200 bg-sky-50 px-2.5 py-0.5 text-[11px] font-semibold text-sky-800 hover:bg-sky-100"
                    >
                      Cambio de #{shortSaleId(detail.replacedFromSaleId)}
                    </button>
                  )}
                </>
              )}
            </div>
            {detail && (
              <p className="text-xs text-slate-500">
                {formatUtcToLocalDateTime(detail.createdAt)} · Scanner:{" "}
                <strong className="text-slate-700">{detail.scannerName}</strong>
                {detail.cancelledAt
                  ? ` · Anulada el ${formatUtcToLocalDateTime(detail.cancelledAt)}`
                  : ""}
              </p>
            )}
          </div>
          <button
            type="button"
            onClick={onClose}
            aria-label="Cerrar"
            className="rounded-lg p-1.5 text-slate-500 hover:bg-slate-100 hover:text-slate-900"
          >
            <XMarkIcon className="h-5 w-5" />
          </button>
        </div>

        <div className="flex-1 space-y-5 overflow-y-auto p-5">
          {loading ? (
            <div className="py-12 text-center text-xs text-slate-500">
              Cargando detalle de venta...
            </div>
          ) : error ? (
            <div className="rounded-lg border border-red-200 bg-red-50 px-4 py-3 text-xs font-medium text-red-700">
              {error}
            </div>
          ) : detail ? (
            <>
              {/* Summary bar */}
              <div className="grid grid-cols-2 gap-3 rounded-xl border border-slate-200 bg-slate-50 p-3.5 text-xs sm:grid-cols-3 lg:grid-cols-5">
                <div>
                  <span className="block text-[11px] text-slate-500">
                    Total facturado
                  </span>
                  <strong className="text-sm text-slate-900">
                    {formatCents(detail.totalCents)}
                  </strong>
                </div>
                {detail.refundedCents > 0 && (
                  <div>
                    <span className="block text-[11px] text-slate-500">
                      Reintegrado
                    </span>
                    <strong className="text-sm text-amber-800">
                      -{formatCents(detail.refundedCents)}
                    </strong>
                  </div>
                )}
                <div>
                  <span className="block text-[11px] text-slate-500">Neto</span>
                  <strong className="text-sm text-slate-900">
                    {formatCents(detail.netTotalCents)}
                  </strong>
                </div>
                {adminStatus.unlocked &&
                  detail.totalCostCents !== undefined && (
                    <>
                      <div>
                        <span className="block text-[11px] text-slate-500">
                          Costo real (FEFO)
                        </span>
                        <strong className="text-sm text-slate-800">
                          {formatCents(detail.totalCostCents)}
                        </strong>
                      </div>
                      <div>
                        <span className="block text-[11px] text-slate-500">
                          Ganancia bruta
                        </span>
                        <strong
                          className={`text-sm ${
                            (detail.profitCents ?? 0) >= 0
                              ? "text-emerald-700"
                              : "text-red-700"
                          }`}
                        >
                          {formatCents(detail.profitCents ?? 0)}
                          {detail.marginPct !== undefined && (
                            <span className="ml-1 text-[11px] font-semibold">
                              ({formatMarginPct(detail.marginPct)})
                            </span>
                          )}
                        </strong>
                      </div>
                    </>
                  )}
              </div>

              {/* Items table */}
              <div className="space-y-2">
                <h4 className="text-xs font-semibold uppercase tracking-wide text-slate-700">
                  Ítems vendidos ({detail.items.length})
                </h4>
                <div className="overflow-x-auto rounded-lg border border-slate-200">
                  <table className="min-w-full divide-y divide-slate-200 text-left text-xs">
                    <thead className="bg-slate-50 text-[11px] font-semibold text-slate-600">
                      <tr>
                        <th className="px-3 py-2.5">Producto</th>
                        <th className="px-3 py-2.5 text-right">Cantidad</th>
                        <th className="px-3 py-2.5 text-right">Precio</th>
                        <th className="px-3 py-2.5 text-right">Subtotal</th>
                        {adminStatus.unlocked && (
                          <th className="px-3 py-2.5 text-right">
                            Costo / Margen
                          </th>
                        )}
                      </tr>
                    </thead>
                    <tbody className="divide-y divide-slate-100">
                      {detail.items.map((item) => {
                        const isPack =
                          item.unitScale <= 1 && item.unitsPerPack > 1;
                        return (
                          <tr key={item.id}>
                            <td className="px-3 py-2.5">
                              <div className="flex flex-wrap items-center gap-1.5">
                                {onGoToProduct ? (
                                  <button
                                    type="button"
                                    onClick={() => {
                                      onClose();
                                      onGoToProduct(item.productId);
                                    }}
                                    className="font-semibold text-slate-900 hover:text-sky-700 hover:underline"
                                  >
                                    {item.productName}
                                  </button>
                                ) : (
                                  <span className="font-semibold text-slate-900">
                                    {item.productName}
                                  </span>
                                )}
                                {item.returnedQuantity > 0 && (
                                  <span className="rounded bg-amber-100 px-1.5 py-0.5 text-[10px] font-semibold text-amber-900">
                                    Devuelto:{" "}
                                    {formatQty(
                                      item.returnedQuantity,
                                      item.unitScale,
                                      item.unitSymbol,
                                    )}
                                  </span>
                                )}
                              </div>
                              {(item.productBrand || item.productBarcode) && (
                                <p className="text-[11px] text-slate-500">
                                  {item.productBrand
                                    ? `${item.productBrand} · `
                                    : ""}
                                  {item.productBarcode && (
                                    <span className="font-mono">
                                      {item.productBarcode}
                                    </span>
                                  )}
                                </p>
                              )}
                              {item.batches.length > 0 && (
                                <div className="mt-1.5 flex flex-wrap gap-1">
                                  {item.batches.map((b) => (
                                    <span
                                      key={b.batchId}
                                      className="rounded border border-slate-200 bg-slate-50 px-1.5 py-0.5 text-[10px] text-slate-600"
                                    >
                                      {b.expiryDate
                                        ? `Vto ${isoDateToDisplay(b.expiryDate)}`
                                        : "No perecedero"}{" "}
                                      ·{" "}
                                      {formatQty(
                                        b.quantity,
                                        item.unitScale,
                                        item.unitSymbol,
                                      )}
                                      {adminStatus.unlocked &&
                                        b.sliceCostCents !== undefined && (
                                          <span className="ml-1 font-medium text-slate-800">
                                            ({formatCents(b.sliceCostCents)})
                                          </span>
                                        )}
                                    </span>
                                  ))}
                                </div>
                              )}
                            </td>

                            <td className="whitespace-nowrap px-3 py-2.5 text-right">
                              <div className="font-medium text-slate-900">
                                {isPack
                                  ? `${item.packCount} × ${item.presentationName}`
                                  : formatQty(
                                      item.quantity,
                                      item.unitScale,
                                      item.unitSymbol,
                                    )}
                              </div>
                              {isPack && (
                                <div className="text-[10px] text-slate-500">
                                  {item.quantity} {item.unitSymbol}
                                </div>
                              )}
                            </td>

                            <td className="whitespace-nowrap px-3 py-2.5 text-right">
                              <div className="font-medium text-slate-900">
                                {formatCents(item.chargedPriceCents)}
                              </div>
                              {item.hasPriceOverride && (
                                <div className="text-[10px] text-amber-700">
                                  <span className="mr-1 line-through text-slate-400">
                                    {formatCents(item.listPriceCents)}
                                  </span>
                                  Ajustado
                                </div>
                              )}
                            </td>

                            <td className="whitespace-nowrap px-3 py-2.5 text-right font-semibold text-slate-900">
                              {formatCents(item.subtotalCents)}
                            </td>

                            {adminStatus.unlocked && (
                              <td className="whitespace-nowrap px-3 py-2.5 text-right">
                                <div className="text-slate-700">
                                  {item.costCents !== undefined
                                    ? formatCents(item.costCents)
                                    : "—"}
                                </div>
                                {item.marginPct !== undefined && (
                                  <div
                                    className={`text-[10px] font-semibold ${
                                      item.marginPct < 0
                                        ? "text-red-700"
                                        : "text-emerald-700"
                                    }`}
                                  >
                                    {formatMarginPct(item.marginPct)}
                                  </div>
                                )}
                              </td>
                            )}
                          </tr>
                        );
                      })}
                    </tbody>
                  </table>
                </div>
              </div>

              {/* Returns history */}
              {detail.returns.length > 0 && (
                <div className="space-y-2">
                  <h4 className="text-xs font-semibold uppercase tracking-wide text-slate-700">
                    Devoluciones y cambios ({detail.returns.length})
                  </h4>
                  <div className="space-y-3">
                    {detail.returns.map((ret) => (
                      <div
                        key={ret.id}
                        className="overflow-hidden rounded-lg border border-amber-200 bg-amber-50/40"
                      >
                        <div className="flex flex-wrap items-center justify-between gap-2 border-b border-amber-200/70 bg-amber-50 px-3.5 py-2 text-xs">
                          <div>
                            <span className="font-semibold text-amber-950">
                              {formatUtcToLocalDateTime(ret.createdAt)}
                            </span>
                            <span className="mx-1.5 text-amber-700">·</span>
                            <span className="text-amber-900">
                              {ret.scannerName}
                            </span>
                            {ret.note && (
                              <span className="ml-2 text-amber-800">
                                — {ret.note}
                              </span>
                            )}
                          </div>
                          <div className="flex items-center gap-2">
                            {ret.replacementSaleId && (
                              <button
                                type="button"
                                onClick={() =>
                                  onSelectSale(ret.replacementSaleId!)
                                }
                                className="inline-flex items-center gap-1 rounded border border-sky-200 bg-white px-2 py-0.5 text-[11px] font-semibold text-sky-800 hover:bg-sky-50"
                              >
                                Reemplazo #{shortSaleId(ret.replacementSaleId)}
                                <ArrowRightIcon className="h-3 w-3" />
                              </button>
                            )}
                            <span className="font-semibold text-amber-950">
                              Reintegro: {formatCents(ret.totalRefundCents)}
                            </span>
                          </div>
                        </div>

                        <table className="min-w-full divide-y divide-amber-100 text-left text-xs">
                          <tbody className="divide-y divide-amber-100/80">
                            {ret.items.map((ri) => (
                              <tr key={ri.id}>
                                <td className="px-3.5 py-2 font-medium text-slate-900">
                                  {ri.productName}
                                  {ri.batchExpiryDate && (
                                    <span className="ml-1.5 text-[11px] font-normal text-slate-500">
                                      (Vto{" "}
                                      {isoDateToDisplay(ri.batchExpiryDate)})
                                    </span>
                                  )}
                                </td>
                                <td className="whitespace-nowrap px-3 py-2 text-slate-700">
                                  {formatQty(
                                    ri.quantity,
                                    ri.unitScale,
                                    ri.unitSymbol,
                                  )}
                                </td>
                                <td className="whitespace-nowrap px-3 py-2">
                                  <span className="rounded bg-white px-2 py-0.5 text-[10px] font-semibold text-slate-700 ring-1 ring-slate-200">
                                    {RETURN_REASON_LABELS[ri.reason] ??
                                      ri.reason}
                                  </span>
                                </td>
                                <td className="whitespace-nowrap px-3 py-2">
                                  <span
                                    className={`rounded px-2 py-0.5 text-[10px] font-semibold ${
                                      ri.destination === "RESTOCK"
                                        ? "bg-emerald-100 text-emerald-800"
                                        : "bg-red-100 text-red-800"
                                    }`}
                                  >
                                    {RETURN_DESTINATION_LABELS[
                                      ri.destination
                                    ] ?? ri.destination}
                                  </span>
                                </td>
                                <td className="whitespace-nowrap px-3.5 py-2 text-right font-semibold text-slate-900">
                                  {formatCents(ri.refundCents)}
                                </td>
                              </tr>
                            ))}
                          </tbody>
                        </table>
                      </div>
                    ))}
                  </div>
                </div>
              )}
            </>
          ) : null}
        </div>

        <div className="flex flex-wrap items-center justify-between gap-2 border-t border-slate-200 bg-slate-50 px-5 py-3">
          <div className="flex flex-wrap items-center gap-2">
            <button
              type="button"
              onClick={onClose}
              className="rounded-lg border border-slate-300 bg-white px-3.5 py-2 text-xs font-medium text-slate-700 hover:bg-slate-100"
            >
              Cerrar
            </button>
            {detail && (
              <button
                type="button"
                onClick={() => requestPrintSaleDetail(detail)}
                className="inline-flex items-center gap-1.5 rounded-lg border border-slate-300 bg-white px-3.5 py-2 text-xs font-semibold text-slate-800 hover:bg-slate-100"
              >
                <PrinterIcon className="h-4 w-4" />
                Imprimir comprobante
              </button>
            )}
          </div>

          {detail && detail.status === "COMPLETED" && (
            <div className="flex flex-wrap items-center gap-2">
              {!detail.hasReturns && (
                <button
                  type="button"
                  onClick={() => onRequestCancel(detail.id)}
                  className="inline-flex items-center gap-1 rounded-lg border border-red-200 bg-white px-3.5 py-2 text-xs font-semibold text-red-700 hover:bg-red-50"
                >
                  <NoSymbolIcon className="h-4 w-4" />
                  Anular venta
                </button>
              )}
              {hasReturnableQty && (
                <button
                  type="button"
                  onClick={() => onOpenReturn(detail.id)}
                  className="inline-flex items-center gap-1 rounded-lg bg-slate-900 px-4 py-2 text-xs font-semibold text-white hover:bg-slate-800"
                >
                  <ArrowUturnLeftIcon className="h-4 w-4" />
                  Devolución / Cambio
                </button>
              )}
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
