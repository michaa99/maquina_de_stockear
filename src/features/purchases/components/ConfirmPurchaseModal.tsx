import { useEffect, useRef, useState } from "react";
import {
  CheckCircleIcon,
  ExclamationTriangleIcon,
  XMarkIcon,
} from "@heroicons/react/24/outline";
import { formatCents } from "../../../api/tauri";
import {
  formatBackendError,
  purchasesApi,
  type DraftPurchaseDto,
  type DuplicatePurchaseDto,
} from "../api/purchasesApi";
import { isoDateToDisplay } from "../utils/expiryDate";

interface ConfirmPurchaseModalProps {
  open: boolean;
  draft: DraftPurchaseDto | null;
  onClose: () => void;
  onConfirm: (documentNumber: string | null) => Promise<void>;
}

export function ConfirmPurchaseModal({
  open,
  draft,
  onClose,
  onConfirm,
}: ConfirmPurchaseModalProps) {
  const inputRef = useRef<HTMLInputElement>(null);

  const [documentNumber, setDocumentNumber] = useState("");
  const [duplicates, setDuplicates] = useState<DuplicatePurchaseDto[]>([]);
  const [checkingDuplicates, setCheckingDuplicates] = useState(false);
  const [submitting, setSubmitting] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!open || !draft) return;
    setDocumentNumber(draft.documentNumber ?? "");
    setDuplicates([]);
    setError(null);

    const timer = window.setTimeout(() => {
      inputRef.current?.focus();
      inputRef.current?.select();
    }, 30);
    return () => window.clearTimeout(timer);
  }, [open, draft?.id]);

  useEffect(() => {
    if (!open || !draft?.supplierId) {
      setDuplicates([]);
      return;
    }

    const trimmed = documentNumber.trim();
    if (!trimmed) {
      setDuplicates([]);
      setCheckingDuplicates(false);
      return;
    }

    let cancelled = false;
    setCheckingDuplicates(true);

    const handle = window.setTimeout(() => {
      purchasesApi
        .purchaseFindDuplicates(draft.supplierId!, trimmed)
        .then((rows) => {
          if (!cancelled) {
            setDuplicates(rows);
          }
        })
        .catch(() => {
          if (!cancelled) {
            setDuplicates([]);
          }
        })
        .finally(() => {
          if (!cancelled) {
            setCheckingDuplicates(false);
          }
        });
    }, 250);

    return () => {
      cancelled = true;
      window.clearTimeout(handle);
    };
  }, [open, draft?.supplierId, documentNumber]);

  if (!open || !draft) return null;

  const uniqueNewProducts = new Set(
    draft.items
      .filter((i) => i.isNewProduct)
      .map((i) => i.barcode.trim().replace(/^0+/, "") || i.barcode.trim()),
  ).size;

  async function handleSubmit(e: React.FormEvent) {
    e.preventDefault();
    setError(null);
    setSubmitting(true);
    try {
      const trimmed = documentNumber.trim();
      await onConfirm(trimmed ? trimmed : null);
    } catch (err) {
      setError(formatBackendError(err));
    } finally {
      setSubmitting(false);
    }
  }

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-slate-900/50 p-4">
      <form
        onSubmit={handleSubmit}
        className="flex w-full max-w-lg flex-col rounded-xl bg-white shadow-xl"
      >
        <div className="flex items-center justify-between border-b border-slate-200 px-5 py-4">
          <div>
            <h3 className="text-base font-semibold text-slate-900">
              Cerrar ingreso de mercadería
            </h3>
            <p className="text-xs text-slate-500">
              Revisá el resumen y cargá el Nº de comprobante si corresponde.
            </p>
          </div>
          <button
            type="button"
            disabled={submitting}
            onClick={onClose}
            className="rounded-lg p-1.5 text-slate-500 hover:bg-slate-100 hover:text-slate-900"
          >
            <XMarkIcon className="h-5 w-5" />
          </button>
        </div>

        <div className="space-y-4 px-5 py-4">
          {error && (
            <div className="rounded-lg border border-red-200 bg-red-50 px-3 py-2 text-xs font-medium text-red-700">
              {error}
            </div>
          )}

          <dl className="grid grid-cols-2 gap-3 rounded-lg border border-slate-200 bg-slate-50 p-3.5 text-xs">
            <div>
              <dt className="text-slate-500">Proveedor</dt>
              <dd className="mt-0.5 font-semibold text-slate-900">
                {draft.supplierName || "—"}
              </dd>
            </div>
            <div>
              <dt className="text-slate-500">Fecha</dt>
              <dd className="mt-0.5 font-semibold text-slate-900">
                {isoDateToDisplay(draft.purchaseDate) || "—"}
              </dd>
            </div>
            <div>
              <dt className="text-slate-500">Líneas / Altas</dt>
              <dd className="mt-0.5 font-semibold text-slate-900">
                {draft.items.length}{" "}
                {draft.items.length === 1 ? "línea" : "líneas"}
                {uniqueNewProducts > 0
                  ? ` (${uniqueNewProducts} ${
                      uniqueNewProducts === 1 ? "producto nuevo" : "productos nuevos"
                    })`
                  : ""}
              </dd>
            </div>
            <div>
              <dt className="text-slate-500">Total del ingreso</dt>
              <dd className="mt-0.5 text-sm font-bold text-slate-900">
                {formatCents(draft.totalCents)}
              </dd>
            </div>
          </dl>

          <div>
            <label
              htmlFor="confirm-doc-number"
              className="block text-xs font-semibold text-slate-800"
            >
              Nº de comprobante (opcional)
            </label>
            <input
              id="confirm-doc-number"
              ref={inputRef}
              type="text"
              value={documentNumber}
              disabled={submitting}
              onChange={(e) => setDocumentNumber(e.target.value)}
              placeholder="Ej: R 0001-00004521"
              className="mt-1 w-full rounded-lg border border-slate-300 px-3 py-2 text-sm text-slate-900 placeholder:text-slate-400 focus:border-slate-900 focus:outline-none"
            />
            <p className="mt-1 text-[11px] text-slate-500">
              Tal cual figura en el papel. Podés dejarlo vacío si no hay
              comprobante.
            </p>
          </div>

          {checkingDuplicates && (
            <p className="text-xs text-slate-500">
              Verificando comprobantes del proveedor...
            </p>
          )}

          {duplicates.length > 0 && (
            <div className="flex items-start gap-2.5 rounded-lg border border-amber-300 bg-amber-50 p-3 text-xs text-amber-900">
              <ExclamationTriangleIcon className="mt-0.5 h-5 w-5 shrink-0 text-amber-600" />
              <div className="space-y-1">
                {duplicates.map((dup) => (
                  <p key={dup.id} className="font-medium">
                    Ya hay una compra de este proveedor con ese número (
                    <span className="font-mono">{dup.documentNumber}</span>),
                    del {isoDateToDisplay(dup.purchaseDate)} por{" "}
                    {formatCents(dup.totalCents)}.
                  </p>
                ))}
                <p className="text-[11px] text-amber-800">
                  Es solo un aviso: podés confirmar igualmente si corresponde.
                </p>
              </div>
            </div>
          )}
        </div>

        <div className="flex items-center justify-end gap-2 border-t border-slate-200 bg-slate-50 px-5 py-3.5">
          <button
            type="button"
            disabled={submitting}
            onClick={onClose}
            className="rounded-lg border border-slate-300 bg-white px-3.5 py-2 text-xs font-medium text-slate-700 hover:bg-slate-100"
          >
            Cancelar
          </button>
          <button
            type="submit"
            disabled={submitting}
            className="inline-flex items-center gap-1.5 rounded-lg bg-emerald-600 px-4 py-2 text-xs font-semibold text-white shadow-xs hover:bg-emerald-700 disabled:opacity-50"
          >
            <CheckCircleIcon className="h-4 w-4" />
            {submitting ? "Confirmando..." : "Confirmar ingreso"}
          </button>
        </div>
      </form>
    </div>
  );
}
