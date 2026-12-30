import { useEffect, useState } from "react";
import {
  ArrowTopRightOnSquareIcon,
  CheckCircleIcon,
  ExclamationTriangleIcon,
  XMarkIcon,
} from "@heroicons/react/24/outline";
import { formatCents, formatQty } from "../../../api/tauri";
import {
  formatBackendError,
  purchasesApi,
  type CancelPurchaseResultDto,
  type PurchaseCancelCheckDto,
} from "../api/purchasesApi";
import {
  formatMoneyCents,
  isoDateToDisplay,
  unitCostMcentsToSaleUnitCents,
} from "../utils/expiryDate";

interface CancelPurchaseModalProps {
  purchaseId: string | null;
  onClose: () => void;
  onCancelled: (result: CancelPurchaseResultDto) => Promise<void>;
  onGoToProduct?: (productId: string) => void;
}

export function CancelPurchaseModal({
  purchaseId,
  onClose,
  onCancelled,
  onGoToProduct,
}: CancelPurchaseModalProps) {
  const [check, setCheck] = useState<PurchaseCancelCheckDto | null>(null);
  const [cancelResult, setCancelResult] =
    useState<CancelPurchaseResultDto | null>(null);
  const [loading, setLoading] = useState(false);
  const [reason, setReason] = useState("");
  const [submitting, setSubmitting] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!purchaseId) return;
    setCheck(null);
    setCancelResult(null);
    setReason("");
    setError(null);
    setLoading(true);
    purchasesApi
      .purchaseCancelCheck(purchaseId)
      .then((res) => setCheck(res))
      .catch((err) => setError(formatBackendError(err)))
      .finally(() => setLoading(false));
  }, [purchaseId]);

  if (!purchaseId) return null;

  const cleanReasonLen = reason.trim().replace(/\s+/g, " ").length;
  const isReasonValid = cleanReasonLen >= 3 && cleanReasonLen <= 200;

  async function handleConfirm(e: React.FormEvent) {
    e.preventDefault();
    if (!purchaseId || !check?.canCancel) return;
    if (!isReasonValid) {
      setError("El motivo debe tener entre 3 y 200 caracteres.");
      return;
    }

    setSubmitting(true);
    setError(null);
    try {
      const result = await purchasesApi.purchaseCancel(purchaseId, reason);
      setCancelResult(result);
      await onCancelled(result);
    } catch (err) {
      setError(formatBackendError(err));
    } finally {
      setSubmitting(false);
    }
  }

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-slate-900/60 p-4">
      <form
        onSubmit={handleConfirm}
        className="flex max-h-[90vh] w-full max-w-xl flex-col rounded-xl bg-white shadow-xl"
      >
        <div className="flex items-center justify-between border-b border-slate-200 px-5 py-4">
          <h3 className="text-base font-semibold text-slate-900">
            {cancelResult ? "Compra anulada" : "Anular compra"}
          </h3>
          <button
            type="button"
            onClick={onClose}
            className="rounded-lg p-1 text-slate-500 hover:bg-slate-100 hover:text-slate-900"
          >
            <XMarkIcon className="h-5 w-5" />
          </button>
        </div>

        <div className="flex-1 space-y-4 overflow-y-auto px-5 py-4 text-xs">
          {error && (
            <div className="rounded-lg border border-red-200 bg-red-50 px-3 py-2 font-medium text-red-700">
              {error}
            </div>
          )}

          {cancelResult ? (
            <div className="space-y-4">
              <div className="flex items-start gap-2 rounded-lg border border-emerald-200 bg-emerald-50 px-3.5 py-2.5 text-emerald-950">
                <CheckCircleIcon className="mt-0.5 h-4 w-4 shrink-0 text-emerald-600" />
                <div>
                  <p className="font-semibold">
                    La compra fue anulada y se revirtió el stock ingresado.
                  </p>
                  <p className="mt-0.5 text-[11px] text-emerald-800">
                    Comprobante:{" "}
                    {cancelResult.purchase.documentNumber ?? "Sin comprobante"}{" "}
                    · Motivo: {cancelResult.purchase.cancelReason}
                  </p>
                </div>
              </div>

              {cancelResult.revertedCosts.length > 0 && (
                <div className="space-y-1.5 rounded-lg border border-slate-200 bg-slate-50 p-3">
                  <h4 className="font-semibold text-slate-800">
                    Costos revertidos ({cancelResult.revertedCosts.length})
                  </h4>
                  <ul className="space-y-1">
                    {cancelResult.revertedCosts.map((rc) => {
                      const fromCents = unitCostMcentsToSaleUnitCents(
                        rc.fromUnitCostMcents,
                        rc.unitScale,
                        1,
                      );
                      const toCents =
                        rc.toUnitCostMcents !== null
                          ? unitCostMcentsToSaleUnitCents(
                              rc.toUnitCostMcents,
                              rc.unitScale,
                              1,
                            )
                          : null;
                      return (
                        <li
                          key={rc.productId}
                          className="flex flex-wrap items-center justify-between gap-2 text-slate-700"
                        >
                          <span className="font-medium text-slate-900">
                            {rc.productName}
                          </span>
                          <span>
                            {formatMoneyCents(fromCents)}/{rc.unitSymbol} →{" "}
                            <strong className="text-slate-900">
                              {toCents !== null
                                ? `${formatMoneyCents(toCents)}/${rc.unitSymbol}`
                                : "Sin costo vigente"}
                            </strong>
                          </span>
                        </li>
                      );
                    })}
                  </ul>
                </div>
              )}

              {cancelResult.revertedSalePrices.length > 0 && (() => {
                const grouped = new Map<
                  string,
                  {
                    productId: string;
                    productName: string;
                    items: typeof cancelResult.revertedSalePrices;
                  }
                >();
                for (const rsp of cancelResult.revertedSalePrices) {
                  let entry = grouped.get(rsp.productId);
                  if (!entry) {
                    entry = {
                      productId: rsp.productId,
                      productName: rsp.productName,
                      items: [],
                    };
                    grouped.set(rsp.productId, entry);
                  }
                  entry.items.push(rsp);
                }
                const groups = Array.from(grouped.values());
                return (
                  <div className="space-y-1.5 rounded-lg border border-slate-200 bg-slate-50 p-3">
                    <h4 className="font-semibold text-slate-800">
                      Precios de venta revertidos (
                      {cancelResult.revertedSalePrices.length})
                    </h4>
                    <ul className="space-y-1.5 text-slate-700">
                      {groups.map((grp) => (
                        <li key={grp.productId}>
                          <span className="font-medium text-slate-900">
                            {grp.productName}:{" "}
                          </span>
                          <span>
                            {grp.items
                              .map((rsp) => {
                                const toLabel =
                                  rsp.toPriceCents !== null
                                    ? formatMoneyCents(rsp.toPriceCents)
                                    : "Sin precio vigente";
                                return `${rsp.presentationName} ${formatMoneyCents(rsp.fromPriceCents)} → ${toLabel}`;
                              })
                              .join(" · ")}
                          </span>
                        </li>
                      ))}
                    </ul>
                  </div>
                );
              })()}

              {cancelResult.review.length > 0 && (
                <div className="space-y-2 rounded-lg border border-amber-300 bg-amber-50 p-3 text-amber-950">
                  <div className="flex items-start gap-2">
                    <ExclamationTriangleIcon className="mt-0.5 h-4 w-4 shrink-0 text-amber-600" />
                    <div>
                      <h4 className="font-semibold">
                        Revisar precio de venta ({cancelResult.review.length})
                      </h4>
                      <p className="text-[11px] text-amber-900">
                        Estos productos volvieron a un costo anterior, pero su
                        precio de venta quedó intacto porque se mantuvo o editó
                        manualmente.
                      </p>
                    </div>
                  </div>
                  <div className="space-y-1.5">
                    {cancelResult.review.map((rv) => {
                      const prevCost =
                        rv.toUnitCostMcents !== null
                          ? unitCostMcentsToSaleUnitCents(
                              rv.toUnitCostMcents,
                              rv.unitScale,
                              1,
                            )
                          : null;
                      return (
                        <div
                          key={rv.productId}
                          className="flex flex-wrap items-center justify-between gap-2 rounded border border-amber-200 bg-white px-2.5 py-2"
                        >
                          <div>
                            <div className="font-semibold text-slate-900">
                              {rv.productName}
                            </div>
                            <div className="text-[11px] text-slate-600">
                              Costo restaurado:{" "}
                              {prevCost !== null
                                ? `${formatMoneyCents(prevCost)}/${rv.unitSymbol}`
                                : "—"}{" "}
                              · Venta actual:{" "}
                              {rv.currentBaseSalePriceCents !== null
                                ? formatMoneyCents(rv.currentBaseSalePriceCents)
                                : "—"}
                            </div>
                          </div>
                          {onGoToProduct && (
                            <button
                              type="button"
                              onClick={() => {
                                onGoToProduct(rv.productId);
                                onClose();
                              }}
                              className="inline-flex items-center gap-1 rounded-md border border-slate-300 bg-white px-2.5 py-1 text-[11px] font-semibold text-slate-800 hover:bg-slate-100"
                            >
                              Ir al producto
                              <ArrowTopRightOnSquareIcon className="h-3.5 w-3.5" />
                            </button>
                          )}
                        </div>
                      );
                    })}
                  </div>
                </div>
              )}

              {cancelResult.revertedCosts.length === 0 &&
                cancelResult.revertedSalePrices.length === 0 &&
                cancelResult.review.length === 0 && (
                  <p className="rounded-lg border border-slate-200 bg-slate-50 px-3 py-2 text-slate-600">
                    No fue necesario revertir costos ni precios vigentes porque ya
                    había compras posteriores o precios manuales activos.
                  </p>
                )}
            </div>
          ) : loading ? (
            <div className="py-8 text-center text-slate-500">
              Verificando estado de lotes...
            </div>
          ) : check ? (
            <>
              <div className="rounded-lg border border-slate-200 bg-slate-50 p-3 space-y-1">
                <div className="flex items-center justify-between">
                  <span className="text-slate-500">Proveedor</span>
                  <strong className="text-slate-900">
                    {check.supplierName}
                  </strong>
                </div>
                <div className="flex items-center justify-between">
                  <span className="text-slate-500">Fecha documento</span>
                  <span className="text-slate-900">
                    {isoDateToDisplay(check.purchaseDate)}
                  </span>
                </div>
                <div className="flex items-center justify-between">
                  <span className="text-slate-500">Comprobante</span>
                  <span className="font-mono text-slate-900">
                    {check.documentNumber ?? "Sin comprobante"}
                  </span>
                </div>
                <div className="flex items-center justify-between border-t border-slate-200 pt-1.5">
                  <span className="font-medium text-slate-700">Total</span>
                  <strong className="text-sm text-slate-900">
                    {formatCents(check.totalCents)}
                  </strong>
                </div>
              </div>

              <div>
                <p className="font-semibold text-slate-700">
                  Productos en esta compra ({check.affectedProducts.length}):
                </p>
                <p className="mt-1 text-slate-600">
                  {check.affectedProducts.join(" · ")}
                </p>
              </div>

              {!check.canCancel ? (
                <div className="rounded-lg border border-red-200 bg-red-50 p-3 space-y-2 text-red-900">
                  <div className="flex items-start gap-2">
                    <ExclamationTriangleIcon className="mt-0.5 h-4 w-4 shrink-0 text-red-600" />
                    <p className="font-medium">
                      {check.statusReason ??
                        "Esta compra no se puede anular porque ya se movió stock."}
                    </p>
                  </div>
                  {check.blockingBatches.length > 0 && (
                    <div className="overflow-hidden rounded border border-red-200 bg-white">
                      <table className="min-w-full divide-y divide-red-100 text-[11px]">
                        <thead className="bg-red-50/70 text-red-900">
                          <tr>
                            <th className="px-2.5 py-1.5 text-left font-semibold">
                              Producto
                            </th>
                            <th className="px-2.5 py-1.5 text-left font-semibold">
                              Vto.
                            </th>
                            <th className="px-2.5 py-1.5 text-right font-semibold">
                              Original
                            </th>
                            <th className="px-2.5 py-1.5 text-right font-semibold">
                              Actual
                            </th>
                          </tr>
                        </thead>
                        <tbody className="divide-y divide-red-100">
                          {check.blockingBatches.map((b) => (
                            <tr key={b.batchId}>
                              <td className="px-2.5 py-1.5 font-medium text-slate-900">
                                {b.productName}
                              </td>
                              <td className="px-2.5 py-1.5 text-slate-600">
                                {b.expiryDate
                                  ? isoDateToDisplay(b.expiryDate)
                                  : "—"}
                              </td>
                              <td className="px-2.5 py-1.5 text-right text-slate-700">
                                {formatQty(
                                  b.originalQuantity,
                                  b.unitScale,
                                  b.unitSymbol,
                                )}
                              </td>
                              <td className="px-2.5 py-1.5 text-right font-semibold text-red-700">
                                {formatQty(
                                  b.currentQuantity,
                                  b.unitScale,
                                  b.unitSymbol,
                                )}
                              </td>
                            </tr>
                          ))}
                        </tbody>
                      </table>
                    </div>
                  )}
                </div>
              ) : (
                <div className="space-y-2">
                  <div className="rounded-lg border border-amber-200 bg-amber-50 px-3 py-2 text-amber-950">
                    Todos los lotes siguen intactos. Al anular, sus cantidades
                    pasarán a 0 con movimiento <span className="font-mono">PURCHASE_CANCEL</span>.
                    Esta acción no se puede deshacer.
                  </div>
                  <div>
                    <label className="block font-semibold text-slate-800">
                      Motivo de anulación * (3 a 200 caracteres)
                    </label>
                    <textarea
                      rows={3}
                      required
                      maxLength={200}
                      value={reason}
                      onChange={(e) => setReason(e.target.value)}
                      placeholder="Ej: Error al cargar cantidades o proveedor equivocado..."
                      className="mt-1 w-full rounded-lg border border-slate-300 px-3 py-2 text-xs text-slate-900 focus:border-slate-900 focus:outline-none"
                    />
                  </div>
                </div>
              )}
            </>
          ) : null}
        </div>

        <div className="flex items-center justify-end gap-2 border-t border-slate-200 bg-slate-50 px-5 py-3">
          {cancelResult ? (
            <button
              type="button"
              onClick={onClose}
              className="rounded-lg bg-slate-900 px-4 py-2 text-xs font-semibold text-white hover:bg-slate-800"
            >
              Cerrar
            </button>
          ) : (
            <>
              <button
                type="button"
                onClick={onClose}
                className="rounded-lg border border-slate-300 bg-white px-3.5 py-2 text-xs font-medium text-slate-700 hover:bg-slate-100"
              >
                {check?.canCancel ? "Volver" : "Cerrar"}
              </button>
              {check?.canCancel && (
                <button
                  type="submit"
                  disabled={submitting || !isReasonValid}
                  className="rounded-lg bg-red-600 px-4 py-2 text-xs font-semibold text-white hover:bg-red-700 disabled:opacity-40"
                >
                  {submitting ? "Anulando..." : "Confirmar anulación"}
                </button>
              )}
            </>
          )}
        </div>
      </form>
    </div>
  );
}
