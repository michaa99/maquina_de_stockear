import { useCallback, useEffect, useRef, useState } from "react";
import {
  ArrowUturnLeftIcon,
  CheckCircleIcon,
  EyeIcon,
  LockClosedIcon,
  MagnifyingGlassIcon,
  NoSymbolIcon,
} from "@heroicons/react/24/outline";
import { api, formatCents, formatQty } from "../../../api/tauri";
import { ReturnExchangeModal } from "../../../components/ReturnExchangeModal";
import { ConfirmDialog } from "../../../shared/components/ConfirmDialog";
import { useAdmin } from "../../../shared/context/AdminContext";
import { useBarcodeScanner } from "../../../shared/hooks/useBarcodeScanner";
import type { CreateSaleReturnInput, Scanner } from "../../../types/domain";
import { formatUtcToLocalDateTime } from "../../inventory/utils/inventoryFormat";
import { formatBackendError } from "../../purchases/api/purchasesApi";
import {
  salesApi,
  type SalesListResultDto,
  type SalesScannerOptionDto,
  type SalesStatusFilter,
} from "../api/salesApi";
import { SaleDetailModal } from "../components/SaleDetailModal";
import {
  formatMarginPct,
  getDatePresetRange,
  type SaleDatePreset,
} from "../utils/salesFormat";

interface SalesPageProps {
  onGoToProduct?: (productId: string) => void;
}

const DATE_PRESETS: Array<{ value: SaleDatePreset; label: string }> = [
  { value: "TODAY", label: "Hoy" },
  { value: "YESTERDAY", label: "Ayer" },
  { value: "LAST_7_DAYS", label: "Últimos 7 días" },
  { value: "THIS_MONTH", label: "Este mes" },
  { value: "ALL", label: "Todo" },
];

const STATUS_OPTIONS: Array<{ value: SalesStatusFilter; label: string }> = [
  { value: "ALL", label: "Todas" },
  { value: "COMPLETED", label: "Completadas" },
  { value: "WITH_RETURNS", label: "Con devolución" },
  { value: "CANCELLED", label: "Anuladas" },
];

function extractErrorMessage(err: unknown): string {
  if (typeof err === "string") return err;
  return formatBackendError(err);
}

export function SalesPage({ onGoToProduct }: SalesPageProps) {
  const searchRef = useRef<HTMLInputElement>(null);
  const { status: adminStatus, openAdminModal } = useAdmin();

  const initialRange = getDatePresetRange("THIS_MONTH");
  const [preset, setPreset] = useState<SaleDatePreset | null>("THIS_MONTH");
  const [dateFrom, setDateFrom] = useState(initialRange.dateFrom);
  const [dateTo, setDateTo] = useState(initialRange.dateTo);
  const [query, setQuery] = useState("");
  const [scannerFilter, setScannerFilter] = useState("ALL");
  const [statusFilter, setStatusFilter] = useState<SalesStatusFilter>("ALL");
  const [page, setPage] = useState(1);

  const [scannerOptions, setScannerOptions] = useState<SalesScannerOptionDto[]>(
    [],
  );
  const [activeScanners, setActiveScanners] = useState<Scanner[]>([]);
  const [result, setResult] = useState<SalesListResultDto | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [toast, setToast] = useState<string | null>(null);

  const [detailSaleId, setDetailSaleId] = useState<string | null>(null);
  const [detailRefreshKey, setDetailRefreshKey] = useState(0);
  const [returnSaleId, setReturnSaleId] = useState<string | null>(null);
  const [confirmCancelId, setConfirmCancelId] = useState<string | null>(null);
  const [busySaleId, setBusySaleId] = useState<string | null>(null);

  useEffect(() => {
    Promise.all([salesApi.salesListScanners(), api.listScanners()])
      .then(([hist, active]) => {
        setScannerOptions(hist);
        setActiveScanners(active);
      })
      .catch(() => {
        // leave empty lists silently
      });
  }, []);

  const loadSales = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const res = await salesApi.salesList({
        query: query.trim() || null,
        scannerId: scannerFilter === "ALL" ? null : scannerFilter,
        status: statusFilter,
        dateFrom: dateFrom || null,
        dateTo: dateTo || null,
        page,
        pageSize: 50,
      });
      setResult(res);
    } catch (err) {
      setError(extractErrorMessage(err));
    } finally {
      setLoading(false);
    }
  }, [
    query,
    scannerFilter,
    statusFilter,
    dateFrom,
    dateTo,
    page,
    adminStatus.unlocked,
  ]);

  useEffect(() => {
    const timer = window.setTimeout(() => {
      void loadSales();
    }, 120);
    return () => window.clearTimeout(timer);
  }, [loadSales]);

  useEffect(() => {
    if (!toast) return;
    const t = window.setTimeout(() => setToast(null), 4000);
    return () => window.clearTimeout(t);
  }, [toast]);

  useBarcodeScanner({
    enabled:
      detailSaleId === null &&
      returnSaleId === null &&
      confirmCancelId === null,
    targetInputRef: searchRef,
    onScan: ({ barcode }) => {
      setQuery(barcode);
      setPage(1);
    },
  });

  function applyPreset(next: SaleDatePreset) {
    const range = getDatePresetRange(next);
    setPreset(next);
    setDateFrom(range.dateFrom);
    setDateTo(range.dateTo);
    setPage(1);
  }

  async function handleConfirmCancel() {
    if (!confirmCancelId) return;
    const id = confirmCancelId;
    setBusySaleId(id);
    setError(null);
    try {
      await api.cancelSale(id, "Anulada desde Ventas");
      setConfirmCancelId(null);
      setToast("Venta anulada y stock restaurado a los lotes.");
      await loadSales();
      setDetailRefreshKey((k) => k + 1);
    } catch (err) {
      setError(extractErrorMessage(err));
      setConfirmCancelId(null);
    } finally {
      setBusySaleId(null);
    }
  }

  async function handleSubmitReturn(input: CreateSaleReturnInput) {
    const res = await api.createSaleReturn(input);
    setReturnSaleId(null);
    setToast(
      res.replacementSaleId
        ? `Cambio registrado (reintegro ${formatCents(res.totalRefundCents)}).`
        : `Devolución registrada (reintegro ${formatCents(res.totalRefundCents)}).`,
    );
    await loadSales();
    setDetailRefreshKey((k) => k + 1);
  }

  const summary = result?.summary;
  const items = result?.items ?? [];
  const totalCount = result?.totalCount ?? 0;
  const pageSize = result?.pageSize ?? 50;
  const totalPages = Math.max(1, Math.ceil(totalCount / pageSize));

  return (
    <div className="flex h-full flex-col overflow-y-auto p-6">
      <div className="mx-auto w-full max-w-6xl space-y-5">
        <div className="flex flex-wrap items-center justify-between gap-3 border-b border-slate-200 pb-3">
          <div>
            <h1 className="text-xl font-bold text-slate-900">Ventas</h1>
            <p className="text-xs text-slate-500">
              Historial completo por fecha y scanner, detalle de lotes FEFO,
              devoluciones y anulaciones
            </p>
          </div>
        </div>

        {/* KPI Strip */}
        <div className="grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-4">
          <div className="rounded-xl border border-slate-200 bg-white p-4">
            <p className="text-[11px] font-medium uppercase tracking-wide text-slate-500">
              Ventas completadas
            </p>
            <p className="mt-1 text-2xl font-bold text-slate-900">
              {summary ? summary.completedCount : "—"}
            </p>
            {summary && (
              <p className="mt-1 text-[11px] text-slate-500">
                Ticket prom.:{" "}
                <strong className="text-slate-700">
                  {formatCents(summary.averageTicketCents)}
                </strong>
                {summary.withReturnsCount > 0 && (
                  <span> · {summary.withReturnsCount} c/dev.</span>
                )}
                {summary.cancelledCount > 0 && (
                  <span> · {summary.cancelledCount} anul.</span>
                )}
              </p>
            )}
          </div>

          <div className="rounded-xl border border-slate-200 bg-white p-4">
            <p className="text-[11px] font-medium uppercase tracking-wide text-slate-500">
              Facturación bruta
            </p>
            <p className="mt-1 text-2xl font-bold text-slate-900">
              {summary ? formatCents(summary.grossSalesCents) : "—"}
            </p>
            {summary && summary.totalRefundedCents > 0 && (
              <p className="mt-1 text-[11px] font-medium text-amber-800">
                Reintegros: -{formatCents(summary.totalRefundedCents)}
              </p>
            )}
          </div>

          <div className="rounded-xl border border-slate-200 bg-white p-4">
            <p className="text-[11px] font-medium uppercase tracking-wide text-slate-500">
              Venta neta
            </p>
            <p className="mt-1 text-2xl font-bold text-slate-900">
              {summary ? formatCents(summary.netSalesCents) : "—"}
            </p>
          </div>

          <div className="rounded-xl border border-slate-200 bg-white p-4">
            <p className="text-[11px] font-medium uppercase tracking-wide text-slate-500">
              Ganancia bruta y margen
            </p>
            {adminStatus.unlocked &&
            summary?.grossProfitCents !== undefined ? (
              <>
                <p
                  className={`mt-1 text-2xl font-bold ${
                    summary.grossProfitCents >= 0
                      ? "text-emerald-700"
                      : "text-red-700"
                  }`}
                >
                  {formatCents(summary.grossProfitCents)}
                </p>
                <p className="mt-1 text-[11px] text-slate-500">
                  Margen:{" "}
                  <strong className="text-slate-800">
                    {summary.grossMarginPct !== undefined
                      ? formatMarginPct(summary.grossMarginPct)
                      : "—"}
                  </strong>
                  {summary.totalCostCents !== undefined && (
                    <span>
                      {" "}
                      · Costo: {formatCents(summary.totalCostCents)}
                    </span>
                  )}
                </p>
              </>
            ) : (
              <button
                type="button"
                onClick={() => openAdminModal("auto")}
                className="mt-1.5 inline-flex items-center gap-1.5 rounded-lg border border-slate-200 bg-slate-50 px-2.5 py-1.5 text-xs font-semibold text-slate-700 hover:bg-slate-100"
              >
                <LockClosedIcon className="h-3.5 w-3.5 text-slate-500" />
                <span>Ver con clave admin</span>
              </button>
            )}
          </div>
        </div>

        {/* Filters */}
        <div className="space-y-3 rounded-xl border border-slate-200 bg-white p-4">
          <div className="flex flex-wrap items-center justify-between gap-3">
            <div className="flex flex-wrap items-center gap-1.5">
              {DATE_PRESETS.map((p) => (
                <button
                  key={p.value}
                  type="button"
                  onClick={() => applyPreset(p.value)}
                  className={`rounded-full border px-3 py-1 text-xs font-semibold transition ${
                    preset === p.value
                      ? "border-slate-900 bg-slate-900 text-white"
                      : "border-slate-200 bg-slate-50 text-slate-700 hover:bg-slate-100"
                  }`}
                >
                  {p.label}
                </button>
              ))}
            </div>

            <div className="flex items-center gap-2">
              <input
                type="date"
                value={dateFrom}
                onChange={(e) => {
                  setPreset(null);
                  setDateFrom(e.target.value);
                  setPage(1);
                }}
                aria-label="Fecha desde"
                className="rounded-lg border border-slate-300 bg-white px-2.5 py-1.5 text-xs text-slate-700 focus:border-slate-900 focus:outline-none"
              />
              <span className="text-xs text-slate-400">a</span>
              <input
                type="date"
                value={dateTo}
                onChange={(e) => {
                  setPreset(null);
                  setDateTo(e.target.value);
                  setPage(1);
                }}
                aria-label="Fecha hasta"
                className="rounded-lg border border-slate-300 bg-white px-2.5 py-1.5 text-xs text-slate-700 focus:border-slate-900 focus:outline-none"
              />
            </div>
          </div>

          <div className="grid grid-cols-1 gap-3 md:grid-cols-12">
            <div className="relative md:col-span-5">
              <MagnifyingGlassIcon className="pointer-events-none absolute top-2.5 left-3 h-4 w-4 text-slate-400" />
              <input
                ref={searchRef}
                type="text"
                value={query}
                onChange={(e) => {
                  setQuery(e.target.value);
                  setPage(1);
                }}
                placeholder="Buscar producto, código de barras o ID de venta..."
                className="w-full rounded-lg border border-slate-300 bg-white py-2 pr-3 pl-9 text-sm text-slate-900 focus:border-slate-900 focus:outline-none"
              />
            </div>

            <div className="md:col-span-3">
              <select
                value={scannerFilter}
                onChange={(e) => {
                  setScannerFilter(e.target.value);
                  setPage(1);
                }}
                aria-label="Filtrar por scanner"
                className="w-full rounded-lg border border-slate-300 bg-white px-3 py-2 text-xs font-medium text-slate-700 focus:border-slate-900 focus:outline-none"
              >
                <option value="ALL">Todos los scanners</option>
                {scannerOptions.map((sc) => (
                  <option key={sc.id} value={sc.id}>
                    {sc.name}
                    {sc.isDeleted ? " (desvinculado)" : ""}
                  </option>
                ))}
              </select>
            </div>

            <div className="flex flex-wrap items-center gap-1 md:col-span-4 md:justify-end">
              {STATUS_OPTIONS.map((opt) => (
                <button
                  key={opt.value}
                  type="button"
                  onClick={() => {
                    setStatusFilter(opt.value);
                    setPage(1);
                  }}
                  className={`rounded-lg border px-2.5 py-1.5 text-[11px] font-semibold transition ${
                    statusFilter === opt.value
                      ? "border-slate-900 bg-slate-900 text-white"
                      : "border-slate-200 bg-slate-50 text-slate-700 hover:bg-slate-100"
                  }`}
                >
                  {opt.label}
                </button>
              ))}
            </div>
          </div>
        </div>

        {toast && (
          <div className="flex items-center gap-2 rounded-lg border border-emerald-200 bg-emerald-50 px-4 py-2.5 text-xs font-medium text-emerald-900">
            <CheckCircleIcon className="h-4 w-4 shrink-0 text-emerald-600" />
            <span>{toast}</span>
          </div>
        )}

        {error && (
          <div className="rounded-lg border border-red-200 bg-red-50 px-4 py-3 text-xs font-medium text-red-700">
            {error}
          </div>
        )}

        {/* Table */}
        <div className="overflow-hidden rounded-xl border border-slate-200 bg-white">
          <div className="overflow-x-auto">
            <table className="min-w-full divide-y divide-slate-200 text-left text-xs">
              <thead className="bg-slate-50 text-[11px] font-semibold uppercase tracking-wide text-slate-600">
                <tr>
                  <th className="px-4 py-3">Fecha y hora</th>
                  <th className="px-4 py-3">Scanner</th>
                  <th className="px-4 py-3">Ítems</th>
                  <th className="px-4 py-3">Estado</th>
                  <th className="px-4 py-3 text-right">Total</th>
                  {adminStatus.unlocked && (
                    <th className="px-4 py-3 text-right">Costo / Margen</th>
                  )}
                  <th className="px-4 py-3 text-right">Acciones</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-slate-100">
                {loading ? (
                  <tr>
                    <td
                      colSpan={adminStatus.unlocked ? 7 : 6}
                      className="px-4 py-10 text-center text-slate-500"
                    >
                      Cargando ventas...
                    </td>
                  </tr>
                ) : items.length === 0 ? (
                  <tr>
                    <td
                      colSpan={adminStatus.unlocked ? 7 : 6}
                      className="px-4 py-10 text-center text-slate-500"
                    >
                      No hay ventas que coincidan con los filtros seleccionados.
                    </td>
                  </tr>
                ) : (
                  items.map((sale) => {
                    const isCancelled = sale.status === "CANCELLED";
                    const isBusy = busySaleId === sale.id;
                    const visibleItems = sale.itemsSummary.slice(0, 3);
                    const hiddenCount =
                      sale.itemsSummary.length - visibleItems.length;

                    return (
                      <tr
                        key={sale.id}
                        className={
                          isCancelled
                            ? "bg-slate-50/70 text-slate-400"
                            : "hover:bg-slate-50/70"
                        }
                      >
                        <td className="whitespace-nowrap px-4 py-3 font-medium text-slate-700">
                          {formatUtcToLocalDateTime(sale.createdAt)}
                        </td>

                        <td className="whitespace-nowrap px-4 py-3">
                          <span className="rounded-md bg-slate-100 px-2 py-0.5 font-medium text-slate-700">
                            {sale.scannerName}
                          </span>
                        </td>

                        <td className="px-4 py-3">
                          <div className="flex flex-wrap gap-1.5">
                            {visibleItems.map((it, idx) => {
                              const isPack =
                                it.unitScale <= 1 && it.unitsPerPack > 1;
                              return (
                                <span
                                  key={`${sale.id}-${idx}`}
                                  className="rounded-md border border-slate-200 bg-slate-50 px-2 py-0.5 text-slate-700"
                                >
                                  {isPack
                                    ? `${it.packCount} × ${it.presentationName} ${it.productName}`
                                    : `${formatQty(
                                        it.quantity,
                                        it.unitScale,
                                        it.unitSymbol,
                                      )} ${it.productName}`}
                                </span>
                              );
                            })}
                            {hiddenCount > 0 && (
                              <span className="rounded-md bg-slate-100 px-2 py-0.5 text-[11px] font-medium text-slate-600">
                                +{hiddenCount} más
                              </span>
                            )}
                          </div>
                        </td>

                        <td className="whitespace-nowrap px-4 py-3">
                          <div className="flex flex-wrap items-center gap-1">
                            {isCancelled ? (
                              <span className="rounded-full bg-red-50 px-2.5 py-0.5 text-[10px] font-semibold text-red-700">
                                Anulada
                              </span>
                            ) : sale.hasReturns ? (
                              <span className="rounded-full bg-amber-50 px-2.5 py-0.5 text-[10px] font-semibold text-amber-800">
                                Con devolución
                              </span>
                            ) : (
                              <span className="rounded-full bg-emerald-50 px-2.5 py-0.5 text-[10px] font-semibold text-emerald-700">
                                Completada
                              </span>
                            )}
                            {sale.isReplacementSale && (
                              <span className="rounded-full bg-sky-50 px-2 py-0.5 text-[10px] font-semibold text-sky-800">
                                Cambio
                              </span>
                            )}
                          </div>
                        </td>

                        <td className="whitespace-nowrap px-4 py-3 text-right">
                          <div className="text-sm font-semibold text-slate-900">
                            {formatCents(sale.totalCents)}
                          </div>
                          {sale.refundedCents > 0 && (
                            <div className="text-[10px] font-medium text-amber-800">
                              Neto: {formatCents(sale.netTotalCents)}
                            </div>
                          )}
                        </td>

                        {adminStatus.unlocked && (
                          <td className="whitespace-nowrap px-4 py-3 text-right">
                            {!isCancelled && sale.costCents !== undefined ? (
                              <>
                                <div className="text-slate-700">
                                  {formatCents(sale.costCents)}
                                </div>
                                {sale.marginPct !== undefined && (
                                  <div
                                    className={`text-[10px] font-semibold ${
                                      sale.marginPct < 0
                                        ? "text-red-700"
                                        : "text-emerald-700"
                                    }`}
                                  >
                                    {formatMarginPct(sale.marginPct)}
                                  </div>
                                )}
                              </>
                            ) : (
                              <span className="text-slate-400">—</span>
                            )}
                          </td>
                        )}

                        <td className="whitespace-nowrap px-4 py-3 text-right">
                          <div className="inline-flex items-center justify-end gap-1.5">
                            <button
                              type="button"
                              onClick={() => setDetailSaleId(sale.id)}
                              className="inline-flex items-center gap-1 rounded-md border border-slate-200 bg-white px-2.5 py-1 text-[11px] font-medium text-slate-700 hover:bg-slate-100"
                            >
                              <EyeIcon className="h-3.5 w-3.5" />
                              Ver detalle
                            </button>

                            {!isCancelled && (
                              <>
                                <button
                                  type="button"
                                  disabled={isBusy}
                                  onClick={() => setReturnSaleId(sale.id)}
                                  title="Devolución / Cambio"
                                  className="inline-flex items-center gap-1 rounded-md border border-slate-200 bg-white px-2 py-1 text-[11px] font-medium text-slate-700 hover:bg-slate-100 disabled:opacity-40"
                                >
                                  <ArrowUturnLeftIcon className="h-3.5 w-3.5" />
                                  Devolución
                                </button>
                                {!sale.hasReturns && (
                                  <button
                                    type="button"
                                    disabled={isBusy}
                                    onClick={() => setConfirmCancelId(sale.id)}
                                    title="Anular venta"
                                    className="inline-flex items-center gap-1 rounded-md border border-red-200 bg-white px-2 py-1 text-[11px] font-medium text-red-700 hover:bg-red-50 disabled:opacity-40"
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
                  })
                )}
              </tbody>
            </table>
          </div>

          {totalCount > 0 && (
            <div className="flex flex-wrap items-center justify-between gap-2 border-t border-slate-200 bg-slate-50 px-4 py-2.5 text-xs text-slate-600">
              <span>
                Mostrando {items.length} de {totalCount} ventas
              </span>
              <div className="flex items-center gap-2">
                <button
                  type="button"
                  disabled={page <= 1}
                  onClick={() => setPage((p) => Math.max(1, p - 1))}
                  className="rounded border border-slate-300 bg-white px-2.5 py-1 font-medium text-slate-700 hover:bg-slate-100 disabled:opacity-40"
                >
                  Anterior
                </button>
                <span>
                  Página {page} de {totalPages}
                </span>
                <button
                  type="button"
                  disabled={page >= totalPages}
                  onClick={() => setPage((p) => Math.min(totalPages, p + 1))}
                  className="rounded border border-slate-300 bg-white px-2.5 py-1 font-medium text-slate-700 hover:bg-slate-100 disabled:opacity-40"
                >
                  Siguiente
                </button>
              </div>
            </div>
          )}
        </div>
      </div>

      <SaleDetailModal
        saleId={detailSaleId}
        refreshKey={detailRefreshKey}
        onClose={() => setDetailSaleId(null)}
        onSelectSale={(id) => setDetailSaleId(id)}
        onOpenReturn={(id) => setReturnSaleId(id)}
        onRequestCancel={(id) => setConfirmCancelId(id)}
        onGoToProduct={onGoToProduct}
      />

      <ReturnExchangeModal
        saleId={returnSaleId}
        scanners={activeScanners}
        onClose={() => setReturnSaleId(null)}
        onSubmit={handleSubmitReturn}
      />

      <ConfirmDialog
        open={confirmCancelId !== null}
        variant="danger"
        confirmTone="danger"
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
        onConfirm={() => void handleConfirmCancel()}
      />
    </div>
  );
}
