import { useEffect, useState } from "react";
import {
  ExclamationTriangleIcon,
  LockClosedIcon,
  XMarkIcon,
} from "@heroicons/react/24/outline";
import { formatQty } from "../../../api/tauri";
import { useAdmin } from "../../../shared/context/AdminContext";
import { formatBackendError } from "../../purchases/api/purchasesApi";
import {
  formatMoneyCents,
  isoDateToDisplay,
} from "../../purchases/utils/expiryDate";
import {
  inventoryApi,
  type InventoryBatchDto,
  type InventoryStockItemDto,
} from "../api/inventoryApi";
import {
  baseUnitsToQtyInput,
  formatSignedQty,
  isAdminRequiredError,
  qtyInputToBaseUnits,
} from "../utils/inventoryFormat";

export type BatchActionMode = "waste" | "adjust";

interface BatchActionModalProps {
  open: boolean;
  initialMode: BatchActionMode;
  product: InventoryStockItemDto | null;
  batch: InventoryBatchDto | null;
  onClose: () => void;
  onSaved: (message: string) => Promise<void> | void;
}

export function BatchActionModal({
  open,
  initialMode,
  product,
  batch,
  onClose,
  onSaved,
}: BatchActionModalProps) {
  const { status: adminStatus, openAdminModal, refreshStatus } = useAdmin();
  const [mode, setMode] = useState<BatchActionMode>(initialMode);
  const [wasteReason, setWasteReason] = useState<
    "WASTE_EXPIRED" | "WASTE_DAMAGED"
  >("WASTE_EXPIRED");
  const [wasteQtyInput, setWasteQtyInput] = useState("");
  const [adjustQtyInput, setAdjustQtyInput] = useState("");
  const [note, setNote] = useState("");
  const [submitting, setSubmitting] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!open || !product || !batch) return;
    setMode(initialMode);
    setWasteReason(batch.isExpired ? "WASTE_EXPIRED" : "WASTE_DAMAGED");
    setWasteQtyInput(baseUnitsToQtyInput(batch.quantity, product.unitScale));
    setAdjustQtyInput(baseUnitsToQtyInput(batch.quantity, product.unitScale));
    setNote("");
    setError(null);
  }, [open, initialMode, product, batch]);

  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape" && !submitting) {
        onClose();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open, submitting, onClose]);

  if (!open || !product || !batch) return null;

  const parsedWasteQty = qtyInputToBaseUnits(wasteQtyInput, product.unitScale);
  const parsedAdjustQty = qtyInputToBaseUnits(
    adjustQtyInput,
    product.unitScale,
  );
  const remainingAfterWaste =
    parsedWasteQty !== null ? batch.quantity - parsedWasteQty : null;
  const adjustDelta =
    parsedAdjustQty !== null ? parsedAdjustQty - batch.quantity : null;

  const costImpactPreviewCents =
    batch.unitCostMcents !== undefined && adjustDelta !== null
      ? Math.round((Math.abs(adjustDelta) * batch.unitCostMcents) / 1000) *
        (adjustDelta >= 0 ? 1 : -1)
      : null;

  const wasteCostPreviewCents =
    batch.unitCostMcents !== undefined &&
    parsedWasteQty !== null &&
    parsedWasteQty > 0
      ? -Math.round((parsedWasteQty * batch.unitCostMcents) / 1000)
      : null;

  async function handleSubmit(e: React.FormEvent) {
    e.preventDefault();
    if (!product || !batch) return;
    setError(null);

    if (mode === "waste") {
      if (parsedWasteQty === null || parsedWasteQty <= 0) {
        setError("Ingresá una cantidad mayor a 0.");
        return;
      }
      if (parsedWasteQty > batch.quantity) {
        setError(
          `No podés dar de baja más de lo disponible (${formatQty(batch.quantity, product.unitScale, product.unitSymbol)}).`,
        );
        return;
      }
      if (wasteReason === "WASTE_DAMAGED" && note.trim() === "") {
        setError("Indicá un motivo o nota para la baja por rotura/daño.");
        return;
      }

      setSubmitting(true);
      try {
        await inventoryApi.inventoryBatchAction({
          batchId: batch.id,
          kind: wasteReason,
          quantity: parsedWasteQty,
          note: note.trim() || null,
        });
        await onSaved(
          wasteReason === "WASTE_EXPIRED"
            ? `Merma por vencimiento registrada en "${product.name}".`
            : `Merma por rotura registrada en "${product.name}".`,
        );
        onClose();
      } catch (err) {
        setError(formatBackendError(err));
      } finally {
        setSubmitting(false);
      }
      return;
    }

    // Adjust mode (admin-gated)
    if (!adminStatus.unlocked) {
      openAdminModal("auto");
      return;
    }
    if (parsedAdjustQty === null || parsedAdjustQty < 0) {
      setError("Ingresá una nueva cantidad válida (0 o mayor).");
      return;
    }
    if (parsedAdjustQty === batch.quantity) {
      setError("La nueva cantidad es igual a la actual.");
      return;
    }
    if (note.trim() === "") {
      setError("Indicá un motivo o nota para el ajuste manual.");
      return;
    }

    setSubmitting(true);
    try {
      await inventoryApi.inventoryBatchAction({
        batchId: batch.id,
        kind: "MANUAL_ADJUSTMENT",
        newQuantity: parsedAdjustQty,
        note: note.trim(),
      });
      await refreshStatus();
      await onSaved(`Ajuste manual aplicado en "${product.name}".`);
      onClose();
    } catch (err) {
      if (isAdminRequiredError(err)) {
        await refreshStatus();
        openAdminModal("auto");
      } else {
        setError(formatBackendError(err));
      }
    } finally {
      setSubmitting(false);
    }
  }

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-slate-900/50 p-4"
      onClick={(e) => {
        if (e.target === e.currentTarget && !submitting) {
          onClose();
        }
      }}
    >
      <form
        onSubmit={handleSubmit}
        role="dialog"
        aria-modal="true"
        className="flex w-full max-w-lg flex-col rounded-xl border border-slate-200 bg-white shadow-xl"
      >
        <div className="flex items-start justify-between gap-3 border-b border-slate-200 px-5 py-4">
          <div>
            <h3 className="text-base font-semibold text-slate-900">
              {product.name}
            </h3>
            <p className="mt-0.5 text-xs text-slate-500">
              Lote:{" "}
              <strong className="text-slate-700">
                {batch.expiryDate
                  ? `Vence ${isoDateToDisplay(batch.expiryDate)}`
                  : "No perecedero"}
              </strong>{" "}
              · Disponible:{" "}
              <strong className="text-slate-700">
                {formatQty(
                  batch.quantity,
                  product.unitScale,
                  product.unitSymbol,
                )}
              </strong>
            </p>
          </div>
          <button
            type="button"
            onClick={onClose}
            disabled={submitting}
            className="rounded-lg p-1.5 text-slate-500 hover:bg-slate-100 hover:text-slate-900"
          >
            <XMarkIcon className="h-5 w-5" />
          </button>
        </div>

        <div className="space-y-4 p-5">
          <div className="grid grid-cols-2 gap-1 rounded-lg border border-slate-200 bg-slate-100 p-1 text-xs font-semibold">
            <button
              type="button"
              onClick={() => {
                setMode("waste");
                setError(null);
              }}
              className={`rounded-md px-3 py-1.5 transition ${
                mode === "waste"
                  ? "bg-white text-slate-900 shadow-xs"
                  : "text-slate-600 hover:text-slate-900"
              }`}
            >
              Merma / Baja
            </button>
            <button
              type="button"
              onClick={() => {
                setMode("adjust");
                setError(null);
              }}
              className={`inline-flex items-center justify-center gap-1.5 rounded-md px-3 py-1.5 transition ${
                mode === "adjust"
                  ? "bg-white text-slate-900 shadow-xs"
                  : "text-slate-600 hover:text-slate-900"
              }`}
            >
              {!adminStatus.unlocked && (
                <LockClosedIcon className="h-3.5 w-3.5 text-slate-400" />
              )}
              <span>Ajuste manual</span>
            </button>
          </div>

          {error && (
            <div className="rounded-lg border border-red-200 bg-red-50 px-3 py-2 text-xs font-medium text-red-700">
              {error}
            </div>
          )}

          {mode === "waste" ? (
            <div className="space-y-3">
              <div>
                <span className="mb-1 block text-xs font-medium text-slate-700">
                  Motivo de la baja
                </span>
                <div className="grid grid-cols-2 gap-2">
                  <button
                    type="button"
                    onClick={() => setWasteReason("WASTE_EXPIRED")}
                    className={`rounded-lg border px-3 py-2 text-left text-xs font-semibold transition ${
                      wasteReason === "WASTE_EXPIRED"
                        ? "border-red-400 bg-red-50 text-red-900"
                        : "border-slate-200 bg-white text-slate-700 hover:bg-slate-50"
                    }`}
                  >
                    Vencimiento
                    <span className="block text-[10px] font-normal text-slate-500">
                      Mercadería vencida
                    </span>
                  </button>
                  <button
                    type="button"
                    onClick={() => setWasteReason("WASTE_DAMAGED")}
                    className={`rounded-lg border px-3 py-2 text-left text-xs font-semibold transition ${
                      wasteReason === "WASTE_DAMAGED"
                        ? "border-rose-400 bg-rose-50 text-rose-900"
                        : "border-slate-200 bg-white text-slate-700 hover:bg-slate-50"
                    }`}
                  >
                    Rotura / Daño
                    <span className="block text-[10px] font-normal text-slate-500">
                      Envase roto, derrame, etc.
                    </span>
                  </button>
                </div>
              </div>

              <div>
                <div className="flex items-center justify-between">
                  <label
                    htmlFor="waste-qty-input"
                    className="text-xs font-medium text-slate-700"
                  >
                    Cantidad a dar de baja ({product.unitSymbol}) *
                  </label>
                  <button
                    type="button"
                    onClick={() =>
                      setWasteQtyInput(
                        baseUnitsToQtyInput(batch.quantity, product.unitScale),
                      )
                    }
                    className="text-[11px] font-semibold text-sky-700 hover:underline"
                  >
                    Todo el lote
                  </button>
                </div>
                <input
                  id="waste-qty-input"
                  type="number"
                  min={product.unitScale > 1 ? "0.001" : "1"}
                  step={product.unitScale > 1 ? "0.001" : "1"}
                  required
                  value={wasteQtyInput}
                  onChange={(e) => setWasteQtyInput(e.target.value)}
                  className="mt-1 w-full rounded-lg border border-slate-300 bg-white px-3 py-2 text-sm font-semibold text-slate-900 focus:border-slate-900 focus:outline-none"
                />
                {remainingAfterWaste !== null && remainingAfterWaste >= 0 && (
                  <p className="mt-1 text-[11px] text-slate-500">
                    Quedará en el lote:{" "}
                    <strong className="text-slate-700">
                      {formatQty(
                        remainingAfterWaste,
                        product.unitScale,
                        product.unitSymbol,
                      )}
                    </strong>
                    {wasteCostPreviewCents !== null && (
                      <span>
                        {" "}
                        · Impacto estimado:{" "}
                        <strong className="text-red-700">
                          {formatMoneyCents(wasteCostPreviewCents)}
                        </strong>
                      </span>
                    )}
                  </p>
                )}
              </div>

              <div>
                <label
                  htmlFor="waste-note-input"
                  className="block text-xs font-medium text-slate-700"
                >
                  Nota{" "}
                  {wasteReason === "WASTE_DAMAGED" ? "(obligatoria) *" : "(opcional)"}
                </label>
                <textarea
                  id="waste-note-input"
                  rows={2}
                  required={wasteReason === "WASTE_DAMAGED"}
                  value={note}
                  onChange={(e) => setNote(e.target.value)}
                  placeholder={
                    wasteReason === "WASTE_EXPIRED"
                      ? "Ej: Retirado de góndola por vencimiento"
                      : "Ej: Envase pinchado al descargar"
                  }
                  className="mt-1 w-full rounded-lg border border-slate-300 bg-white px-3 py-2 text-xs text-slate-900 focus:border-slate-900 focus:outline-none"
                />
              </div>
            </div>
          ) : !adminStatus.unlocked ? (
            <div className="space-y-3 rounded-lg border border-amber-200 bg-amber-50 p-4 text-xs text-amber-950">
              <div className="flex items-start gap-2.5">
                <LockClosedIcon className="mt-0.5 h-5 w-5 shrink-0 text-amber-700" />
                <div>
                  <p className="font-semibold">
                    Se requiere Modo Administrador
                  </p>
                  <p className="mt-0.5 text-amber-900/90">
                    Para corregir manualmente el stock de un lote (sumar o
                    restar sin merma), activá el modo administrador.
                  </p>
                </div>
              </div>
              <button
                type="button"
                onClick={() => openAdminModal("auto")}
                className="rounded-lg bg-amber-900 px-3.5 py-2 text-xs font-semibold text-white hover:bg-amber-800"
              >
                Activar Modo Administrador
              </button>
            </div>
          ) : (
            <div className="space-y-3">
              <div className="flex items-start gap-2 rounded-lg border border-slate-200 bg-slate-50 px-3 py-2 text-[11px] text-slate-600">
                <ExclamationTriangleIcon className="mt-0.5 h-4 w-4 shrink-0 text-slate-500" />
                <span>
                  Ingresá la <strong>cantidad exacta real</strong> que hay en
                  este lote. Se registrará un movimiento de auditoría con la
                  diferencia.
                </span>
              </div>

              <div>
                <label
                  htmlFor="adjust-qty-input"
                  className="block text-xs font-medium text-slate-700"
                >
                  Nueva cantidad exacta ({product.unitSymbol}) *
                </label>
                <input
                  id="adjust-qty-input"
                  type="number"
                  min="0"
                  step={product.unitScale > 1 ? "0.001" : "1"}
                  required
                  value={adjustQtyInput}
                  onChange={(e) => setAdjustQtyInput(e.target.value)}
                  className="mt-1 w-full rounded-lg border border-slate-300 bg-white px-3 py-2 text-sm font-semibold text-slate-900 focus:border-slate-900 focus:outline-none"
                />
                {adjustDelta !== null && (
                  <p className="mt-1 text-[11px] text-slate-500">
                    Diferencia:{" "}
                    <strong
                      className={
                        adjustDelta > 0
                          ? "text-emerald-700"
                          : adjustDelta < 0
                            ? "text-red-700"
                            : "text-slate-600"
                      }
                    >
                      {formatSignedQty(
                        adjustDelta,
                        product.unitScale,
                        product.unitSymbol,
                      )}
                    </strong>
                    {costImpactPreviewCents !== null && adjustDelta !== 0 && (
                      <span>
                        {" "}
                        · Impacto costo:{" "}
                        <strong className="text-slate-800">
                          {costImpactPreviewCents > 0 ? "+" : ""}
                          {formatMoneyCents(costImpactPreviewCents)}
                        </strong>
                      </span>
                    )}
                  </p>
                )}
              </div>

              <div>
                <label
                  htmlFor="adjust-note-input"
                  className="block text-xs font-medium text-slate-700"
                >
                  Motivo / nota (obligatoria) *
                </label>
                <textarea
                  id="adjust-note-input"
                  rows={2}
                  required
                  value={note}
                  onChange={(e) => setNote(e.target.value)}
                  placeholder="Ej: Diferencia detectada al ordenar depósito"
                  className="mt-1 w-full rounded-lg border border-slate-300 bg-white px-3 py-2 text-xs text-slate-900 focus:border-slate-900 focus:outline-none"
                />
              </div>
            </div>
          )}
        </div>

        <div className="flex items-center justify-end gap-2 border-t border-slate-200 bg-slate-50 px-5 py-3">
          <button
            type="button"
            onClick={onClose}
            disabled={submitting}
            className="rounded-lg border border-slate-300 bg-white px-3.5 py-2 text-xs font-medium text-slate-700 hover:bg-slate-100"
          >
            Cancelar
          </button>
          {(mode === "waste" || adminStatus.unlocked) && (
            <button
              type="submit"
              disabled={submitting}
              className={`rounded-lg px-4 py-2 text-xs font-semibold text-white disabled:opacity-50 ${
                mode === "waste"
                  ? "bg-red-700 hover:bg-red-800"
                  : "bg-slate-900 hover:bg-slate-800"
              }`}
            >
              {submitting
                ? "Guardando..."
                : mode === "waste"
                  ? "Registrar baja"
                  : "Aplicar ajuste"}
            </button>
          )}
        </div>
      </form>
    </div>
  );
}
