import { useCallback, useEffect, useState } from "react";
import {
  ArchiveBoxIcon,
  CheckCircleIcon,
  ClipboardDocumentCheckIcon,
  ClockIcon,
  LockClosedIcon,
} from "@heroicons/react/24/outline";
import { useAdmin } from "../../../shared/context/AdminContext";
import { formatMoneyCents } from "../../purchases/utils/expiryDate";
import {
  inventoryApi,
  type InventoryStockFilterKey,
  type InventoryStockItemDto,
  type InventorySummaryDto,
} from "../api/inventoryApi";
import { InventoryCountsTab } from "../components/InventoryCountsTab";
import { InventoryMovementsTab } from "../components/InventoryMovementsTab";
import { InventoryStockTab } from "../components/InventoryStockTab";

interface InventorySectionPageProps {
  onGoToProduct?: (productId: string) => void;
}

type InventoryTab = "stock" | "movements" | "counts";

export function InventorySectionPage({
  onGoToProduct,
}: InventorySectionPageProps) {
  const { status: adminStatus, openAdminModal } = useAdmin();

  const [activeTab, setActiveTab] = useState<InventoryTab>("stock");
  const [stockFilter, setStockFilter] =
    useState<InventoryStockFilterKey>("ALL");
  const [movementProductFilter, setMovementProductFilter] = useState<{
    id: string;
    name: string;
  } | null>(null);
  const [summary, setSummary] = useState<InventorySummaryDto | null>(null);
  const [toast, setToast] = useState<string | null>(null);

  const refreshSummary = useCallback(async () => {
    try {
      const next = await inventoryApi.inventorySummary();
      setSummary(next);
    } catch {
      // keep previous summary silently
    }
  }, [adminStatus.unlocked]);

  useEffect(() => {
    void refreshSummary();
  }, [refreshSummary]);

  useEffect(() => {
    if (!toast) return;
    const t = window.setTimeout(() => setToast(null), 4000);
    return () => window.clearTimeout(t);
  }, [toast]);

  async function handleMutated(message?: string) {
    if (message) setToast(message);
    await refreshSummary();
  }

  function jumpToStockFilter(filter: InventoryStockFilterKey) {
    setStockFilter(filter);
    setActiveTab("stock");
  }

  function handleViewProductMovements(item: InventoryStockItemDto) {
    setMovementProductFilter({ id: item.productId, name: item.name });
    setActiveTab("movements");
  }

  return (
    <div className="flex h-full flex-col overflow-y-auto p-6">
      <div className="mx-auto w-full max-w-6xl space-y-5">
        <div className="flex flex-wrap items-center justify-between gap-3 border-b border-slate-200 pb-3">
          <div>
            <h1 className="text-xl font-bold text-slate-900">Inventario</h1>
            <p className="text-xs text-slate-500">
              Stock por lote (FEFO), mermas, ajustes manuales, movimientos y
              conteo físico
            </p>
          </div>

          <div className="inline-flex rounded-xl border border-slate-200 bg-slate-100 p-1">
            <button
              type="button"
              onClick={() => setActiveTab("stock")}
              className={`inline-flex items-center gap-1.5 rounded-lg px-3.5 py-1.5 text-xs font-semibold transition ${
                activeTab === "stock"
                  ? "bg-white text-slate-900 shadow-xs"
                  : "text-slate-600 hover:text-slate-900"
              }`}
            >
              <ArchiveBoxIcon className="h-4 w-4" />
              Stock y lotes
            </button>
            <button
              type="button"
              onClick={() => setActiveTab("movements")}
              className={`inline-flex items-center gap-1.5 rounded-lg px-3.5 py-1.5 text-xs font-semibold transition ${
                activeTab === "movements"
                  ? "bg-white text-slate-900 shadow-xs"
                  : "text-slate-600 hover:text-slate-900"
              }`}
            >
              <ClockIcon className="h-4 w-4" />
              Movimientos
            </button>
            <button
              type="button"
              onClick={() => setActiveTab("counts")}
              className={`inline-flex items-center gap-1.5 rounded-lg px-3.5 py-1.5 text-xs font-semibold transition ${
                activeTab === "counts"
                  ? "bg-white text-slate-900 shadow-xs"
                  : "text-slate-600 hover:text-slate-900"
              }`}
            >
              <ClipboardDocumentCheckIcon className="h-4 w-4" />
              <span>Conteo físico</span>
              {summary?.hasOpenStockCount && (
                <span
                  className="h-2 w-2 rounded-full bg-amber-500"
                  title="Hay un conteo físico en curso"
                />
              )}
            </button>
          </div>
        </div>

        {/* KPI strip */}
        <div className="grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-4">
          <button
            type="button"
            onClick={() => jumpToStockFilter("WITH_STOCK")}
            className="rounded-xl border border-slate-200 bg-white p-4 text-left transition hover:border-slate-300 hover:shadow-xs"
          >
            <p className="text-[11px] font-medium uppercase tracking-wide text-slate-500">
              Productos con stock
            </p>
            <p className="mt-1 text-2xl font-bold text-slate-900">
              {summary ? summary.productsWithStock : "—"}
              <span className="ml-1.5 text-xs font-normal text-slate-500">
                / {summary ? summary.totalProducts : "—"} total
              </span>
            </p>
          </button>

          <div className="rounded-xl border border-slate-200 bg-white p-4">
            <p className="text-[11px] font-medium uppercase tracking-wide text-slate-500">
              Stock bajo / Sin stock
            </p>
            <div className="mt-1.5 flex flex-wrap items-center gap-2">
              <button
                type="button"
                onClick={() => jumpToStockFilter("LOW_STOCK")}
                className="rounded-lg bg-amber-50 px-2.5 py-1 text-sm font-bold text-amber-900 hover:bg-amber-100"
              >
                {summary ? summary.lowStockCount : "—"}{" "}
                <span className="text-xs font-medium">bajo</span>
              </button>
              <button
                type="button"
                onClick={() => jumpToStockFilter("OUT_OF_STOCK")}
                className="rounded-lg bg-slate-100 px-2.5 py-1 text-sm font-bold text-slate-800 hover:bg-slate-200"
              >
                {summary ? summary.outOfStockCount : "—"}{" "}
                <span className="text-xs font-medium">sin stock</span>
              </button>
            </div>
          </div>

          <div className="rounded-xl border border-slate-200 bg-white p-4">
            <p className="text-[11px] font-medium uppercase tracking-wide text-slate-500">
              Vencidos / Por vencer
              {summary ? ` (${summary.expiryAlertDays}d)` : ""}
            </p>
            <div className="mt-1.5 flex flex-wrap items-center gap-2">
              <button
                type="button"
                onClick={() => jumpToStockFilter("EXPIRED")}
                className="rounded-lg bg-red-50 px-2.5 py-1 text-sm font-bold text-red-800 hover:bg-red-100"
              >
                {summary ? summary.expiredBatchesCount : "—"}{" "}
                <span className="text-xs font-medium">vencidos</span>
              </button>
              <button
                type="button"
                onClick={() => jumpToStockFilter("EXPIRING_SOON")}
                className="rounded-lg bg-amber-50 px-2.5 py-1 text-sm font-bold text-amber-900 hover:bg-amber-100"
              >
                {summary ? summary.expiringSoonBatchesCount : "—"}{" "}
                <span className="text-xs font-medium">por vencer</span>
              </button>
            </div>
          </div>

          <div className="rounded-xl border border-slate-200 bg-white p-4">
            <p className="text-[11px] font-medium uppercase tracking-wide text-slate-500">
              Valorización de stock
            </p>
            {adminStatus.unlocked &&
            summary?.totalValuationCents !== undefined ? (
              <p className="mt-1 text-2xl font-bold text-slate-900">
                {formatMoneyCents(summary.totalValuationCents)}
              </p>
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

        {toast && (
          <div className="flex items-center gap-2 rounded-lg border border-emerald-200 bg-emerald-50 px-4 py-2.5 text-xs font-medium text-emerald-900">
            <CheckCircleIcon className="h-4 w-4 shrink-0 text-emerald-600" />
            <span>{toast}</span>
          </div>
        )}

        {activeTab === "stock" ? (
          <InventoryStockTab
            activeFilter={stockFilter}
            onFilterChange={setStockFilter}
            onMutated={handleMutated}
            onViewMovements={handleViewProductMovements}
            onGoToProduct={onGoToProduct}
          />
        ) : activeTab === "movements" ? (
          <InventoryMovementsTab
            productFilter={movementProductFilter}
            onClearProductFilter={() => setMovementProductFilter(null)}
          />
        ) : (
          <InventoryCountsTab onMutated={handleMutated} />
        )}
      </div>
    </div>
  );
}
