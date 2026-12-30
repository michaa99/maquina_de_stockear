import { useEffect, useState } from "react";
import {
  ExclamationTriangleIcon,
  NoSymbolIcon,
  PhotoIcon,
  XMarkIcon,
} from "@heroicons/react/24/outline";
import { formatCents, formatQty } from "../../../api/tauri";
import {
  formatBackendError,
  purchasesApi,
  toLocalAssetUrl,
  type PurchaseDetailDto,
} from "../api/purchasesApi";
import {
  formatMoneyCents,
  isoDateToDisplay,
  unitCostMcentsToSaleUnitCents,
} from "../utils/expiryDate";
import { formatBpsPercent } from "../utils/purchaseLineCost";

interface PurchaseDetailModalProps {
  purchaseId: string | null;
  onClose: () => void;
  onRequestCancel: (purchaseId: string) => void;
  refreshTick: number;
}

export function PurchaseDetailModal({
  purchaseId,
  onClose,
  onRequestCancel,
  refreshTick,
}: PurchaseDetailModalProps) {
  const [detail, setDetail] = useState<PurchaseDetailDto | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!purchaseId) return;
    setLoading(true);
    setError(null);
    purchasesApi
      .purchaseGet(purchaseId)
      .then((res) => setDetail(res))
      .catch((err) => setError(formatBackendError(err)))
      .finally(() => setLoading(false));
  }, [purchaseId, refreshTick]);

  if (!purchaseId) return null;

  return (
    <div className="fixed inset-0 z-40 flex items-center justify-center bg-slate-900/50 p-4">
      <div className="flex max-h-[92vh] w-full max-w-4xl flex-col rounded-xl bg-white shadow-xl">
        <div className="flex items-start justify-between gap-3 border-b border-slate-200 px-5 py-4">
          <div>
            <div className="flex flex-wrap items-center gap-2">
              <h3 className="text-base font-semibold text-slate-900">
                Detalle de compra
              </h3>
              {detail && (
                <span
                  className={`rounded-full px-2.5 py-0.5 text-[11px] font-semibold ${
                    detail.status === "COMPLETED"
                      ? "bg-emerald-100 text-emerald-800"
                      : "bg-red-100 text-red-800"
                  }`}
                >
                  {detail.status === "COMPLETED" ? "Completada" : "Anulada"}
                </span>
              )}
              {detail?.supplierIsSystem && (
                <span className="rounded-full bg-amber-100 px-2.5 py-0.5 text-[11px] font-semibold text-amber-900">
                  Costos estimados
                </span>
              )}
            </div>
            {detail && (
              <p className="mt-0.5 text-xs text-slate-500">
                Cargada: {new Date(detail.createdAt).toLocaleString("es-AR")}
              </p>
            )}
          </div>

          <button
            type="button"
            onClick={onClose}
            className="rounded-lg p-1.5 text-slate-500 hover:bg-slate-100 hover:text-slate-900"
          >
            <XMarkIcon className="h-5 w-5" />
          </button>
        </div>

        <div className="flex-1 space-y-4 overflow-y-auto px-5 py-4">
          {error && (
            <div className="rounded-lg border border-red-200 bg-red-50 px-3 py-2 text-xs font-medium text-red-700">
              {error}
            </div>
          )}

          {loading ? (
            <div className="py-10 text-center text-xs text-slate-500">
              Cargando detalle de compra...
            </div>
          ) : detail ? (
            <>
              <div className="grid grid-cols-1 gap-3 rounded-xl border border-slate-200 bg-slate-50 p-3.5 text-xs sm:grid-cols-2 lg:grid-cols-4">
                <div>
                  <span className="block text-[11px] text-slate-500">
                    Proveedor
                  </span>
                  <strong className="text-slate-900">
                    {detail.supplierName}
                  </strong>
                </div>
                <div>
                  <span className="block text-[11px] text-slate-500">
                    Fecha del documento
                  </span>
                  <strong className="text-slate-900">
                    {isoDateToDisplay(detail.purchaseDate)}
                  </strong>
                </div>
                <div>
                  <span className="block text-[11px] text-slate-500">
                    Nº de comprobante
                  </span>
                  <strong className="font-mono text-slate-900">
                    {detail.documentNumber ?? "—"}
                  </strong>
                </div>
                <div>
                  <span className="block text-[11px] text-slate-500">
                    Notas
                  </span>
                  <span className="text-slate-800">{detail.notes ?? "—"}</span>
                </div>
              </div>

              {detail.status === "CANCELLED" && (
                <div className="rounded-lg border border-red-200 bg-red-50 px-3.5 py-2.5 text-xs text-red-900">
                  <p className="font-semibold">
                    Anulada el{" "}
                    {detail.cancelledAt
                      ? new Date(detail.cancelledAt).toLocaleString("es-AR")
                      : "—"}
                  </p>
                  <p className="mt-0.5">
                    Motivo: {detail.cancelReason ?? "Sin motivo especificado"}
                  </p>
                </div>
              )}

              <div className="overflow-x-auto rounded-xl border border-slate-200">
                <table className="min-w-full divide-y divide-slate-200 text-left text-xs">
                  <thead className="bg-slate-50 text-slate-600">
                    <tr>
                      <th className="px-3.5 py-2.5 font-semibold">Producto</th>
                      <th className="px-3.5 py-2.5 font-semibold">
                        Presentación / Cant.
                      </th>
                      <th className="px-3.5 py-2.5 text-right font-semibold">
                        Costo
                      </th>
                      <th className="px-3.5 py-2.5 font-semibold">
                        Vencimiento
                      </th>
                      <th className="px-3.5 py-2.5 text-right font-semibold">
                        Subtotal
                      </th>
                    </tr>
                  </thead>
                  <tbody className="divide-y divide-slate-100">
                    {detail.items.map((item) => {
                      const imgUrl = toLocalAssetUrl(item.imagePreviewPath);
                      const prevPackCostCents =
                        item.prevUnitCostMcents !== null
                          ? unitCostMcentsToSaleUnitCents(
                              item.prevUnitCostMcents,
                              item.unitScale,
                              item.unitsPerPack,
                            )
                          : null;

                      return (
                        <tr key={item.id}>
                          <td className="px-3.5 py-2.5">
                            <div className="flex items-center gap-2.5">
                              <div className="flex h-9 w-9 shrink-0 items-center justify-center overflow-hidden rounded-lg border border-slate-200 bg-slate-50">
                                {imgUrl ? (
                                  <img
                                    src={imgUrl}
                                    alt={item.productName}
                                    className="h-full w-full object-contain"
                                  />
                                ) : (
                                  <PhotoIcon className="h-4 w-4 text-slate-400" />
                                )}
                              </div>
                              <div>
                                <div className="flex flex-wrap items-center gap-1.5">
                                  <span className="font-semibold text-slate-900">
                                    {item.productName}
                                  </span>
                                  {item.costIncreasePct !== null && (
                                    <span className="inline-flex items-center gap-1 rounded-full bg-amber-100 px-2 py-0.5 text-[10px] font-semibold text-amber-900">
                                      <ExclamationTriangleIcon className="h-3 w-3 text-amber-700" />
                                      +{item.costIncreasePct}% costo
                                    </span>
                                  )}
                                </div>
                                <p className="font-mono text-[11px] text-slate-400">
                                  {item.presentationBarcode ??
                                    item.productBarcode ??
                                    "Sin código"}
                                </p>
                              </div>
                            </div>
                          </td>

                          <td className="whitespace-nowrap px-3.5 py-2.5 text-slate-800">
                            {item.unitScale > 1 ? (
                              formatQty(
                                item.quantity,
                                item.unitScale,
                                item.unitSymbol,
                              )
                            ) : (
                              <div>
                                <span className="font-medium">
                                  {item.packCount} × {item.presentationName}
                                </span>
                                {item.unitsPerPack > 1 && (
                                  <span className="ml-1 text-[11px] text-slate-500">
                                    ({item.quantity} {item.unitSymbol})
                                  </span>
                                )}
                              </div>
                            )}
                          </td>

                          <td className="whitespace-nowrap px-3.5 py-2.5 text-right text-slate-700">
                            <div>{formatCents(item.packCostCents)}</div>
                            {item.costIncreasePct !== null &&
                              prevPackCostCents !== null && (
                                <div className="text-[11px] text-amber-700">
                                  Antes {formatMoneyCents(prevPackCostCents)}
                                </div>
                              )}
                            {(item.discountBps > 0 || item.ivaBps > 0) && (
                              <div className="mt-0.5 flex flex-wrap justify-end gap-1">
                                {item.discountBps > 0 && (
                                  <span className="rounded-full bg-emerald-100 px-1.5 py-0.5 text-[10px] font-semibold text-emerald-800">
                                    -{formatBpsPercent(item.discountBps)}
                                  </span>
                                )}
                                {item.ivaBps > 0 && (
                                  <span className="rounded-full bg-amber-100 px-1.5 py-0.5 text-[10px] font-semibold text-amber-900">
                                    +{formatBpsPercent(item.ivaBps)} IVA
                                  </span>
                                )}
                              </div>
                            )}
                          </td>

                          <td className="whitespace-nowrap px-3.5 py-2.5 text-slate-700">
                            {item.expiryDate
                              ? isoDateToDisplay(item.expiryDate)
                              : "—"}
                          </td>

                          <td className="whitespace-nowrap px-3.5 py-2.5 text-right font-semibold text-slate-900">
                            {formatCents(item.lineTotalCents)}
                          </td>
                        </tr>
                      );
                    })}
                  </tbody>
                </table>
              </div>

              {detail.priceChanges.length > 0 && (() => {
                const grouped = new Map<
                  string,
                  {
                    productId: string;
                    productName: string;
                    changes: typeof detail.priceChanges;
                  }
                >();
                for (const pc of detail.priceChanges) {
                  let entry = grouped.get(pc.productId);
                  if (!entry) {
                    entry = {
                      productId: pc.productId,
                      productName: pc.productName,
                      changes: [],
                    };
                    grouped.set(pc.productId, entry);
                  }
                  entry.changes.push(pc);
                }
                const groups = Array.from(grouped.values());
                return (
                  <div className="space-y-2 rounded-xl border border-emerald-200 bg-emerald-50/50 p-3.5 text-xs">
                    <h4 className="font-semibold text-emerald-950">
                      Cambios de precio de venta ({detail.priceChanges.length})
                    </h4>
                    <ul className="space-y-1.5 text-emerald-950">
                      {groups.map((grp) => (
                        <li key={grp.productId}>
                          <span className="font-semibold">
                            {grp.productName}:{" "}
                          </span>
                          <span>
                            {grp.changes
                              .map((ch) => {
                                const prev =
                                  ch.prevPriceCents !== null
                                    ? `${formatMoneyCents(ch.prevPriceCents)} → `
                                    : "Sin precio → ";
                                return `${ch.presentationName} ${prev}${formatMoneyCents(ch.newPriceCents)}`;
                              })
                              .join(" · ")}
                          </span>
                        </li>
                      ))}
                    </ul>
                  </div>
                );
              })()}
            </>
          ) : null}
        </div>

        <div className="flex flex-wrap items-center justify-between gap-3 border-t border-slate-200 bg-slate-50 px-5 py-3.5">
          <div className="text-xs text-slate-600">
            Total compra:{" "}
            <strong className="text-base text-slate-900">
              {detail ? formatCents(detail.totalCents) : "$0,00"}
            </strong>
          </div>

          <div className="flex items-center gap-2">
            {detail?.status === "COMPLETED" && (
              <button
                type="button"
                onClick={() => onRequestCancel(detail.id)}
                className="inline-flex items-center gap-1.5 rounded-lg border border-red-200 bg-white px-3.5 py-2 text-xs font-semibold text-red-700 hover:bg-red-50"
              >
                <NoSymbolIcon className="h-4 w-4" />
                Anular compra
              </button>
            )}
            <button
              type="button"
              onClick={onClose}
              className="rounded-lg bg-slate-900 px-4 py-2 text-xs font-semibold text-white hover:bg-slate-800"
            >
              Cerrar
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
