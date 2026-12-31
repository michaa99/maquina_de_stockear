import { useState } from "react";
import {
  ArrowRightIcon,
  ArrowUturnLeftIcon,
  NoSymbolIcon,
  PrinterIcon,
} from "@heroicons/react/24/outline";
import { formatCents, formatLocalTime, formatQty } from "../api/tauri";
import { ConfirmDialog } from "../shared/components/ConfirmDialog";
import { requestPrintSaleReceipt } from "../shared/utils/printReceipt";
import type { TodaySale } from "../types/domain";

interface TodaySalesSectionProps {
  sales: TodaySale[];
  busySaleId: string | null;
  onOpenReturnModal: (saleId: string) => void;
  onCancelSale: (saleId: string) => Promise<void>;
  onGoToAllSales: () => void;
}

export function TodaySalesSection({
  sales,
  busySaleId,
  onOpenReturnModal,
  onCancelSale,
  onGoToAllSales,
}: TodaySalesSectionProps) {
  const [confirmCancelId, setConfirmCancelId] = useState<string | null>(null);

  const completedSales = sales.filter((s) => s.status === "COMPLETED");
  const totalDayCents = completedSales.reduce(
    (sum, sale) => sum + sale.totalCents,
    0,
  );

  return (
    <section className="flex flex-col rounded-xl border border-slate-200 bg-white shadow-xs">
      <div className="flex flex-wrap items-center justify-between gap-3 border-b border-slate-200 px-4 py-3.5">
        <div>
          <div className="flex items-center gap-2">
            <h2 className="text-base font-semibold text-slate-900">
              Ventas del día
            </h2>
            <span className="rounded-full bg-slate-100 px-2 py-0.5 text-xs font-medium text-slate-700">
              {completedSales.length} activas
            </span>
          </div>
          <p className="mt-0.5 text-xs text-slate-500">
            Total vendido hoy:{" "}
            <span className="font-semibold text-slate-900">
              {formatCents(totalDayCents)}
            </span>
          </p>
        </div>

        <button
          type="button"
          onClick={onGoToAllSales}
          className="inline-flex items-center gap-1.5 rounded-lg border border-slate-200 bg-white px-3 py-1.5 text-xs font-medium text-slate-700 hover:bg-slate-100"
        >
          Ver historial completo
          <ArrowRightIcon className="h-3.5 w-3.5" />
        </button>
      </div>

      {sales.length === 0 ? (
        <div className="px-4 py-10 text-center">
          <p className="text-sm font-medium text-slate-600">
            Todavía no hay ventas registradas hoy
          </p>
          <p className="mt-1 text-xs text-slate-400">
            Cerrá un carrito arriba para registrar la primera venta del día.
          </p>
        </div>
      ) : (
        <div className="overflow-x-auto">
          <table className="min-w-full divide-y divide-slate-200 text-left text-xs">
            <thead className="bg-slate-50 text-slate-600">
              <tr>
                <th className="px-4 py-2.5 font-semibold">Hora</th>
                <th className="px-4 py-2.5 font-semibold">Scanner</th>
                <th className="px-4 py-2.5 font-semibold">Ítems</th>
                <th className="px-4 py-2.5 font-semibold">Estado</th>
                <th className="px-4 py-2.5 text-right font-semibold">Total</th>
                <th className="px-4 py-2.5 text-right font-semibold">
                  Acciones
                </th>
              </tr>
            </thead>
            <tbody className="divide-y divide-slate-100 bg-white">
              {sales.map((sale) => {
                const isCancelled = sale.status === "CANCELLED";
                const isBusy = busySaleId === sale.id;

                return (
                  <tr
                    key={sale.id}
                    className={isCancelled ? "bg-slate-50/70 text-slate-400" : ""}
                  >
                    <td className="whitespace-nowrap px-4 py-3 font-medium text-slate-700">
                      {formatLocalTime(sale.createdAt)}
                    </td>
                    <td className="whitespace-nowrap px-4 py-3">
                      <span className="rounded-md bg-slate-100 px-2 py-0.5 font-medium text-slate-700">
                        {sale.scannerName}
                      </span>
                    </td>
                    <td className="px-4 py-3">
                      <div className="flex flex-wrap gap-1.5">
                        {sale.itemsSummary.map((item, idx) => {
                          const isPack =
                            item.unitScale <= 1 && item.unitsPerPack > 1;
                          return (
                            <span
                              key={`${sale.id}-${idx}`}
                              title={
                                isPack
                                  ? `${item.quantity} ${item.unitSymbol}`
                                  : undefined
                              }
                              className="rounded-md border border-slate-200 bg-slate-50 px-2 py-0.5 text-slate-700"
                            >
                              {isPack
                                ? `${item.packCount} × ${item.presentationName} ${item.productName}`
                                : `${formatQty(
                                    item.quantity,
                                    item.unitScale,
                                    item.unitSymbol,
                                  )} ${item.productName}`}
                            </span>
                          );
                        })}
                      </div>
                    </td>
                    <td className="whitespace-nowrap px-4 py-3">
                      {isCancelled ? (
                        <span className="rounded-full bg-red-50 px-2.5 py-0.5 font-semibold text-red-700">
                          Anulada
                        </span>
                      ) : sale.hasReturns ? (
                        <span className="rounded-full bg-amber-50 px-2.5 py-0.5 font-semibold text-amber-800">
                          Con devolución
                        </span>
                      ) : (
                        <span className="rounded-full bg-emerald-50 px-2.5 py-0.5 font-semibold text-emerald-700">
                          Completada
                        </span>
                      )}
                    </td>
                    <td className="whitespace-nowrap px-4 py-3 text-right text-sm font-semibold text-slate-900">
                      {formatCents(sale.totalCents)}
                    </td>
                    <td className="whitespace-nowrap px-4 py-3 text-right">
                      <div className="inline-flex items-center justify-end gap-1.5">
                        <button
                          type="button"
                          onClick={() => requestPrintSaleReceipt(sale.id)}
                          title="Imprimir comprobante no fiscal"
                          className="inline-flex items-center gap-1 rounded-md border border-slate-200 bg-white px-2.5 py-1 text-xs font-medium text-slate-700 hover:bg-slate-100"
                        >
                          <PrinterIcon className="h-3.5 w-3.5" />
                          Imprimir
                        </button>
                        {!isCancelled && (
                          <>
                            <button
                              type="button"
                              disabled={isBusy}
                              onClick={() => onOpenReturnModal(sale.id)}
                              className="inline-flex items-center gap-1 rounded-md border border-slate-200 bg-white px-2.5 py-1 text-xs font-medium text-slate-700 hover:bg-slate-100 disabled:opacity-40"
                            >
                              <ArrowUturnLeftIcon className="h-3.5 w-3.5" />
                              Devolución / Cambio
                            </button>

                            {!sale.hasReturns && (
                              <button
                                type="button"
                                disabled={isBusy}
                                onClick={() => setConfirmCancelId(sale.id)}
                                className="inline-flex items-center gap-1 rounded-md border border-red-200 bg-white px-2.5 py-1 text-xs font-medium text-red-700 hover:bg-red-50 disabled:opacity-40"
                              >
                                <NoSymbolIcon className="h-3.5 w-3.5" />
                                Anular
                              </button>
                            )}
                          </>
                        )}
                      </div>
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        </div>
      )}

      <ConfirmDialog
        open={confirmCancelId !== null}
        variant="danger"
        title="¿Anular esta venta?"
        description="La venta quedará anulada y el stock vendido se restaurará a los lotes."
        cancelLabel="Cancelar"
        confirmLabel={
          confirmCancelId !== null && busySaleId === confirmCancelId
            ? "Anulando..."
            : "Anular venta"
        }
        busy={confirmCancelId !== null && busySaleId === confirmCancelId}
        onCancel={() => setConfirmCancelId(null)}
        onConfirm={() => {
          if (!confirmCancelId) return;
          void (async () => {
            await onCancelSale(confirmCancelId);
            setConfirmCancelId(null);
          })();
        }}
      />
    </section>
  );
}
