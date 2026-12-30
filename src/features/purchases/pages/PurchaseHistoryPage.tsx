import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  ExclamationTriangleIcon,
  EyeIcon,
  MagnifyingGlassIcon,
} from "@heroicons/react/24/outline";
import { formatCents } from "../../../api/tauri";
import { AlertDialog } from "../../../shared/components/AlertDialog";
import { useBarcodeScanner } from "../../../shared/hooks/useBarcodeScanner";
import {
  formatBackendError,
  purchasesApi,
  type PurchaseListResultDto,
  type SupplierDto,
} from "../api/purchasesApi";
import { CancelPurchaseModal } from "../components/CancelPurchaseModal";
import { PurchaseDetailModal } from "../components/PurchaseDetailModal";
import { SupplierCombobox } from "../components/SupplierCombobox";
import { isoDateToDisplay } from "../utils/expiryDate";

function monthDateRange(yearMonth: string): { from: string; to: string } {
  const [yStr, mStr] = yearMonth.split("-");
  const y = Number.parseInt(yStr ?? "2026", 10);
  const m = Number.parseInt(mStr ?? "1", 10);
  const lastDay = new Date(y, m, 0).getDate();
  const mm = String(m).padStart(2, "0");
  const dd = String(lastDay).padStart(2, "0");
  return {
    from: `${y}-${mm}-01`,
    to: `${y}-${mm}-${dd}`,
  };
}

function currentYearMonth(): string {
  const now = new Date();
  const y = now.getFullYear();
  const m = String(now.getMonth() + 1).padStart(2, "0");
  return `${y}-${m}`;
}

interface PurchaseHistoryPageProps {
  onGoToProduct?: (productId: string) => void;
}

export function PurchaseHistoryPage({
  onGoToProduct,
}: PurchaseHistoryPageProps) {
  const productFilterRef = useRef<HTMLInputElement>(null);

  const [periodMode, setPeriodMode] = useState<"month" | "range">("month");
  const [selectedMonth, setSelectedMonth] = useState<string>(currentYearMonth);
  const [rangeFrom, setRangeFrom] = useState("");
  const [rangeTo, setRangeTo] = useState("");
  const [supplierId, setSupplierId] = useState("");
  const [documentQuery, setDocumentQuery] = useState("");
  const [productQuery, setProductQuery] = useState("");
  const [statusFilter, setStatusFilter] = useState<
    "ALL" | "COMPLETED" | "CANCELLED"
  >("ALL");
  const [page, setPage] = useState(1);

  const [suppliers, setSuppliers] = useState<SupplierDto[]>([]);
  const [result, setResult] = useState<PurchaseListResultDto | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  const [detailPurchaseId, setDetailPurchaseId] = useState<string | null>(null);
  const [cancelPurchaseId, setCancelPurchaseId] = useState<string | null>(null);
  const [detailRefreshTick, setDetailRefreshTick] = useState(0);

  const effectiveDates = useMemo(() => {
    if (periodMode === "month" && /^\d{4}-\d{2}$/.test(selectedMonth)) {
      return monthDateRange(selectedMonth);
    }
    return {
      from: rangeFrom.trim() || null,
      to: rangeTo.trim() || null,
    };
  }, [periodMode, selectedMonth, rangeFrom, rangeTo]);

  useEffect(() => {
    purchasesApi
      .supplierList()
      .then((list) => setSuppliers(list))
      .catch(() => setSuppliers([]));
  }, []);

  const loadHistory = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const res = await purchasesApi.purchaseList({
        dateFrom: effectiveDates.from,
        dateTo: effectiveDates.to,
        supplierId: supplierId || null,
        documentNumberQuery: documentQuery.trim() || null,
        productQuery: productQuery.trim() || null,
        status: statusFilter,
        page,
        pageSize: 50,
      });
      setResult(res);
    } catch (err) {
      setError(formatBackendError(err));
    } finally {
      setLoading(false);
    }
  }, [
    effectiveDates.from,
    effectiveDates.to,
    supplierId,
    documentQuery,
    productQuery,
    statusFilter,
    page,
  ]);

  useEffect(() => {
    const timer = window.setTimeout(() => {
      void loadHistory();
    }, 120);
    return () => window.clearTimeout(timer);
  }, [loadHistory]);

  useBarcodeScanner({
    enabled: detailPurchaseId === null && cancelPurchaseId === null,
    targetInputRef: productFilterRef,
    onScan: ({ barcode }) => {
      setProductQuery(barcode);
      setPage(1);
    },
  });

  const totalPages = result
    ? Math.max(1, Math.ceil(result.totalCount / result.pageSize))
    : 1;

  return (
    <div className="space-y-4">
      <section className="rounded-xl border border-slate-200 bg-white p-4 shadow-xs">
        <div className="grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-6">
          <div>
            <div className="flex items-center justify-between text-xs font-medium text-slate-600">
              <span>Período</span>
              <button
                type="button"
                onClick={() => {
                  setPeriodMode((m) => (m === "month" ? "range" : "month"));
                  setPage(1);
                }}
                className="text-[11px] font-semibold text-slate-700 underline hover:text-slate-900"
              >
                {periodMode === "month" ? "Usar rango" : "Usar mes"}
              </button>
            </div>
            {periodMode === "month" ? (
              <input
                type="month"
                value={selectedMonth}
                onChange={(e) => {
                  setSelectedMonth(e.target.value);
                  setPage(1);
                }}
                className="mt-1 w-full rounded-lg border border-slate-300 bg-white px-3 py-2 text-xs text-slate-900 focus:border-slate-900 focus:outline-none"
              />
            ) : (
              <div className="mt-1 grid grid-cols-2 gap-1.5">
                <input
                  type="date"
                  value={rangeFrom}
                  onChange={(e) => {
                    setRangeFrom(e.target.value);
                    setPage(1);
                  }}
                  className="w-full rounded-lg border border-slate-300 bg-white px-2 py-2 text-[11px] text-slate-900 focus:border-slate-900 focus:outline-none"
                />
                <input
                  type="date"
                  value={rangeTo}
                  onChange={(e) => {
                    setRangeTo(e.target.value);
                    setPage(1);
                  }}
                  className="w-full rounded-lg border border-slate-300 bg-white px-2 py-2 text-[11px] text-slate-900 focus:border-slate-900 focus:outline-none"
                />
              </div>
            )}
          </div>

          <div className="lg:col-span-2">
            <label className="block text-xs font-medium text-slate-600">
              Proveedor
            </label>
            <SupplierCombobox
              suppliers={suppliers}
              value={supplierId}
              allowCreate={false}
              allowClear
              placeholder="Todos los proveedores..."
              onSelect={(nextId) => {
                setSupplierId(nextId);
                setPage(1);
              }}
            />
          </div>

          <div>
            <label className="block text-xs font-medium text-slate-600">
              Nº de comprobante
            </label>
            <input
              type="text"
              value={documentQuery}
              onChange={(e) => {
                setDocumentQuery(e.target.value);
                setPage(1);
              }}
              placeholder="Ej: 0001-00045"
              className="mt-1 w-full rounded-lg border border-slate-300 bg-white px-3 py-2 text-xs text-slate-900 placeholder:text-slate-400 focus:border-slate-900 focus:outline-none"
            />
          </div>

          <div>
            <label className="block text-xs font-medium text-slate-600">
              Producto o código (unidad/caja)
            </label>
            <div className="relative mt-1">
              <MagnifyingGlassIcon className="pointer-events-none absolute top-2.5 left-2.5 h-3.5 w-3.5 text-slate-400" />
              <input
                ref={productFilterRef}
                type="text"
                value={productQuery}
                onChange={(e) => {
                  setProductQuery(e.target.value);
                  setPage(1);
                }}
                placeholder="Nombre o escaneo..."
                className="w-full rounded-lg border border-slate-300 bg-white py-2 pr-3 pl-8 text-xs text-slate-900 placeholder:text-slate-400 focus:border-slate-900 focus:outline-none"
              />
            </div>
          </div>

          <div>
            <label className="block text-xs font-medium text-slate-600">
              Estado
            </label>
            <select
              value={statusFilter}
              onChange={(e) => {
                setStatusFilter(
                  e.target.value as "ALL" | "COMPLETED" | "CANCELLED",
                );
                setPage(1);
              }}
              className="mt-1 w-full rounded-lg border border-slate-300 bg-white px-3 py-2 text-xs text-slate-900 focus:border-slate-900 focus:outline-none"
            >
              <option value="ALL">Todas</option>
              <option value="COMPLETED">Completadas</option>
              <option value="CANCELLED">Anuladas</option>
            </select>
          </div>
        </div>
      </section>

      <div className="overflow-x-auto rounded-xl border border-slate-200 bg-white shadow-xs">
        <table className="min-w-full divide-y divide-slate-200 text-left text-xs">
          <thead className="bg-slate-50 text-slate-600">
            <tr>
              <th className="px-4 py-2.5 font-semibold">Fecha</th>
              <th className="px-4 py-2.5 font-semibold">Proveedor</th>
              <th className="px-4 py-2.5 font-semibold">Comprobante</th>
              <th className="px-4 py-2.5 text-center font-semibold">Líneas</th>
              <th className="px-4 py-2.5 text-right font-semibold">Total</th>
              <th className="px-4 py-2.5 font-semibold">Estado</th>
              <th className="px-4 py-2.5 text-right font-semibold">Acciones</th>
            </tr>
          </thead>
          <tbody className="divide-y divide-slate-100">
            {loading && !result ? (
              <tr>
                <td
                  colSpan={7}
                  className="px-4 py-10 text-center text-slate-500"
                >
                  Cargando historial de compras...
                </td>
              </tr>
            ) : !result || result.items.length === 0 ? (
              <tr>
                <td
                  colSpan={7}
                  className="px-4 py-10 text-center text-slate-500"
                >
                  No hay compras que coincidan con los filtros seleccionados.
                </td>
              </tr>
            ) : (
              result.items.map((row) => (
                <tr
                  key={row.id}
                  onClick={() => setDetailPurchaseId(row.id)}
                  className="cursor-pointer hover:bg-slate-50"
                >
                  <td className="whitespace-nowrap px-4 py-2.5 font-medium text-slate-800">
                    {isoDateToDisplay(row.purchaseDate)}
                  </td>
                  <td className="px-4 py-2.5">
                    <div className="flex flex-wrap items-center gap-1.5">
                      <span className="font-semibold text-slate-900">
                        {row.supplierName}
                      </span>
                      {row.supplierIsSystem && (
                        <span className="rounded-full bg-amber-100 px-2 py-0.5 text-[10px] font-semibold text-amber-900">
                          Costos estimados
                        </span>
                      )}
                    </div>
                  </td>
                  <td className="whitespace-nowrap px-4 py-2.5 font-mono text-slate-600">
                    {row.documentNumber ?? "—"}
                  </td>
                  <td className="whitespace-nowrap px-4 py-2.5 text-center text-slate-700">
                    {row.itemsCount}
                  </td>
                  <td className="whitespace-nowrap px-4 py-2.5 text-right font-semibold text-slate-900">
                    <div className="inline-flex items-center gap-1.5">
                      {row.hasCostIncrease && (
                        <ExclamationTriangleIcon
                          title="Incluye subas de costo"
                          className="h-3.5 w-3.5 text-amber-600"
                        />
                      )}
                      <span>{formatCents(row.totalCents)}</span>
                    </div>
                  </td>
                  <td className="whitespace-nowrap px-4 py-2.5">
                    <span
                      className={`rounded-full px-2 py-0.5 text-[10px] font-semibold ${
                        row.status === "COMPLETED"
                          ? "bg-emerald-100 text-emerald-800"
                          : "bg-red-100 text-red-800"
                      }`}
                    >
                      {row.status === "COMPLETED" ? "Completada" : "Anulada"}
                    </span>
                  </td>
                  <td
                    className="whitespace-nowrap px-4 py-2.5 text-right"
                    onClick={(e) => e.stopPropagation()}
                  >
                    <button
                      type="button"
                      onClick={() => setDetailPurchaseId(row.id)}
                      className="inline-flex items-center gap-1 rounded-md border border-slate-200 bg-white px-2.5 py-1 text-xs font-medium text-slate-700 hover:bg-slate-100"
                    >
                      <EyeIcon className="h-3.5 w-3.5" />
                      Ver detalle
                    </button>
                  </td>
                </tr>
              ))
            )}
          </tbody>
        </table>
      </div>

      <footer className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-slate-200 bg-white px-4 py-3 text-xs shadow-xs">
        <div className="flex items-center gap-2 text-slate-600">
          <span>
            {result ? `${result.totalCount} compras` : "0 compras"} · Página{" "}
            {page} de {totalPages}
          </span>
          {totalPages > 1 && (
            <div className="ml-2 inline-flex items-center gap-1">
              <button
                type="button"
                disabled={page <= 1}
                onClick={() => setPage((p) => Math.max(1, p - 1))}
                className="rounded border border-slate-300 px-2 py-1 font-medium text-slate-700 hover:bg-slate-100 disabled:opacity-40"
              >
                Anterior
              </button>
              <button
                type="button"
                disabled={page >= totalPages}
                onClick={() => setPage((p) => Math.min(totalPages, p + 1))}
                className="rounded border border-slate-300 px-2 py-1 font-medium text-slate-700 hover:bg-slate-100 disabled:opacity-40"
              >
                Siguiente
              </button>
            </div>
          )}
        </div>

        <div className="text-slate-600">
          Total del período (solo completadas):{" "}
          <strong className="text-sm text-slate-900">
            {result ? formatCents(result.completedTotalCents) : "$0,00"}
          </strong>
        </div>
      </footer>

      <PurchaseDetailModal
        purchaseId={detailPurchaseId}
        onClose={() => setDetailPurchaseId(null)}
        onRequestCancel={(id) => setCancelPurchaseId(id)}
        refreshTick={detailRefreshTick}
      />

      <CancelPurchaseModal
        purchaseId={cancelPurchaseId}
        onClose={() => setCancelPurchaseId(null)}
        onCancelled={async () => {
          setDetailRefreshTick((t) => t + 1);
          await loadHistory();
        }}
        onGoToProduct={onGoToProduct}
      />

      <AlertDialog
        open={error !== null}
        title="Atención"
        message={error ?? ""}
        variant="error"
        onClose={() => setError(null)}
      />
    </div>
  );
}
