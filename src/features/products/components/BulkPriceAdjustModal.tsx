import { useEffect, useState } from "react";
import {
  CheckCircleIcon,
  ExclamationTriangleIcon,
  XMarkIcon,
} from "@heroicons/react/24/outline";
import { formatCents } from "../../../api/tauri";
import { formatBackendError } from "../../purchases/api/purchasesApi";
import {
  productsApi,
  type BulkScopeInput,
  type PriceAdjustPreviewDto,
  type PriceAdjustmentSummaryDto,
  type ProductListFilter,
  type RoundingInput,
} from "../api/productsApi";

interface BulkPriceAdjustModalProps {
  open: boolean;
  selectedProductIds: string[];
  currentFilter: ProductListFilter;
  onClose: () => void;
  onApplied: () => Promise<void>;
}

const STEP_OPTIONS: Array<{ value: RoundingInput["stepCents"]; label: string }> = [
  { value: 0, label: "Sin redondeo" },
  { value: 100, label: "$1" },
  { value: 1000, label: "$10" },
  { value: 5000, label: "$50" },
  { value: 10000, label: "$100" },
];

export function BulkPriceAdjustModal({
  open,
  selectedProductIds,
  currentFilter,
  onClose,
  onApplied,
}: BulkPriceAdjustModalProps) {
  const [scopeMode, setScopeMode] = useState<"FILTER" | "SELECTED">("FILTER");
  const [presentationFilter, setPresentationFilter] = useState<
    "ALL" | "BASE_ONLY" | "BOXES_ONLY"
  >("ALL");
  const [percentInput, setPercentInput] = useState("10");
  const [stepCents, setStepCents] = useState<RoundingInput["stepCents"]>(1000);
  const [direction, setDirection] =
    useState<RoundingInput["direction"]>("NEAREST");

  const [previewLoading, setPreviewLoading] = useState(false);
  const [preview, setPreview] = useState<PriceAdjustPreviewDto | null>(null);
  const [confirmCountInput, setConfirmCountInput] = useState("");
  const [applying, setApplying] = useState(false);
  const [appliedResult, setAppliedResult] =
    useState<PriceAdjustmentSummaryDto | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!open) return;
    setScopeMode(selectedProductIds.length > 0 ? "SELECTED" : "FILTER");
    setPresentationFilter("ALL");
    setPercentInput("10");
    setStepCents(1000);
    setDirection("NEAREST");
    setPreview(null);
    setConfirmCountInput("");
    setAppliedResult(null);
    setError(null);
  }, [open, selectedProductIds.length]);

  useEffect(() => {
    if (!open) return;
    function onKey(e: KeyboardEvent) {
      if (e.key === "Escape" && !applying && !previewLoading) {
        onClose();
      }
    }
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open, applying, previewLoading, onClose]);

  if (!open) return null;

  function buildParams(): {
    scope: BulkScopeInput;
    percent: number;
    rounding: RoundingInput;
  } | null {
    const parsedPct = Number.parseFloat(percentInput.replace(",", "."));
    if (!Number.isFinite(parsedPct) || parsedPct < -50 || parsedPct > 200) {
      setError("El porcentaje debe estar entre -50% y +200%.");
      return null;
    }
    if (scopeMode === "SELECTED" && selectedProductIds.length === 0) {
      setError("Seleccioná al menos un producto o elegí el filtro actual.");
      return null;
    }
    return {
      scope: {
        mode: scopeMode,
        filter:
          scopeMode === "FILTER"
            ? {
                query: currentFilter.query ?? null,
                stockFilter: currentFilter.stockFilter ?? "ALL",
                sort: currentFilter.sort ?? "NAME_ASC",
              }
            : null,
        productIds: scopeMode === "SELECTED" ? selectedProductIds : null,
        presentationFilter,
      },
      percent: parsedPct,
      rounding: { stepCents, direction },
    };
  }

  async function handlePreview(e: React.FormEvent) {
    e.preventDefault();
    setError(null);
    setAppliedResult(null);
    setConfirmCountInput("");
    const params = buildParams();
    if (!params) return;

    setPreviewLoading(true);
    try {
      const res = await productsApi.priceAdjustPreview(
        params.scope,
        params.percent,
        params.rounding,
      );
      setPreview(res);
    } catch (err) {
      setPreview(null);
      setError(formatBackendError(err));
    } finally {
      setPreviewLoading(false);
    }
  }

  async function handleApply() {
    if (!preview || preview.affectedCount === 0) return;
    if (
      preview.affectedCount > 100 &&
      confirmCountInput.trim() !== String(preview.affectedCount)
    ) {
      setError(
        `Escribí ${preview.affectedCount} para confirmar este ajuste masivo.`,
      );
      return;
    }
    const params = buildParams();
    if (!params) return;

    setApplying(true);
    setError(null);
    try {
      const summary = await productsApi.priceAdjustApply(
        params.scope,
        params.percent,
        params.rounding,
      );
      setAppliedResult(summary);
      await onApplied();
    } catch (err) {
      setError(formatBackendError(err));
    } finally {
      setApplying(false);
    }
  }

  const requiresTypedCount = Boolean(preview && preview.affectedCount > 100);
  const typedCountValid =
    !requiresTypedCount ||
    confirmCountInput.trim() === String(preview?.affectedCount ?? 0);

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-slate-900/60 p-4">
      <div className="flex max-h-[92vh] w-full max-w-4xl flex-col overflow-hidden rounded-xl bg-white shadow-xl">
        <div className="flex items-center justify-between border-b border-slate-200 px-5 py-4">
          <div>
            <h3 className="text-base font-semibold text-slate-900">
              Ajuste masivo de precios
            </h3>
            <p className="text-xs text-slate-500">
              Calculá la vista previa antes de aplicar. Todos los cambios
              quedan registrados y se pueden deshacer.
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

        <div className="flex-1 space-y-4 overflow-y-auto px-5 py-4 text-xs">
          {error && (
            <div className="rounded-lg border border-red-200 bg-red-50 px-3 py-2 font-medium text-red-700">
              {error}
            </div>
          )}

          {appliedResult ? (
            <div className="space-y-3 rounded-xl border border-emerald-200 bg-emerald-50 p-4 text-emerald-950">
              <div className="flex items-start gap-2.5">
                <CheckCircleIcon className="mt-0.5 h-5 w-5 shrink-0 text-emerald-600" />
                <div>
                  <h4 className="text-sm font-semibold">
                    Ajuste aplicado correctamente
                  </h4>
                  <p className="mt-1">
                    <strong>{appliedResult.description}</strong> · Se
                    actualizaron{" "}
                    <strong>{appliedResult.affectedCount}</strong>{" "}
                    {appliedResult.affectedCount === 1 ? "precio" : "precios"}.
                  </p>
                  {appliedResult.scopeSummary && (
                    <p className="mt-0.5 text-[11px] text-emerald-800">
                      Alcance: {appliedResult.scopeSummary}
                    </p>
                  )}
                </div>
              </div>
            </div>
          ) : (
            <>
              <form
                onSubmit={handlePreview}
                className="space-y-3 rounded-xl border border-slate-200 bg-slate-50 p-4"
              >
                <div className="grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-4">
                  <div>
                    <label className="block font-semibold text-slate-700">
                      Alcance
                    </label>
                    <select
                      value={scopeMode}
                      onChange={(e) => {
                        setScopeMode(e.target.value as "FILTER" | "SELECTED");
                        setPreview(null);
                      }}
                      className="mt-1 w-full rounded-lg border border-slate-300 bg-white px-2.5 py-1.5 text-xs text-slate-900"
                    >
                      <option value="FILTER">
                        Productos del filtro actual
                      </option>
                      <option
                        value="SELECTED"
                        disabled={selectedProductIds.length === 0}
                      >
                        Seleccionados ({selectedProductIds.length})
                      </option>
                    </select>
                  </div>

                  <div>
                    <label className="block font-semibold text-slate-700">
                      Presentaciones
                    </label>
                    <select
                      value={presentationFilter}
                      onChange={(e) => {
                        setPresentationFilter(
                          e.target.value as "ALL" | "BASE_ONLY" | "BOXES_ONLY",
                        );
                        setPreview(null);
                      }}
                      className="mt-1 w-full rounded-lg border border-slate-300 bg-white px-2.5 py-1.5 text-xs text-slate-900"
                    >
                      <option value="ALL">Todas las presentaciones</option>
                      <option value="BASE_ONLY">Solo unidad / base</option>
                      <option value="BOXES_ONLY">Solo cajas / packs</option>
                    </select>
                  </div>

                  <div>
                    <label className="block font-semibold text-slate-700">
                      Porcentaje (-50% a +200%) *
                    </label>
                    <div className="relative mt-1">
                      <input
                        type="number"
                        min="-50"
                        max="200"
                        step="0.1"
                        required
                        value={percentInput}
                        onChange={(e) => {
                          setPercentInput(e.target.value);
                          setPreview(null);
                        }}
                        className="w-full rounded-lg border border-slate-300 bg-white px-2.5 py-1.5 pr-7 text-xs font-semibold text-slate-900"
                      />
                      <span className="pointer-events-none absolute top-1.5 right-2.5 text-slate-400">
                        %
                      </span>
                    </div>
                  </div>

                  <div>
                    <label className="block font-semibold text-slate-700">
                      Redondeo
                    </label>
                    <div className="mt-1 flex gap-1.5">
                      <select
                        value={stepCents}
                        onChange={(e) => {
                          setStepCents(
                            Number.parseInt(
                              e.target.value,
                              10,
                            ) as RoundingInput["stepCents"],
                          );
                          setPreview(null);
                        }}
                        className="w-full rounded-lg border border-slate-300 bg-white px-2 py-1.5 text-xs text-slate-900"
                      >
                        {STEP_OPTIONS.map((opt) => (
                          <option key={opt.value} value={opt.value}>
                            {opt.label}
                          </option>
                        ))}
                      </select>
                      {stepCents > 0 && (
                        <select
                          value={direction}
                          onChange={(e) => {
                            setDirection(
                              e.target.value as RoundingInput["direction"],
                            );
                            setPreview(null);
                          }}
                          className="rounded-lg border border-slate-300 bg-white px-2 py-1.5 text-xs text-slate-900"
                        >
                          <option value="NEAREST">Más cercano</option>
                          <option value="UP">Hacia arriba</option>
                        </select>
                      )}
                    </div>
                  </div>
                </div>

                <div className="flex justify-end pt-1">
                  <button
                    type="submit"
                    disabled={previewLoading}
                    className="rounded-lg bg-slate-900 px-4 py-2 text-xs font-semibold text-white hover:bg-slate-800 disabled:opacity-40"
                  >
                    {previewLoading
                      ? "Calculando vista previa..."
                      : "Calcular vista previa"}
                  </button>
                </div>
              </form>

              {preview && (
                <div className="space-y-3">
                  <div className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-slate-200 bg-slate-50 px-3.5 py-2.5">
                    <div className="space-x-2">
                      <span className="font-semibold text-slate-900">
                        {preview.description}
                      </span>
                      <span className="text-slate-500">·</span>
                      <span className="text-slate-600">
                        {preview.scopeSummary}
                      </span>
                    </div>
                    <div className="flex flex-wrap items-center gap-2 text-[11px]">
                      <span className="rounded-full bg-slate-900 px-2.5 py-0.5 font-semibold text-white">
                        Cambian: {preview.affectedCount}
                      </span>
                      {preview.unchangedCount > 0 && (
                        <span className="rounded-full bg-slate-200 px-2.5 py-0.5 font-medium text-slate-700">
                          Sin cambio: {preview.unchangedCount}
                        </span>
                      )}
                      {preview.belowCostCount > 0 && (
                        <span className="rounded-full bg-amber-100 px-2.5 py-0.5 font-semibold text-amber-900">
                          Bajo el costo: {preview.belowCostCount}
                        </span>
                      )}
                      {preview.boxPricierCount > 0 && (
                        <span className="rounded-full bg-amber-100 px-2.5 py-0.5 font-semibold text-amber-900">
                          Caja más cara por un.: {preview.boxPricierCount}
                        </span>
                      )}
                    </div>
                  </div>

                  {preview.rows.length === 0 ? (
                    <div className="rounded-xl border border-slate-200 px-4 py-6 text-center text-slate-500">
                      No hay precios vigentes que coincidan con el alcance
                      elegido.
                    </div>
                  ) : (
                    <div className="max-h-72 overflow-y-auto rounded-xl border border-slate-200">
                      <table className="min-w-full divide-y divide-slate-200 text-left text-xs">
                        <thead className="sticky top-0 bg-slate-50 text-slate-600">
                          <tr>
                            <th className="px-3 py-2 font-semibold">Producto</th>
                            <th className="px-3 py-2 font-semibold">
                              Presentación
                            </th>
                            <th className="px-3 py-2 text-right font-semibold">
                              Actual
                            </th>
                            <th className="px-3 py-2 text-right font-semibold">
                              Nuevo
                            </th>
                            <th className="px-3 py-2 text-right font-semibold">
                              Diferencia
                            </th>
                          </tr>
                        </thead>
                        <tbody className="divide-y divide-slate-100">
                          {preview.rows.map((row) => (
                            <tr
                              key={row.presentationId}
                              className={
                                row.unchanged
                                  ? "bg-slate-50/70 text-slate-500"
                                  : row.belowCost || row.boxPricier
                                    ? "bg-amber-50/50"
                                    : ""
                              }
                            >
                              <td className="px-3 py-2 font-medium text-slate-900">
                                <span>{row.productName}</span>
                                {row.brand && (
                                  <span className="ml-1.5 text-[11px] font-normal text-slate-500">
                                    · {row.brand}
                                  </span>
                                )}
                              </td>
                              <td className="px-3 py-2 text-slate-700">
                                {row.presentationName}
                              </td>
                              <td className="px-3 py-2 text-right text-slate-700">
                                {formatCents(row.currentPriceCents)}
                              </td>
                              <td className="px-3 py-2 text-right font-semibold text-slate-900">
                                <span>{formatCents(row.newPriceCents)}</span>
                                {row.belowCost && (
                                  <span
                                    title={
                                      row.costCents !== null
                                        ? `Costo: ${formatCents(row.costCents)}`
                                        : undefined
                                    }
                                    className="ml-1.5 inline-flex items-center gap-0.5 rounded bg-amber-100 px-1.5 py-0.5 text-[10px] font-semibold text-amber-900"
                                  >
                                    <ExclamationTriangleIcon className="h-3 w-3" />
                                    Bajo costo
                                  </span>
                                )}
                                {row.boxPricier && (
                                  <span
                                    data-warning-code="BOX_PRICIER"
                                    title="Con el ajuste propuesto, la caja sale más cara por unidad que la suelta"
                                    className="ml-1.5 inline-flex items-center gap-0.5 rounded bg-amber-100 px-1.5 py-0.5 text-[10px] font-semibold text-amber-900"
                                  >
                                    <ExclamationTriangleIcon className="h-3 w-3" />
                                    Caja más cara
                                  </span>
                                )}
                              </td>
                              <td className="px-3 py-2 text-right">
                                {row.unchanged ? (
                                  <span className="rounded bg-slate-200 px-1.5 py-0.5 text-[10px] font-medium text-slate-700">
                                    Sin cambio
                                  </span>
                                ) : (
                                  <span
                                    className={`font-semibold ${
                                      row.diffCents > 0
                                        ? "text-emerald-700"
                                        : "text-red-700"
                                    }`}
                                  >
                                    {row.diffCents > 0 ? "+" : ""}
                                    {formatCents(row.diffCents)}
                                  </span>
                                )}
                              </td>
                            </tr>
                          ))}
                        </tbody>
                      </table>
                    </div>
                  )}

                  {preview.omitted.length > 0 && (
                    <div className="space-y-1.5 rounded-lg border border-slate-200 bg-slate-50 p-3">
                      <p className="font-semibold text-slate-700">
                        Omitidos sin precio vigente ({preview.omitted.length}):
                      </p>
                      <ul className="max-h-24 space-y-0.5 overflow-y-auto text-[11px] text-slate-600">
                        {preview.omitted.map((o) => (
                          <li key={o.presentationId}>
                            {o.productName} · {o.presentationName} ({o.reason})
                          </li>
                        ))}
                      </ul>
                    </div>
                  )}

                  {requiresTypedCount && (
                    <div className="rounded-lg border border-amber-300 bg-amber-50 p-3 text-amber-950">
                      <label className="block font-semibold">
                        Confirmación de ajuste grande: escribí{" "}
                        <span className="font-mono">{preview.affectedCount}</span>{" "}
                        para aplicar
                      </label>
                      <input
                        type="text"
                        inputMode="numeric"
                        value={confirmCountInput}
                        onChange={(e) => setConfirmCountInput(e.target.value)}
                        placeholder={String(preview.affectedCount)}
                        className="mt-1 w-40 rounded border border-amber-400 bg-white px-2.5 py-1 text-xs font-semibold text-slate-900"
                      />
                    </div>
                  )}
                </div>
              )}
            </>
          )}
        </div>

        <div className="flex flex-wrap items-center justify-between gap-3 border-t border-slate-200 bg-slate-50 px-5 py-3.5 text-xs">
          <div className="text-slate-600">
            {preview && !appliedResult && (
              <span>
                Se van a cambiar{" "}
                <strong className="text-slate-900">
                  {preview.affectedCount}
                </strong>{" "}
                {preview.affectedCount === 1 ? "precio" : "precios"}.
              </span>
            )}
          </div>
          <div className="flex items-center gap-2">
            <button
              type="button"
              disabled={applying}
              onClick={onClose}
              className="rounded-lg border border-slate-300 bg-white px-3.5 py-2 font-medium text-slate-700 hover:bg-slate-100"
            >
              {appliedResult ? "Cerrar" : "Cancelar"}
            </button>
            {!appliedResult && preview && (
              <button
                type="button"
                disabled={
                  applying || preview.affectedCount === 0 || !typedCountValid
                }
                onClick={() => void handleApply()}
                className="rounded-lg bg-emerald-700 px-4 py-2 font-semibold text-white hover:bg-emerald-800 disabled:opacity-40"
              >
                {applying ? "Aplicando..." : "Aplicar ajuste"}
              </button>
            )}
          </div>
        </div>
      </div>
    </div>
  );
}
