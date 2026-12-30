import { useCallback, useEffect, useMemo, useState } from "react";
import {
  ArrowPathIcon,
  LockClosedIcon,
  MagnifyingGlassIcon,
} from "@heroicons/react/24/outline";
import { formatCents, formatQty } from "../../../api/tauri";
import { useAdmin } from "../../../shared/context/AdminContext";
import { isAdminRequiredError } from "../../inventory/utils/inventoryFormat";
import { formatBackendError } from "../../purchases/api/purchasesApi";
import { isoDateToDisplay } from "../../purchases/utils/expiryDate";
import { formatMarginPct } from "../../sales/utils/salesFormat";
import {
  financeApi,
  type FinanceOverviewDto,
} from "../api/financeApi";
import {
  formatSignedCents,
  getFinanceDatePresetRange,
  shortLocalDateLabel,
  type FinanceDatePreset,
} from "../utils/financeFormat";

interface FinancePageProps {
  onGoToProduct?: (productId: string) => void;
}

type BottomTab = "products" | "waste" | "suppliers";
type ProductSortMode = "REVENUE" | "PROFIT" | "LOWEST_MARGIN";

const DATE_PRESETS: Array<{ value: FinanceDatePreset; label: string }> = [
  { value: "TODAY", label: "Hoy" },
  { value: "LAST_7_DAYS", label: "Últimos 7 días" },
  { value: "LAST_30_DAYS", label: "Últimos 30 días" },
  { value: "THIS_MONTH", label: "Este mes" },
  { value: "PREV_MONTH", label: "Mes anterior" },
  { value: "ALL", label: "Todo" },
];

export function FinancePage({ onGoToProduct }: FinancePageProps) {
  const { status: adminStatus, openAdminModal, refreshStatus } = useAdmin();

  const initialRange = getFinanceDatePresetRange("THIS_MONTH");
  const [preset, setPreset] = useState<FinanceDatePreset | null>("THIS_MONTH");
  const [dateFrom, setDateFrom] = useState(initialRange.dateFrom);
  const [dateTo, setDateTo] = useState(initialRange.dateTo);

  const [overview, setOverview] = useState<FinanceOverviewDto | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const [bottomTab, setBottomTab] = useState<BottomTab>("products");
  const [prodQuery, setProdQuery] = useState("");
  const [prodSort, setProdSort] = useState<ProductSortMode>("REVENUE");

  // Clear financial data immediately whenever admin locks
  useEffect(() => {
    if (!adminStatus.unlocked) {
      setOverview(null);
      setError(null);
      setLoading(false);
    }
  }, [adminStatus.unlocked]);

  const loadOverview = useCallback(async () => {
    if (!adminStatus.unlocked) return;
    setLoading(true);
    setError(null);
    try {
      const data = await financeApi.financeOverview({
        dateFrom: dateFrom || null,
        dateTo: dateTo || null,
      });
      setOverview(data);
    } catch (err) {
      if (isAdminRequiredError(err)) {
        setOverview(null);
        await refreshStatus();
      } else {
        setError(typeof err === "string" ? err : formatBackendError(err));
      }
    } finally {
      setLoading(false);
    }
  }, [adminStatus.unlocked, dateFrom, dateTo, refreshStatus]);

  useEffect(() => {
    if (!adminStatus.unlocked) return;
    void loadOverview();
  }, [adminStatus.unlocked, loadOverview]);

  function applyPreset(next: FinanceDatePreset) {
    const range = getFinanceDatePresetRange(next);
    setPreset(next);
    setDateFrom(range.dateFrom);
    setDateTo(range.dateTo);
  }

  const filteredProducts = useMemo(() => {
    if (!overview) return [];
    const q = prodQuery.trim().toLowerCase();
    const base = q
      ? overview.productProfitability.filter(
          (p) =>
            p.productName.toLowerCase().includes(q) ||
            (p.productBrand?.toLowerCase().includes(q) ?? false),
        )
      : [...overview.productProfitability];

    base.sort((a, b) => {
      if (prodSort === "PROFIT") {
        return b.profitCents - a.profitCents;
      }
      if (prodSort === "LOWEST_MARGIN") {
        const ma = a.marginPct ?? Number.POSITIVE_INFINITY;
        const mb = b.marginPct ?? Number.POSITIVE_INFINITY;
        return ma - mb;
      }
      return b.revenueCents - a.revenueCents;
    });
    return base;
  }, [overview, prodQuery, prodSort]);

  if (!adminStatus.unlocked) {
    return (
      <div className="flex h-full items-center justify-center p-8">
        <div className="max-w-md rounded-xl border border-slate-200 bg-white p-8 text-center shadow-xs">
          <div className="mx-auto mb-3 flex h-12 w-12 items-center justify-center rounded-full bg-slate-100 text-slate-700">
            <LockClosedIcon className="h-6 w-6" />
          </div>
          <h1 className="text-lg font-bold text-slate-900">
            Finanzas (solo administrador)
          </h1>
          <p className="mt-2 text-sm text-slate-600">
            Esta sección muestra facturación neta, costo real por lote (FEFO),
            márgenes, mermas y resultado operativo. Activá el modo administrador
            para acceder.
          </p>
          <button
            type="button"
            onClick={() => openAdminModal("auto")}
            className="mt-5 inline-flex items-center gap-2 rounded-lg bg-slate-900 px-4 py-2.5 text-xs font-semibold text-white hover:bg-slate-800"
          >
            <LockClosedIcon className="h-4 w-4" />
            <span>
              {adminStatus.configured
                ? "Ingresar clave de administrador"
                : "Configurar clave de administrador"}
            </span>
          </button>
        </div>
      </div>
    );
  }

  const pnl = overview?.pnl;
  const dailySeries = overview?.dailySeries ?? [];
  const maxChartAbs = Math.max(
    1,
    ...dailySeries.map((d) =>
      Math.max(Math.abs(d.netSalesCents), Math.abs(d.grossProfitCents)),
    ),
  );
  const netWasteAndAdj = pnl
    ? pnl.adjustmentsNetCents - pnl.totalWasteCents
    : 0;

  return (
    <div className="flex h-full flex-col overflow-y-auto p-6">
      <div className="mx-auto w-full max-w-6xl space-y-5">
        {/* Header */}
        <div className="flex flex-wrap items-center justify-between gap-3 border-b border-slate-200 pb-3">
          <div>
            <h1 className="text-xl font-bold text-slate-900">Finanzas</h1>
            <p className="text-xs text-slate-500">
              Estado de resultados, costo real FEFO, márgenes, mermas y compras
              del período
            </p>
          </div>
          <button
            type="button"
            disabled={loading}
            onClick={() => void loadOverview()}
            className="inline-flex items-center gap-1.5 rounded-lg border border-slate-300 bg-white px-3 py-1.5 text-xs font-semibold text-slate-700 hover:bg-slate-100 disabled:opacity-50"
          >
            <ArrowPathIcon
              className={`h-4 w-4 ${loading ? "animate-spin" : ""}`}
            />
            Actualizar
          </button>
        </div>

        {/* Date Filter Bar */}
        <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-slate-200 bg-white p-3.5">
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
              }}
              aria-label="Fecha hasta"
              className="rounded-lg border border-slate-300 bg-white px-2.5 py-1.5 text-xs text-slate-700 focus:border-slate-900 focus:outline-none"
            />
          </div>
        </div>

        {error && (
          <div className="rounded-lg border border-red-200 bg-red-50 px-4 py-3 text-xs font-medium text-red-700">
            {error}
          </div>
        )}

        {/* 4 KPI Cards */}
        <div className="grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-4">
          <div className="rounded-xl border border-slate-200 bg-white p-4">
            <p className="text-[11px] font-medium uppercase tracking-wide text-slate-500">
              Venta neta
            </p>
            <p className="mt-1 text-2xl font-bold text-slate-900">
              {pnl ? formatCents(pnl.netSalesCents) : "—"}
            </p>
            {pnl && (
              <p className="mt-1 text-[11px] text-slate-500">
                {pnl.salesCount} {pnl.salesCount === 1 ? "venta" : "ventas"} ·
                prom. {formatCents(pnl.averageTicketCents)}
                {pnl.refundsCents > 0
                  ? ` · reint. -${formatCents(pnl.refundsCents)}`
                  : ""}
              </p>
            )}
          </div>

          <div className="rounded-xl border border-slate-200 bg-white p-4">
            <p className="text-[11px] font-medium uppercase tracking-wide text-slate-500">
              Ganancia bruta
            </p>
            <p
              className={`mt-1 text-2xl font-bold ${
                pnl && pnl.grossProfitCents < 0
                  ? "text-red-700"
                  : "text-emerald-700"
              }`}
            >
              {pnl ? formatCents(pnl.grossProfitCents) : "—"}
            </p>
            {pnl && (
              <p className="mt-1 text-[11px] text-slate-500">
                Margen:{" "}
                <strong className="text-slate-800">
                  {pnl.grossMarginPct !== null
                    ? formatMarginPct(pnl.grossMarginPct)
                    : "—"}
                </strong>{" "}
                · Costo {formatCents(pnl.netCogsCents)}
              </p>
            )}
          </div>

          <div className="rounded-xl border border-slate-200 bg-white p-4">
            <p className="text-[11px] font-medium uppercase tracking-wide text-slate-500">
              Mermas y ajustes
            </p>
            <p
              className={`mt-1 text-2xl font-bold ${
                netWasteAndAdj < 0
                  ? "text-red-700"
                  : netWasteAndAdj > 0
                    ? "text-emerald-700"
                    : "text-slate-900"
              }`}
            >
              {pnl ? formatSignedCents(netWasteAndAdj) : "—"}
            </p>
            {pnl && (
              <p className="mt-1 text-[11px] text-slate-500">
                Mermas: -{formatCents(pnl.totalWasteCents)} · Aj.:{" "}
                {formatSignedCents(pnl.adjustmentsNetCents)}
              </p>
            )}
          </div>

          <div className="rounded-xl border border-slate-200 bg-white p-4">
            <p className="text-[11px] font-medium uppercase tracking-wide text-slate-500">
              Resultado operativo
            </p>
            <p
              className={`mt-1 text-2xl font-bold ${
                pnl && pnl.operatingResultCents < 0
                  ? "text-red-700"
                  : "text-emerald-700"
              }`}
            >
              {pnl ? formatCents(pnl.operatingResultCents) : "—"}
            </p>
            <p className="mt-1 text-[11px] text-slate-500">
              Ganancia bruta − mermas ± ajustes
            </p>
          </div>
        </div>

        {/* Middle 2-column grid */}
        <div className="grid grid-cols-1 gap-4 lg:grid-cols-12">
          {/* Left: P&L + Capital */}
          <div className="space-y-4 lg:col-span-5">
            <div className="overflow-hidden rounded-xl border border-slate-200 bg-white">
              <div className="border-b border-slate-200 bg-slate-50 px-4 py-2.5">
                <h2 className="text-xs font-semibold uppercase tracking-wide text-slate-700">
                  Estado de resultados (P&amp;L)
                </h2>
              </div>
              {pnl ? (
                <div className="divide-y divide-slate-100 text-xs">
                  <div className="flex items-center justify-between px-4 py-2">
                    <span className="text-slate-600">
                      Ventas brutas ({pnl.salesCount})
                    </span>
                    <span className="font-medium text-slate-900">
                      {formatCents(pnl.grossSalesCents)}
                    </span>
                  </div>
                  <div className="flex items-center justify-between px-4 py-2">
                    <span className="text-slate-600">
                      − Reintegros ({pnl.returnsCount} dev.)
                    </span>
                    <span className="font-medium text-amber-800">
                      -{formatCents(pnl.refundsCents)}
                    </span>
                  </div>
                  <div className="flex items-center justify-between bg-slate-50/70 px-4 py-2 font-semibold">
                    <span className="text-slate-800">= Venta neta</span>
                    <span className="text-slate-900">
                      {formatCents(pnl.netSalesCents)}
                    </span>
                  </div>
                  <div className="flex items-center justify-between px-4 py-2">
                    <span className="text-slate-600">
                      − Costo real vendido (FEFO)
                    </span>
                    <span className="font-medium text-slate-800">
                      -{formatCents(pnl.netCogsCents)}
                    </span>
                  </div>
                  <div className="flex items-center justify-between bg-slate-50/70 px-4 py-2 font-semibold">
                    <span className="text-slate-800">
                      = Ganancia bruta
                      {pnl.grossMarginPct !== null
                        ? ` (${formatMarginPct(pnl.grossMarginPct)})`
                        : ""}
                    </span>
                    <span
                      className={
                        pnl.grossProfitCents >= 0
                          ? "text-emerald-700"
                          : "text-red-700"
                      }
                    >
                      {formatCents(pnl.grossProfitCents)}
                    </span>
                  </div>
                  <div className="flex items-center justify-between px-4 py-2">
                    <span className="text-slate-600">
                      − Mermas (vto. {formatCents(pnl.wasteExpiredCents)} / rot.{" "}
                      {formatCents(pnl.wasteDamagedCents)})
                    </span>
                    <span className="font-medium text-red-700">
                      -{formatCents(pnl.totalWasteCents)}
                    </span>
                  </div>
                  <div className="flex items-center justify-between px-4 py-2">
                    <span className="text-slate-600">
                      ± Ajustes de inventario
                    </span>
                    <span
                      className={`font-medium ${
                        pnl.adjustmentsNetCents > 0
                          ? "text-emerald-700"
                          : pnl.adjustmentsNetCents < 0
                            ? "text-red-700"
                            : "text-slate-600"
                      }`}
                    >
                      {formatSignedCents(pnl.adjustmentsNetCents)}
                    </span>
                  </div>
                  <div className="flex items-center justify-between bg-slate-900 px-4 py-2.5 text-sm font-bold text-white">
                    <span>= Resultado operativo</span>
                    <span>{formatCents(pnl.operatingResultCents)}</span>
                  </div>
                  {pnl.returnDiscardCostCents > 0 && (
                    <div className="bg-amber-50/70 px-4 py-2 text-[11px] text-amber-900">
                      Nota informativa: las devoluciones descartadas suman{" "}
                      <strong>{formatCents(pnl.returnDiscardCostCents)}</strong>{" "}
                      de costo (ya incluido en el costo vendido FEFO).
                    </div>
                  )}
                </div>
              ) : (
                <div className="px-4 py-8 text-center text-xs text-slate-500">
                  {loading ? "Calculando..." : "Sin datos."}
                </div>
              )}
            </div>

            <div className="grid grid-cols-2 gap-3">
              <div className="rounded-xl border border-slate-200 bg-white p-4">
                <p className="text-[11px] font-medium uppercase tracking-wide text-slate-500">
                  Compras del período
                </p>
                <p className="mt-1 text-lg font-bold text-slate-900">
                  {pnl ? formatCents(pnl.purchasesTotalCents) : "—"}
                </p>
                <p className="mt-0.5 text-[11px] text-slate-500">
                  {pnl ? `${pnl.purchasesCount} comprobantes` : ""}
                </p>
              </div>
              <div className="rounded-xl border border-slate-200 bg-white p-4">
                <p className="text-[11px] font-medium uppercase tracking-wide text-slate-500">
                  Stock valorizado hoy
                </p>
                <p className="mt-1 text-lg font-bold text-slate-900">
                  {pnl
                    ? formatCents(pnl.currentInventoryValuationCents)
                    : "—"}
                </p>
                <p className="mt-0.5 text-[11px] text-slate-500">
                  Lotes activos al costo
                </p>
              </div>
            </div>
          </div>

          {/* Right: Daily evolution chart + table */}
          <div className="overflow-hidden rounded-xl border border-slate-200 bg-white lg:col-span-7">
            <div className="flex flex-wrap items-center justify-between gap-2 border-b border-slate-200 bg-slate-50 px-4 py-2.5">
              <h2 className="text-xs font-semibold uppercase tracking-wide text-slate-700">
                Evolución diaria
              </h2>
              <div className="flex items-center gap-3 text-[11px] text-slate-600">
                <span className="inline-flex items-center gap-1">
                  <span className="h-2.5 w-2.5 rounded-sm bg-slate-800" />
                  Venta neta
                </span>
                <span className="inline-flex items-center gap-1">
                  <span className="h-2.5 w-2.5 rounded-sm bg-emerald-500" />
                  Ganancia bruta
                </span>
              </div>
            </div>

            {dailySeries.length === 0 ? (
              <div className="flex h-64 items-center justify-center px-4 text-xs text-slate-500">
                No hay movimientos financieros registrados en este período.
              </div>
            ) : (
              <div className="space-y-4 p-4">
                {/* Pure CSS Bar Chart */}
                <div className="flex h-44 items-end gap-2 overflow-x-auto border-b border-slate-200 pb-2">
                  {dailySeries.map((pt) => {
                    const salesH = Math.max(
                      pt.netSalesCents > 0 ? 4 : 0,
                      Math.round(
                        (Math.max(0, pt.netSalesCents) / maxChartAbs) * 100,
                      ),
                    );
                    const profitH = Math.max(
                      pt.grossProfitCents !== 0 ? 4 : 0,
                      Math.round(
                        (Math.abs(pt.grossProfitCents) / maxChartAbs) * 100,
                      ),
                    );
                    return (
                      <div
                        key={pt.date}
                        className="flex min-w-[34px] flex-1 flex-col items-center gap-1"
                        title={`${isoDateToDisplay(pt.date)}\nVenta neta: ${formatCents(pt.netSalesCents)}\nGanancia bruta: ${formatCents(pt.grossProfitCents)}\nMermas: ${formatCents(pt.wasteCents)}`}
                      >
                        <div className="flex h-36 w-full items-end justify-center gap-0.5">
                          <div
                            style={{ height: `${salesH}%` }}
                            className="w-3 rounded-t bg-slate-800 transition-all"
                          />
                          <div
                            style={{ height: `${profitH}%` }}
                            className={`w-3 rounded-t transition-all ${
                              pt.grossProfitCents >= 0
                                ? "bg-emerald-500"
                                : "bg-red-500"
                            }`}
                          />
                        </div>
                        <span className="text-[10px] text-slate-500">
                          {shortLocalDateLabel(pt.date)}
                        </span>
                      </div>
                    );
                  })}
                </div>

                {/* Compact Daily Table */}
                <div className="max-h-48 overflow-y-auto rounded-lg border border-slate-200">
                  <table className="min-w-full divide-y divide-slate-100 text-left text-xs">
                    <thead className="sticky top-0 bg-slate-50 text-[10px] font-semibold uppercase text-slate-500">
                      <tr>
                        <th className="px-3 py-1.5">Fecha</th>
                        <th className="px-3 py-1.5 text-right">Ventas</th>
                        <th className="px-3 py-1.5 text-right">Venta neta</th>
                        <th className="px-3 py-1.5 text-right">Gan. bruta</th>
                        <th className="px-3 py-1.5 text-right">Mermas</th>
                      </tr>
                    </thead>
                    <tbody className="divide-y divide-slate-100">
                      {[...dailySeries].reverse().map((pt) => (
                        <tr key={pt.date}>
                          <td className="px-3 py-1.5 text-slate-700">
                            {isoDateToDisplay(pt.date)}
                          </td>
                          <td className="px-3 py-1.5 text-right text-slate-600">
                            {pt.salesCount}
                          </td>
                          <td className="px-3 py-1.5 text-right font-medium text-slate-900">
                            {formatCents(pt.netSalesCents)}
                          </td>
                          <td
                            className={`px-3 py-1.5 text-right font-semibold ${
                              pt.grossProfitCents >= 0
                                ? "text-emerald-700"
                                : "text-red-700"
                            }`}
                          >
                            {formatCents(pt.grossProfitCents)}
                          </td>
                          <td className="px-3 py-1.5 text-right text-red-700">
                            {pt.wasteCents > 0
                              ? `-${formatCents(pt.wasteCents)}`
                              : "—"}
                          </td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              </div>
            )}
          </div>
        </div>

        {/* Bottom Analytical Tabs */}
        <div className="overflow-hidden rounded-xl border border-slate-200 bg-white">
          <div className="flex flex-wrap items-center justify-between gap-3 border-b border-slate-200 bg-slate-50 px-4 py-2.5">
            <div className="inline-flex rounded-lg border border-slate-200 bg-white p-0.5 text-xs font-semibold">
              <button
                type="button"
                onClick={() => setBottomTab("products")}
                className={`rounded-md px-3 py-1 transition ${
                  bottomTab === "products"
                    ? "bg-slate-900 text-white"
                    : "text-slate-600 hover:text-slate-900"
                }`}
              >
                Rentabilidad por producto (
                {overview?.productProfitability.length ?? 0})
              </button>
              <button
                type="button"
                onClick={() => setBottomTab("waste")}
                className={`rounded-md px-3 py-1 transition ${
                  bottomTab === "waste"
                    ? "bg-slate-900 text-white"
                    : "text-slate-600 hover:text-slate-900"
                }`}
              >
                Mermas por producto ({overview?.wasteByProduct.length ?? 0})
              </button>
              <button
                type="button"
                onClick={() => setBottomTab("suppliers")}
                className={`rounded-md px-3 py-1 transition ${
                  bottomTab === "suppliers"
                    ? "bg-slate-900 text-white"
                    : "text-slate-600 hover:text-slate-900"
                }`}
              >
                Compras por proveedor (
                {overview?.purchasesBySupplier.length ?? 0})
              </button>
            </div>

            {bottomTab === "products" && (
              <div className="flex flex-wrap items-center gap-2">
                <div className="relative">
                  <MagnifyingGlassIcon className="pointer-events-none absolute top-2 left-2.5 h-3.5 w-3.5 text-slate-400" />
                  <input
                    type="text"
                    value={prodQuery}
                    onChange={(e) => setProdQuery(e.target.value)}
                    placeholder="Filtrar producto..."
                    className="rounded-lg border border-slate-300 bg-white py-1.5 pr-2.5 pl-8 text-xs text-slate-900 focus:border-slate-900 focus:outline-none"
                  />
                </div>
                <select
                  value={prodSort}
                  onChange={(e) =>
                    setProdSort(e.target.value as ProductSortMode)
                  }
                  className="rounded-lg border border-slate-300 bg-white px-2.5 py-1.5 text-xs font-medium text-slate-700 focus:border-slate-900 focus:outline-none"
                >
                  <option value="REVENUE">Mayor facturación</option>
                  <option value="PROFIT">Mayor ganancia</option>
                  <option value="LOWEST_MARGIN">Menor margen</option>
                </select>
              </div>
            )}
          </div>

          <div className="overflow-x-auto">
            {bottomTab === "products" ? (
              <table className="min-w-full divide-y divide-slate-200 text-left text-xs">
                <thead className="bg-slate-50/70 text-[11px] font-semibold text-slate-600">
                  <tr>
                    <th className="px-4 py-2.5">Producto</th>
                    <th className="px-4 py-2.5 text-right">Cant. vendida</th>
                    <th className="px-4 py-2.5 text-right">Facturación</th>
                    <th className="px-4 py-2.5 text-right">Costo real</th>
                    <th className="px-4 py-2.5 text-right">Ganancia</th>
                    <th className="px-4 py-2.5 text-right">Margen</th>
                  </tr>
                </thead>
                <tbody className="divide-y divide-slate-100">
                  {filteredProducts.length === 0 ? (
                    <tr>
                      <td
                        colSpan={6}
                        className="px-4 py-8 text-center text-slate-500"
                      >
                        Sin ventas de productos en este período.
                      </td>
                    </tr>
                  ) : (
                    filteredProducts.map((p) => (
                      <tr key={p.productId} className="hover:bg-slate-50/70">
                        <td className="px-4 py-2.5">
                          {onGoToProduct ? (
                            <button
                              type="button"
                              onClick={() => onGoToProduct(p.productId)}
                              className="font-semibold text-slate-900 hover:text-sky-700 hover:underline"
                            >
                              {p.productName}
                            </button>
                          ) : (
                            <span className="font-semibold text-slate-900">
                              {p.productName}
                            </span>
                          )}
                          {p.productBrand && (
                            <span className="ml-1.5 text-[11px] text-slate-500">
                              · {p.productBrand}
                            </span>
                          )}
                        </td>
                        <td className="whitespace-nowrap px-4 py-2.5 text-right text-slate-700">
                          {formatQty(
                            p.quantitySold,
                            p.unitScale,
                            p.unitSymbol,
                          )}
                        </td>
                        <td className="whitespace-nowrap px-4 py-2.5 text-right font-medium text-slate-900">
                          {formatCents(p.revenueCents)}
                        </td>
                        <td className="whitespace-nowrap px-4 py-2.5 text-right text-slate-600">
                          {formatCents(p.cogsCents)}
                        </td>
                        <td
                          className={`whitespace-nowrap px-4 py-2.5 text-right font-semibold ${
                            p.profitCents >= 0
                              ? "text-emerald-700"
                              : "text-red-700"
                          }`}
                        >
                          {formatCents(p.profitCents)}
                        </td>
                        <td className="whitespace-nowrap px-4 py-2.5 text-right">
                          {p.marginPct !== null ? (
                            <span
                              className={`rounded-full px-2 py-0.5 text-[10px] font-semibold ${
                                p.marginPct < 0
                                  ? "bg-red-100 text-red-800"
                                  : p.marginPct < 10
                                    ? "bg-amber-100 text-amber-900"
                                    : "bg-emerald-100 text-emerald-800"
                              }`}
                            >
                              {formatMarginPct(p.marginPct)}
                            </span>
                          ) : (
                            <span className="text-slate-400">—</span>
                          )}
                        </td>
                      </tr>
                    ))
                  )}
                </tbody>
              </table>
            ) : bottomTab === "waste" ? (
              <table className="min-w-full divide-y divide-slate-200 text-left text-xs">
                <thead className="bg-slate-50/70 text-[11px] font-semibold text-slate-600">
                  <tr>
                    <th className="px-4 py-2.5">Producto</th>
                    <th className="px-4 py-2.5 text-right">Vencidos</th>
                    <th className="px-4 py-2.5 text-right">Rotura / Daño</th>
                    <th className="px-4 py-2.5 text-right">Pérdida total</th>
                  </tr>
                </thead>
                <tbody className="divide-y divide-slate-100">
                  {(overview?.wasteByProduct ?? []).length === 0 ? (
                    <tr>
                      <td
                        colSpan={4}
                        className="px-4 py-8 text-center text-slate-500"
                      >
                        Sin mermas registradas en este período.
                      </td>
                    </tr>
                  ) : (
                    (overview?.wasteByProduct ?? []).map((w) => (
                      <tr key={w.productId} className="hover:bg-slate-50/70">
                        <td className="px-4 py-2.5 font-semibold text-slate-900">
                          {w.productName}
                        </td>
                        <td className="whitespace-nowrap px-4 py-2.5 text-right text-slate-700">
                          {w.expiredQty > 0
                            ? `${formatQty(w.expiredQty, w.unitScale, w.unitSymbol)} · -${formatCents(w.expiredCostCents)}`
                            : "—"}
                        </td>
                        <td className="whitespace-nowrap px-4 py-2.5 text-right text-slate-700">
                          {w.damagedQty > 0
                            ? `${formatQty(w.damagedQty, w.unitScale, w.unitSymbol)} · -${formatCents(w.damagedCostCents)}`
                            : "—"}
                        </td>
                        <td className="whitespace-nowrap px-4 py-2.5 text-right font-semibold text-red-700">
                          -{formatCents(w.totalWasteCostCents)}
                        </td>
                      </tr>
                    ))
                  )}
                </tbody>
              </table>
            ) : (
              <table className="min-w-full divide-y divide-slate-200 text-left text-xs">
                <thead className="bg-slate-50/70 text-[11px] font-semibold text-slate-600">
                  <tr>
                    <th className="px-4 py-2.5">Proveedor</th>
                    <th className="px-4 py-2.5 text-right">Comprobantes</th>
                    <th className="px-4 py-2.5 text-right">Total invertido</th>
                    <th className="px-4 py-2.5 text-right">% del período</th>
                  </tr>
                </thead>
                <tbody className="divide-y divide-slate-100">
                  {(overview?.purchasesBySupplier ?? []).length === 0 ? (
                    <tr>
                      <td
                        colSpan={4}
                        className="px-4 py-8 text-center text-slate-500"
                      >
                        Sin compras registradas en este período.
                      </td>
                    </tr>
                  ) : (
                    (overview?.purchasesBySupplier ?? []).map((sup) => {
                      const pct =
                        pnl && pnl.purchasesTotalCents > 0
                          ? (sup.totalCents / pnl.purchasesTotalCents) * 100
                          : 0;
                      return (
                        <tr
                          key={sup.supplierId}
                          className="hover:bg-slate-50/70"
                        >
                          <td className="px-4 py-2.5 font-semibold text-slate-900">
                            {sup.supplierName}
                          </td>
                          <td className="whitespace-nowrap px-4 py-2.5 text-right text-slate-700">
                            {sup.purchasesCount}
                          </td>
                          <td className="whitespace-nowrap px-4 py-2.5 text-right font-semibold text-slate-900">
                            {formatCents(sup.totalCents)}
                          </td>
                          <td className="whitespace-nowrap px-4 py-2.5 text-right text-slate-600">
                            {pct.toFixed(1).replace(".", ",")}%
                          </td>
                        </tr>
                      );
                    })
                  )}
                </tbody>
              </table>
            )}
          </div>
        </div>
      </div>
    </div>
  );
}
