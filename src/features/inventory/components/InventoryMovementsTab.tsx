import { useCallback, useEffect, useRef, useState } from "react";
import { MagnifyingGlassIcon, XMarkIcon } from "@heroicons/react/24/outline";
import { useAdmin } from "../../../shared/context/AdminContext";
import { useBarcodeScanner } from "../../../shared/hooks/useBarcodeScanner";
import { formatBackendError } from "../../purchases/api/purchasesApi";
import {
  formatMoneyCents,
  isoDateToDisplay,
} from "../../purchases/utils/expiryDate";
import {
  inventoryApi,
  type StockMovementListResultDto,
} from "../api/inventoryApi";
import {
  formatSignedQty,
  formatUtcToLocalDateTime,
  getMovementReasonMeta,
} from "../utils/inventoryFormat";

interface InventoryMovementsTabProps {
  productFilter: { id: string; name: string } | null;
  onClearProductFilter: () => void;
}

const REASON_OPTIONS: Array<{ value: string; label: string }> = [
  { value: "ALL", label: "Todos los motivos" },
  { value: "PURCHASE", label: "Compras" },
  { value: "SALE", label: "Ventas" },
  { value: "RETURN_RESTOCK", label: "Devoluciones" },
  { value: "CANCELLATIONS", label: "Anulaciones (compra/venta)" },
  { value: "WASTE", label: "Mermas (todas)" },
  { value: "WASTE_EXPIRED", label: "Merma por vencimiento" },
  { value: "WASTE_DAMAGED", label: "Merma por rotura" },
  { value: "ADJUSTMENTS", label: "Ajustes (manual/conteo)" },
  { value: "MANUAL_ADJUSTMENT", label: "Ajuste manual" },
  { value: "COUNT_ADJUSTMENT", label: "Conteo físico" },
];

export function InventoryMovementsTab({
  productFilter,
  onClearProductFilter,
}: InventoryMovementsTabProps) {
  const searchRef = useRef<HTMLInputElement>(null);
  const { status: adminStatus } = useAdmin();

  const [query, setQuery] = useState("");
  const [reason, setReason] = useState("ALL");
  const [dateFrom, setDateFrom] = useState("");
  const [dateTo, setDateTo] = useState("");
  const [page, setPage] = useState(1);

  const [result, setResult] = useState<StockMovementListResultDto | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    setPage(1);
  }, [productFilter?.id]);

  const loadMovements = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const res = await inventoryApi.inventoryMovementList({
        query: query.trim() || null,
        productId: productFilter?.id ?? null,
        reason,
        dateFrom: dateFrom || null,
        dateTo: dateTo || null,
        page,
        pageSize: 50,
      });
      setResult(res);
    } catch (err) {
      setError(formatBackendError(err));
    } finally {
      setLoading(false);
    }
  }, [query, productFilter?.id, reason, dateFrom, dateTo, page, adminStatus.unlocked]);

  useEffect(() => {
    const timer = window.setTimeout(() => {
      void loadMovements();
    }, 120);
    return () => window.clearTimeout(timer);
  }, [loadMovements]);

  useBarcodeScanner({
    enabled: true,
    targetInputRef: searchRef,
    onScan: ({ barcode }) => {
      setQuery(barcode);
      setPage(1);
    },
  });

  const items = result?.items ?? [];
  const totalCount = result?.totalCount ?? 0;
  const pageSize = result?.pageSize ?? 50;
  const totalPages = Math.max(1, Math.ceil(totalCount / pageSize));

  return (
    <div className="space-y-4">
      <div className="space-y-3 rounded-xl border border-slate-200 bg-white p-4">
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
              placeholder="Buscar producto, código o nota..."
              className="w-full rounded-lg border border-slate-300 bg-white py-2 pr-3 pl-9 text-sm text-slate-900 focus:border-slate-900 focus:outline-none"
            />
          </div>

          <div className="md:col-span-3">
            <select
              value={reason}
              onChange={(e) => {
                setReason(e.target.value);
                setPage(1);
              }}
              className="w-full rounded-lg border border-slate-300 bg-white px-3 py-2 text-xs font-medium text-slate-700 focus:border-slate-900 focus:outline-none"
            >
              {REASON_OPTIONS.map((opt) => (
                <option key={opt.value} value={opt.value}>
                  {opt.label}
                </option>
              ))}
            </select>
          </div>

          <div className="flex items-center gap-2 md:col-span-4">
            <input
              type="date"
              value={dateFrom}
              onChange={(e) => {
                setDateFrom(e.target.value);
                setPage(1);
              }}
              aria-label="Fecha desde"
              className="min-w-0 flex-1 rounded-lg border border-slate-300 bg-white px-2.5 py-2 text-xs text-slate-700 focus:border-slate-900 focus:outline-none"
            />
            <span className="text-xs text-slate-400">a</span>
            <input
              type="date"
              value={dateTo}
              onChange={(e) => {
                setDateTo(e.target.value);
                setPage(1);
              }}
              aria-label="Fecha hasta"
              className="min-w-0 flex-1 rounded-lg border border-slate-300 bg-white px-2.5 py-2 text-xs text-slate-700 focus:border-slate-900 focus:outline-none"
            />
          </div>
        </div>

        {(productFilter || dateFrom || dateTo || reason !== "ALL" || query) && (
          <div className="flex flex-wrap items-center gap-2">
            {productFilter && (
              <span className="inline-flex items-center gap-1 rounded-full border border-sky-200 bg-sky-50 px-2.5 py-1 text-xs font-semibold text-sky-900">
                Producto: {productFilter.name}
                <button
                  type="button"
                  onClick={onClearProductFilter}
                  aria-label="Quitar filtro de producto"
                  className="rounded-full p-0.5 hover:bg-sky-200/70"
                >
                  <XMarkIcon className="h-3.5 w-3.5" />
                </button>
              </span>
            )}
            <button
              type="button"
              onClick={() => {
                setQuery("");
                setReason("ALL");
                setDateFrom("");
                setDateTo("");
                onClearProductFilter();
                setPage(1);
              }}
              className="text-xs font-medium text-slate-500 underline hover:text-slate-900"
            >
              Limpiar filtros
            </button>
          </div>
        )}
      </div>

      {error && (
        <div className="rounded-lg border border-red-200 bg-red-50 px-4 py-3 text-xs font-medium text-red-700">
          {error}
        </div>
      )}

      <div className="overflow-hidden rounded-xl border border-slate-200 bg-white">
        <div className="overflow-x-auto">
          <table className="min-w-full divide-y divide-slate-200 text-left text-xs">
            <thead className="bg-slate-50 text-[11px] font-semibold uppercase tracking-wide text-slate-600">
              <tr>
                <th className="px-3.5 py-3">Fecha y hora</th>
                <th className="px-3.5 py-3">Producto</th>
                <th className="px-3.5 py-3">Lote</th>
                <th className="px-3.5 py-3">Motivo</th>
                <th className="px-3.5 py-3 text-right">Variación</th>
                {adminStatus.unlocked && (
                  <th className="px-3.5 py-3 text-right">Impacto costo</th>
                )}
                <th className="px-3.5 py-3">Nota / Referencia</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-slate-100">
              {loading ? (
                <tr>
                  <td
                    colSpan={adminStatus.unlocked ? 7 : 6}
                    className="px-4 py-10 text-center text-slate-500"
                  >
                    Cargando movimientos...
                  </td>
                </tr>
              ) : items.length === 0 ? (
                <tr>
                  <td
                    colSpan={adminStatus.unlocked ? 7 : 6}
                    className="px-4 py-10 text-center text-slate-500"
                  >
                    Sin movimientos para los filtros seleccionados.
                  </td>
                </tr>
              ) : (
                items.map((mov) => {
                  const meta = getMovementReasonMeta(mov.reason);
                  const isPos = mov.quantityDelta > 0;
                  return (
                    <tr key={mov.id} className="hover:bg-slate-50/70">
                      <td className="whitespace-nowrap px-3.5 py-2.5 text-slate-600">
                        {formatUtcToLocalDateTime(mov.createdAt)}
                      </td>
                      <td className="px-3.5 py-2.5">
                        <div className="font-semibold text-slate-900">
                          {mov.productName}
                        </div>
                        {mov.productBrand && (
                          <div className="text-[11px] text-slate-500">
                            {mov.productBrand}
                          </div>
                        )}
                      </td>
                      <td className="whitespace-nowrap px-3.5 py-2.5 text-slate-600">
                        {mov.batchExpiryDate
                          ? `Vto ${isoDateToDisplay(mov.batchExpiryDate)}`
                          : "No perecedero"}
                      </td>
                      <td className="whitespace-nowrap px-3.5 py-2.5">
                        <span
                          className={`rounded-full px-2 py-0.5 text-[10px] font-semibold ${meta.badgeClass}`}
                        >
                          {meta.label}
                        </span>
                      </td>
                      <td
                        className={`whitespace-nowrap px-3.5 py-2.5 text-right font-semibold ${
                          isPos ? "text-emerald-700" : "text-red-700"
                        }`}
                      >
                        {formatSignedQty(
                          mov.quantityDelta,
                          mov.unitScale,
                          mov.unitSymbol,
                        )}
                      </td>
                      {adminStatus.unlocked && (
                        <td
                          className={`whitespace-nowrap px-3.5 py-2.5 text-right font-medium ${
                            (mov.costImpactCents ?? 0) >= 0
                              ? "text-emerald-700"
                              : "text-red-700"
                          }`}
                        >
                          {mov.costImpactCents !== undefined
                            ? `${mov.costImpactCents > 0 ? "+" : ""}${formatMoneyCents(mov.costImpactCents)}`
                            : "—"}
                        </td>
                      )}
                      <td className="max-w-xs px-3.5 py-2.5 text-slate-600">
                        <div className="truncate" title={mov.note ?? undefined}>
                          {mov.note || "—"}
                        </div>
                        {mov.scannerName && (
                          <div className="text-[10px] text-slate-400">
                            Scanner: {mov.scannerName}
                          </div>
                        )}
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
              Mostrando {items.length} de {totalCount} movimientos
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
  );
}
