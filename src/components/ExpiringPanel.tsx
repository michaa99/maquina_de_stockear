import { useEffect, useState } from "react";
import {
  CheckIcon,
  Cog6ToothIcon,
  ExclamationTriangleIcon,
  TrashIcon,
  XMarkIcon,
} from "@heroicons/react/24/outline";
import { formatExpiryRelative, formatQty } from "../api/tauri";
import { ConfirmDialog } from "../shared/components/ConfirmDialog";
import type { ExpiringBatch } from "../types/domain";

interface ExpiringModalProps {
  open: boolean;
  onClose: () => void;
  batches: ExpiringBatch[];
  alertDays: number;
  busyBatchId: string | null;
  onChangeAlertDays: (days: number) => Promise<void>;
  onWriteOffBatch: (batch: ExpiringBatch) => Promise<void>;
}

export function ExpiringModal({
  open,
  onClose,
  batches,
  alertDays,
  busyBatchId,
  onChangeAlertDays,
  onWriteOffBatch,
}: ExpiringModalProps) {
  const [editingDays, setEditingDays] = useState(false);
  const [daysInput, setDaysInput] = useState(String(alertDays));
  const [savingDays, setSavingDays] = useState(false);
  const [confirmBatchId, setConfirmBatchId] = useState<string | null>(null);

  useEffect(() => {
    if (!open) {
      setEditingDays(false);
      return;
    }
    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape" && confirmBatchId === null) {
        onClose();
      }
    };
    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, [open, confirmBatchId, onClose]);

  if (!open) return null;

  const expiredCount = batches.filter((b) => b.isExpired).length;
  const soonCount = batches.length - expiredCount;
  const confirmBatch =
    batches.find((b) => b.batchId === confirmBatchId) ?? null;

  async function handleSaveDays(e: React.FormEvent) {
    e.preventDefault();
    const parsed = Number.parseInt(daysInput, 10);
    if (!Number.isFinite(parsed) || parsed < 1 || parsed > 365) return;
    setSavingDays(true);
    try {
      await onChangeAlertDays(parsed);
      setEditingDays(false);
    } finally {
      setSavingDays(false);
    }
  }

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-slate-900/50 p-4"
      onClick={(e) => {
        if (e.target === e.currentTarget && confirmBatchId === null) {
          onClose();
        }
      }}
    >
      <div
        role="dialog"
        aria-modal="true"
        aria-labelledby="expiring-modal-title"
        className="flex max-h-[85vh] w-full max-w-xl flex-col rounded-xl border border-slate-200 bg-white shadow-xl"
      >
        <div className="border-b border-slate-200 px-5 py-4">
          <div className="flex items-start justify-between gap-3">
            <div>
              <div className="flex flex-wrap items-center gap-2">
                <ExclamationTriangleIcon
                  className={`h-5 w-5 ${
                    expiredCount > 0 ? "text-red-600" : "text-amber-500"
                  }`}
                />
                <h2
                  id="expiring-modal-title"
                  className="text-base font-semibold text-slate-900"
                >
                  Vencimientos
                </h2>
                <span className="rounded-full bg-slate-100 px-2 py-0.5 text-xs font-medium text-slate-700">
                  {batches.length}
                </span>
                {expiredCount > 0 && (
                  <span className="rounded-full bg-red-100 px-2 py-0.5 text-[11px] font-semibold text-red-700">
                    {expiredCount} {expiredCount === 1 ? "vencido" : "vencidos"}
                  </span>
                )}
                {soonCount > 0 && (
                  <span className="rounded-full bg-amber-100 px-2 py-0.5 text-[11px] font-semibold text-amber-800">
                    {soonCount} por vencer
                  </span>
                )}
              </div>
              <p className="mt-0.5 text-xs text-slate-500">
                Vencidos o por vencer en{" "}
                <span className="font-semibold text-slate-700">
                  {alertDays} {alertDays === 1 ? "día" : "días"}
                </span>
              </p>
            </div>

            <div className="flex items-center gap-1.5">
              <button
                type="button"
                onClick={() => {
                  setDaysInput(String(alertDays));
                  setEditingDays((prev) => !prev);
                }}
                className="rounded-lg border border-slate-200 p-1.5 text-slate-600 transition-colors hover:bg-slate-100 hover:text-slate-900"
                title="Configurar plazo de alerta en días"
              >
                <Cog6ToothIcon className="h-4 w-4" />
              </button>
              <button
                type="button"
                onClick={onClose}
                aria-label="Cerrar"
                className="rounded-lg p-1.5 text-slate-500 transition-colors hover:bg-slate-100 hover:text-slate-900"
              >
                <XMarkIcon className="h-5 w-5" />
              </button>
            </div>
          </div>

          {editingDays && (
            <form
              onSubmit={handleSaveDays}
              className="mt-3 flex items-center gap-2 rounded-lg border border-slate-200 bg-slate-50 p-2"
            >
              <label
                htmlFor="expiry-days-input"
                className="text-xs font-medium text-slate-600"
              >
                Días:
              </label>
              <input
                id="expiry-days-input"
                type="number"
                min={1}
                max={365}
                value={daysInput}
                onChange={(e) => setDaysInput(e.target.value)}
                className="w-20 rounded-md border border-slate-300 bg-white px-2 py-1 text-xs text-slate-900 focus:border-slate-500 focus:outline-none"
              />
              <button
                type="submit"
                disabled={savingDays}
                className="inline-flex items-center gap-1 rounded-md bg-slate-900 px-2.5 py-1 text-xs font-medium text-white hover:bg-slate-800 disabled:opacity-50"
              >
                <CheckIcon className="h-3.5 w-3.5" />
                Guardar
              </button>
              <button
                type="button"
                onClick={() => setEditingDays(false)}
                className="rounded-md p-1 text-slate-500 hover:bg-slate-200"
                title="Cancelar"
              >
                <XMarkIcon className="h-4 w-4" />
              </button>
            </form>
          )}
        </div>

        <div className="flex-1 space-y-2.5 overflow-y-auto p-4">
          {batches.length === 0 ? (
            <div className="flex h-40 flex-col items-center justify-center rounded-lg border border-dashed border-slate-200 px-4 text-center">
              <p className="text-sm font-medium text-slate-600">
                Sin lotes próximos a vencer
              </p>
              <p className="mt-1 text-xs text-slate-400">
                No hay stock por vencer dentro de los próximos {alertDays} días.
              </p>
            </div>
          ) : (
            batches.map((batch) => {
              const isBusy = busyBatchId === batch.batchId;

              return (
                <div
                  key={batch.batchId}
                  className={`rounded-lg border p-3 transition-colors ${
                    batch.isExpired
                      ? "border-red-200 bg-red-50/90"
                      : "border-amber-200 bg-amber-50/70"
                  }`}
                >
                  <div className="flex items-start justify-between gap-2">
                    <div className="min-w-0">
                      <p
                        className={`truncate text-sm font-semibold ${
                          batch.isExpired ? "text-red-900" : "text-slate-900"
                        }`}
                      >
                        {batch.productName}
                      </p>
                      <p
                        className={`mt-0.5 text-xs font-medium ${
                          batch.isExpired ? "text-red-700" : "text-amber-800"
                        }`}
                      >
                        {formatExpiryRelative(
                          batch.expiryDate,
                          batch.daysUntilExpiry,
                        )}
                      </p>
                    </div>
                    <span
                      className={`shrink-0 rounded-md px-2 py-0.5 text-xs font-semibold ${
                        batch.isExpired
                          ? "bg-red-100 text-red-800"
                          : "bg-amber-100 text-amber-900"
                      }`}
                    >
                      {formatQty(
                        batch.quantity,
                        batch.unitScale,
                        batch.unitSymbol,
                      )}
                    </span>
                  </div>

                  <div className="mt-2.5 flex items-center justify-end gap-2">
                    <button
                      type="button"
                      disabled={isBusy}
                      onClick={() => setConfirmBatchId(batch.batchId)}
                      className={`inline-flex items-center gap-1 rounded-md border px-2.5 py-1 text-xs font-medium transition-colors ${
                        batch.isExpired
                          ? "border-red-300 bg-white text-red-700 hover:bg-red-100"
                          : "border-amber-300 bg-white text-amber-900 hover:bg-amber-100"
                      }`}
                    >
                      <TrashIcon className="h-3.5 w-3.5" />
                      Dar de baja
                    </button>
                  </div>
                </div>
              );
            })
          )}
        </div>
      </div>

      <ConfirmDialog
        open={confirmBatch !== null}
        variant="danger"
        title="¿Confirmar baja total?"
        description={
          confirmBatch
            ? `Se dará de baja todo el lote de ${confirmBatch.productName} (${formatQty(confirmBatch.quantity, confirmBatch.unitScale, confirmBatch.unitSymbol)}).`
            : undefined
        }
        cancelLabel="Cancelar"
        confirmLabel={
          confirmBatch && busyBatchId === confirmBatch.batchId
            ? "Procesando..."
            : "Dar de baja"
        }
        busy={confirmBatch !== null && busyBatchId === confirmBatch.batchId}
        onCancel={() => setConfirmBatchId(null)}
        onConfirm={() => {
          if (!confirmBatch) return;
          void (async () => {
            await onWriteOffBatch(confirmBatch);
            setConfirmBatchId(null);
          })();
        }}
      />
    </div>
  );
}
