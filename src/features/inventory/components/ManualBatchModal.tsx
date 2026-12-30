import { useEffect, useState } from "react";
import { LockClosedIcon, XMarkIcon } from "@heroicons/react/24/outline";
import { useAdmin } from "../../../shared/context/AdminContext";
import { formatBackendError } from "../../purchases/api/purchasesApi";
import {
  centsToPesosInput,
  formatExpiryDateInput,
  parseFastExpiryDate,
  pesosInputToCents,
} from "../../purchases/utils/expiryDate";
import {
  inventoryApi,
  type InventoryStockItemDto,
} from "../api/inventoryApi";
import {
  isAdminRequiredError,
  qtyInputToBaseUnits,
} from "../utils/inventoryFormat";

interface ManualBatchModalProps {
  open: boolean;
  product: InventoryStockItemDto | null;
  onClose: () => void;
  onSaved: (message: string) => Promise<void> | void;
}

export function ManualBatchModal({
  open,
  product,
  onClose,
  onSaved,
}: ManualBatchModalProps) {
  const { status: adminStatus, openAdminModal, refreshStatus } = useAdmin();
  const [qtyInput, setQtyInput] = useState("");
  const [expiryInput, setExpiryInput] = useState("");
  const [unitCostPesos, setUnitCostPesos] = useState("");
  const [note, setNote] = useState("");
  const [submitting, setSubmitting] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!open || !product) return;
    setQtyInput(product.unitScale > 1 ? "1" : "1");
    setExpiryInput("");
    setUnitCostPesos(
      product.lastUnitCostCents !== undefined
        ? centsToPesosInput(product.lastUnitCostCents)
        : "",
    );
    setNote("");
    setError(null);
  }, [open, product]);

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

  if (!open || !product) return null;

  async function handleSubmit(e: React.FormEvent) {
    e.preventDefault();
    if (!product) return;
    setError(null);

    if (!adminStatus.unlocked) {
      openAdminModal("auto");
      return;
    }

    const quantity = qtyInputToBaseUnits(qtyInput, product.unitScale);
    if (quantity === null || quantity <= 0) {
      setError("Ingresá una cantidad mayor a 0.");
      return;
    }

    let expiryIso: string | null = null;
    if (product.isPerishable) {
      const parsedExp = parseFastExpiryDate(expiryInput, {
        mustBeAfterToday: false,
      });
      if (!parsedExp.ok) {
        setError(parsedExp.error);
        return;
      }
      expiryIso = parsedExp.isoDate;
    }

    let unitCostCents: number | null = null;
    if (unitCostPesos.trim() !== "") {
      const parsedCost = pesosInputToCents(unitCostPesos);
      if (parsedCost === null || parsedCost < 0) {
        setError("Ingresá un costo unitario válido en pesos.");
        return;
      }
      unitCostCents = parsedCost;
    }

    if (note.trim() === "") {
      setError("Indicá un motivo o nota para crear el lote manual.");
      return;
    }

    setSubmitting(true);
    try {
      await inventoryApi.inventoryAddManualBatch({
        productId: product.productId,
        quantity,
        expiryDate: expiryIso,
        unitCostCents,
        note: note.trim(),
      });
      await refreshStatus();
      await onSaved(`Lote manual agregado a "${product.name}".`);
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
              Agregar lote manual
            </h3>
            <p className="mt-0.5 text-xs text-slate-500">
              {product.name}
              {product.brand ? ` · ${product.brand}` : ""}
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
          {error && (
            <div className="rounded-lg border border-red-200 bg-red-50 px-3 py-2 text-xs font-medium text-red-700">
              {error}
            </div>
          )}

          {!adminStatus.unlocked ? (
            <div className="space-y-3 rounded-lg border border-amber-200 bg-amber-50 p-4 text-xs text-amber-950">
              <div className="flex items-start gap-2.5">
                <LockClosedIcon className="mt-0.5 h-5 w-5 shrink-0 text-amber-700" />
                <div>
                  <p className="font-semibold">
                    Se requiere Modo Administrador
                  </p>
                  <p className="mt-0.5 text-amber-900/90">
                    Crear un lote manual suma stock fuera de un ingreso de
                    compra y requiere clave de administrador.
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
              <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                <div>
                  <label
                    htmlFor="manual-batch-qty"
                    className="block text-xs font-medium text-slate-700"
                  >
                    Cantidad ({product.unitSymbol}) *
                  </label>
                  <input
                    id="manual-batch-qty"
                    type="number"
                    min={product.unitScale > 1 ? "0.001" : "1"}
                    step={product.unitScale > 1 ? "0.001" : "1"}
                    required
                    value={qtyInput}
                    onChange={(e) => setQtyInput(e.target.value)}
                    className="mt-1 w-full rounded-lg border border-slate-300 bg-white px-3 py-2 text-sm font-semibold text-slate-900 focus:border-slate-900 focus:outline-none"
                  />
                </div>

                <div>
                  <label
                    htmlFor="manual-batch-cost"
                    className="block text-xs font-medium text-slate-700"
                  >
                    Costo por {product.unitSymbol} ($)
                  </label>
                  <input
                    id="manual-batch-cost"
                    type="number"
                    min="0"
                    step="0.01"
                    value={unitCostPesos}
                    onChange={(e) => setUnitCostPesos(e.target.value)}
                    placeholder="Opcional (usa último costo)"
                    className="mt-1 w-full rounded-lg border border-slate-300 bg-white px-3 py-2 text-sm font-semibold text-slate-900 focus:border-slate-900 focus:outline-none"
                  />
                </div>
              </div>

              {product.isPerishable ? (
                <div>
                  <label
                    htmlFor="manual-batch-expiry"
                    className="block text-xs font-medium text-slate-700"
                  >
                    Fecha de vencimiento *
                  </label>
                  <input
                    id="manual-batch-expiry"
                    type="text"
                    inputMode="numeric"
                    maxLength={10}
                    required
                    value={expiryInput}
                    onChange={(e) =>
                      setExpiryInput((prev) =>
                        formatExpiryDateInput(e.target.value, prev),
                      )
                    }
                    placeholder="dd/mm/aaaa"
                    className="mt-1 w-full rounded-lg border border-slate-300 bg-white px-3 py-2 text-sm font-semibold text-slate-900 focus:border-slate-900 focus:outline-none"
                  />
                </div>
              ) : (
                <div className="rounded-lg border border-dashed border-slate-200 bg-slate-50 px-3 py-2 text-xs text-slate-500">
                  Producto no perecedero (sin fecha de vencimiento).
                </div>
              )}

              <div>
                <label
                  htmlFor="manual-batch-note"
                  className="block text-xs font-medium text-slate-700"
                >
                  Motivo / nota (obligatoria) *
                </label>
                <textarea
                  id="manual-batch-note"
                  rows={2}
                  required
                  value={note}
                  onChange={(e) => setNote(e.target.value)}
                  placeholder="Ej: Stock encontrado en depósito / carga inicial"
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
          {adminStatus.unlocked && (
            <button
              type="submit"
              disabled={submitting}
              className="rounded-lg bg-slate-900 px-4 py-2 text-xs font-semibold text-white hover:bg-slate-800 disabled:opacity-50"
            >
              {submitting ? "Creando..." : "Crear lote"}
            </button>
          )}
        </div>
      </form>
    </div>
  );
}
