import { useEffect, useRef, useState } from "react";
import { CheckIcon, ExclamationTriangleIcon } from "@heroicons/react/24/outline";
import { formatCents } from "../../../api/tauri";
import { formatBackendError } from "../../purchases/api/purchasesApi";
import { centsToPesosInput } from "../../purchases/utils/expiryDate";
import {
  productsApi,
  type PriceUpdateResultDto,
  type PriceWarningDto,
} from "../api/productsApi";
import { parsePriceInputToCents } from "../utils/priceInput";

interface InlinePriceCellProps {
  presentationId: string;
  priceCents: number | null;
  cellIndex: number;
  highlight?: boolean;
  labelPrefix?: string;
  adminUnlocked: boolean;
  onSaved: (res: PriceUpdateResultDto) => void;
}

export function InlinePriceCell({
  presentationId,
  priceCents,
  cellIndex,
  highlight = false,
  labelPrefix,
  adminUnlocked,
  onSaved,
}: InlinePriceCellProps) {
  const [editing, setEditing] = useState(false);
  const [draftValue, setDraftValue] = useState("");
  const [saving, setSaving] = useState(false);
  const [savedFlash, setSavedFlash] = useState(false);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);
  const [warnings, setWarnings] = useState<PriceWarningDto[]>([]);
  const inputRef = useRef<HTMLInputElement>(null);
  const blurCancelledRef = useRef(false);

  useEffect(() => {
    if (!adminUnlocked) {
      setWarnings((prev) => prev.filter((w) => w.code !== "BELOW_COST"));
    }
  }, [adminUnlocked]);

  useEffect(() => {
    if (editing) {
      inputRef.current?.focus();
      inputRef.current?.select();
    }
  }, [editing]);

  function startEdit(e?: React.MouseEvent) {
    e?.stopPropagation();
    if (saving) return;
    setErrorMsg(null);
    setDraftValue(priceCents !== null ? centsToPesosInput(priceCents) : "");
    blurCancelledRef.current = false;
    setEditing(true);
  }

  function cancelEdit() {
    blurCancelledRef.current = true;
    setEditing(false);
    setErrorMsg(null);
  }

  async function commitSave(moveDirection?: "next" | "prev") {
    const parsedCents = parsePriceInputToCents(draftValue);
    if (parsedCents === null) {
      setErrorMsg("Ingresá un precio válido ($0 a $99.999.999,99).");
      inputRef.current?.focus();
      return;
    }

    setSaving(true);
    setErrorMsg(null);
    try {
      const res = await productsApi.priceUpdate(presentationId, parsedCents);
      setEditing(false);
      if (res.changed) {
        setSavedFlash(true);
        window.setTimeout(() => setSavedFlash(false), 1600);
      }
      let nextWarnings: PriceWarningDto[] = [];
      try {
        const check = await productsApi.priceCheck(
          res.productId,
          { [presentationId]: res.priceCents },
          "PRODUCTOS",
        );
        nextWarnings = check.warnings;
      } catch {
        if (adminUnlocked && res.belowCostWarning) {
          nextWarnings = [
            {
              code: "BELOW_COST",
              presentationId,
              presentationName: labelPrefix ?? "",
              message: "El precio queda por debajo del costo",
            },
          ];
        }
      }
      setWarnings(nextWarnings);
      onSaved(res);

      if (moveDirection) {
        const nextIdx =
          moveDirection === "next" ? cellIndex + 1 : Math.max(0, cellIndex - 1);
        window.setTimeout(() => {
          const target = document.querySelector<HTMLElement>(
            `[data-price-cell-index="${nextIdx}"]`,
          );
          target?.click();
        }, 20);
      }
    } catch (err) {
      setErrorMsg(formatBackendError(err));
      setEditing(false);
    } finally {
      setSaving(false);
    }
  }

  function handleKeyDown(e: React.KeyboardEvent<HTMLInputElement>) {
    if (e.key === "Enter") {
      e.preventDefault();
      void commitSave();
    } else if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      cancelEdit();
    } else if (e.key === "Tab") {
      e.preventDefault();
      void commitSave(e.shiftKey ? "prev" : "next");
    }
  }

  return (
    <div
      className="inline-flex flex-col items-end gap-0.5"
      onClick={(e) => e.stopPropagation()}
    >
      {editing ? (
        <input
          ref={inputRef}
          type="text"
          inputMode="decimal"
          disabled={saving}
          value={draftValue}
          onChange={(e) => {
            setDraftValue(e.target.value);
            setErrorMsg(null);
          }}
          onKeyDown={handleKeyDown}
          onBlur={() => {
            if (blurCancelledRef.current || saving) {
              blurCancelledRef.current = false;
              return;
            }
            cancelEdit();
          }}
          aria-label={labelPrefix ? `Editar precio ${labelPrefix}` : "Editar precio"}
          className="w-24 rounded border border-slate-900 bg-white px-2 py-0.5 text-right text-xs font-semibold text-slate-900 shadow-xs focus:outline-none"
        />
      ) : (
        <button
          type="button"
          data-price-cell-index={cellIndex}
          onClick={startEdit}
          title="Clic para editar (Enter guarda, Esc cancela, Tab siguiente)"
          className={`inline-flex items-center gap-1 rounded px-2 py-0.5 text-right font-semibold transition ${
            highlight
              ? "bg-sky-100 text-sky-950 ring-1 ring-sky-400 hover:bg-sky-200"
              : "text-slate-900 hover:bg-slate-100"
          }`}
        >
          {labelPrefix && (
            <span className="text-[11px] font-medium text-slate-500">
              {labelPrefix}:
            </span>
          )}
          <span>{priceCents !== null ? formatCents(priceCents) : "—"}</span>
          {savedFlash && (
            <CheckIcon className="h-3.5 w-3.5 text-emerald-600" title="Guardado" />
          )}
        </button>
      )}

      {warnings.map((w, idx) => {
        if (w.code === "BELOW_COST" && !adminUnlocked) return null;
        return (
          <span
            key={`${w.code}-${idx}`}
            data-warning-code={w.code}
            className={`inline-flex items-center gap-1 rounded px-1.5 py-0.5 text-[10px] font-medium ${
              w.code === "BELOW_COST"
                ? "bg-red-100 text-red-800"
                : "bg-amber-100 text-amber-900"
            }`}
          >
            <ExclamationTriangleIcon
              className={`h-3 w-3 shrink-0 ${
                w.code === "BELOW_COST" ? "text-red-600" : "text-amber-700"
              }`}
            />
            {w.message}
          </span>
        );
      })}

      {errorMsg && (
        <span className="max-w-[200px] text-right text-[10px] font-medium text-red-600">
          {errorMsg}
        </span>
      )}
    </div>
  );
}
