import { useCallback, useEffect, useState } from "react";
import {
  ArrowUturnLeftIcon,
  CheckCircleIcon,
  XMarkIcon,
} from "@heroicons/react/24/outline";
import { formatBackendError } from "../../purchases/api/purchasesApi";
import { ConfirmDialog } from "../../../shared/components/ConfirmDialog";
import {
  productsApi,
  type PriceAdjustmentSummaryDto,
  type PriceAdjustUndoResultDto,
} from "../api/productsApi";

interface PriceAdjustHistoryModalProps {
  open: boolean;
  onClose: () => void;
  onUndone: () => Promise<void>;
}

export function PriceAdjustHistoryModal({
  open,
  onClose,
  onUndone,
}: PriceAdjustHistoryModalProps) {
  const [items, setItems] = useState<PriceAdjustmentSummaryDto[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [confirmUndoId, setConfirmUndoId] = useState<string | null>(null);
  const [undoingId, setUndoingId] = useState<string | null>(null);
  const [undoResult, setUndoResult] =
    useState<PriceAdjustUndoResultDto | null>(null);

  const loadList = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const res = await productsApi.priceAdjustList();
      setItems(res);
    } catch (err) {
      setError(formatBackendError(err));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    if (!open) return;
    setConfirmUndoId(null);
    setUndoResult(null);
    void loadList();
  }, [open, loadList]);

  useEffect(() => {
    if (!open) return;
    function onKey(e: KeyboardEvent) {
      if (e.key === "Escape" && !undoingId) {
        onClose();
      }
    }
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open, undoingId, onClose]);

  if (!open) return null;

  async function handleUndo(id: string) {
    setUndoingId(id);
    setError(null);
    setUndoResult(null);
    try {
      const res = await productsApi.priceAdjustUndo(id);
      setConfirmUndoId(null);
      setUndoResult(res);
      await loadList();
      await onUndone();
    } catch (err) {
      setError(formatBackendError(err));
    } finally {
      setUndoingId(null);
    }
  }

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-slate-900/60 p-4">
      <div className="flex max-h-[88vh] w-full max-w-3xl flex-col overflow-hidden rounded-xl bg-white shadow-xl">
        <div className="flex items-center justify-between border-b border-slate-200 px-5 py-4">
          <div>
            <h3 className="text-base font-semibold text-slate-900">
              Historial de ajustes masivos
            </h3>
            <p className="text-xs text-slate-500">
              Al deshacer se revierten solo los precios que todavía siguen
              vigentes desde ese ajuste.
            </p>
          </div>
          <button
            type="button"
            onClick={onClose}
            className="rounded-lg p-1 text-slate-500 hover:bg-slate-100 hover:text-slate-900"
          >
            <XMarkIcon className="h-5 w-5" />
          </button>
        </div>

        <div className="flex-1 space-y-3 overflow-y-auto px-5 py-4 text-xs">
          {error && (
            <div className="rounded-lg border border-red-200 bg-red-50 px-3 py-2 font-medium text-red-700">
              {error}
            </div>
          )}

          {undoResult && (
            <div className="flex items-start gap-2 rounded-lg border border-emerald-200 bg-emerald-50 px-3.5 py-2.5 text-emerald-950">
              <CheckCircleIcon className="mt-0.5 h-4 w-4 shrink-0 text-emerald-600" />
              <div>
                <p className="font-semibold">
                  Ajuste deshecho ({undoResult.adjustment.description})
                </p>
                <p className="text-[11px] text-emerald-800">
                  Se revirtieron <strong>{undoResult.revertedCount}</strong>{" "}
                  {undoResult.revertedCount === 1 ? "precio" : "precios"} y se
                  omitieron <strong>{undoResult.skippedCount}</strong> que ya
                  habían cambiado después.
                </p>
              </div>
            </div>
          )}

          {loading ? (
            <div className="py-8 text-center text-slate-500">
              Cargando historial de ajustes...
            </div>
          ) : items.length === 0 ? (
            <div className="rounded-xl border border-dashed border-slate-300 px-4 py-8 text-center text-slate-500">
              Todavía no realizaste ningún ajuste masivo de precios.
            </div>
          ) : (
            <div className="space-y-2.5">
              {items.map((item) => {
                const isUndone = Boolean(item.undoneAt);

                return (
                  <div
                    key={item.id}
                    className={`rounded-xl border p-3.5 ${
                      isUndone
                        ? "border-slate-200 bg-slate-50 text-slate-500"
                        : "border-slate-200 bg-white"
                    }`}
                  >
                    <div className="flex flex-wrap items-start justify-between gap-3">
                      <div className="space-y-1">
                        <div className="flex flex-wrap items-center gap-2">
                          <span className="font-semibold text-slate-900">
                            {item.description}, {item.affectedCount}{" "}
                            {item.affectedCount === 1 ? "precio" : "precios"}
                          </span>
                          {isUndone ? (
                            <span className="rounded-full bg-slate-200 px-2 py-0.5 text-[10px] font-semibold text-slate-700">
                              Deshecho
                            </span>
                          ) : (
                            <span className="rounded-full bg-emerald-100 px-2 py-0.5 text-[10px] font-semibold text-emerald-800">
                              Aplicado
                            </span>
                          )}
                        </div>
                        <p className="text-[11px] text-slate-500">
                          {new Date(item.createdAt).toLocaleString("es-AR")}
                          {item.scopeSummary ? ` · ${item.scopeSummary}` : ""}
                        </p>
                        {item.undoneAt && (
                          <p className="text-[11px] text-slate-500">
                            Deshecho el{" "}
                            {new Date(item.undoneAt).toLocaleString("es-AR")}
                          </p>
                        )}
                      </div>

                      {!isUndone && (
                        <div className="flex items-center gap-1.5">
                          <button
                            type="button"
                            disabled={undoingId === item.id}
                            onClick={() => setConfirmUndoId(item.id)}
                            className="inline-flex items-center gap-1 rounded-lg border border-slate-300 bg-white px-3 py-1.5 text-[11px] font-semibold text-slate-700 hover:bg-slate-100 disabled:opacity-40"
                          >
                            <ArrowUturnLeftIcon className="h-3.5 w-3.5" />
                            Deshacer
                          </button>
                        </div>
                      )}
                    </div>
                  </div>
                );
              })}
            </div>
          )}
        </div>

        <div className="flex justify-end border-t border-slate-200 bg-slate-50 px-5 py-3">
          <button
            type="button"
            onClick={onClose}
            className="rounded-lg bg-slate-900 px-4 py-2 text-xs font-semibold text-white hover:bg-slate-800"
          >
            Cerrar
          </button>
        </div>
      </div>

      <ConfirmDialog
        open={confirmUndoId !== null}
        variant="warning"
        confirmTone="danger"
        title="¿Deshacer ajuste de precios?"
        description="Se revertirán únicamente los precios que todavía siguen vigentes desde este ajuste."
        cancelLabel="Cancelar"
        confirmLabel={undoingId !== null ? "Revirtiendo..." : "Deshacer ajuste"}
        busy={undoingId !== null}
        onCancel={() => setConfirmUndoId(null)}
        onConfirm={() => {
          if (confirmUndoId) {
            void handleUndo(confirmUndoId);
          }
        }}
      />
    </div>
  );
}
