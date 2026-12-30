import { Fragment, useCallback, useEffect, useRef, useState } from "react";
import {
  ArrowsRightLeftIcon,
  ChevronDownIcon,
  ChevronRightIcon,
  ClockIcon,
  DocumentTextIcon,
  LockClosedIcon,
  MagnifyingGlassIcon,
  PhotoIcon,
  PlusIcon,
  TrashIcon,
} from "@heroicons/react/24/outline";
import { formatExpiryRelative, formatQty } from "../../../api/tauri";
import { useAdmin } from "../../../shared/context/AdminContext";
import { useBarcodeScanner } from "../../../shared/hooks/useBarcodeScanner";
import {
  formatBackendError,
  toLocalAssetUrl,
} from "../../purchases/api/purchasesApi";
import {
  formatMoneyCents,
  isoDateToDisplay,
} from "../../purchases/utils/expiryDate";
import { formatStockWithBoxEquivalent } from "../../products/utils/priceInput";
import {
  inventoryApi,
  type InventoryBatchDto,
  type InventoryStockFilterKey,
  type InventoryStockItemDto,
  type InventoryStockListResultDto,
  type InventoryStockSortKey,
} from "../api/inventoryApi";
import {
  baseUnitsToQtyInput,
  formatUtcToLocalDateTime,
  qtyInputToBaseUnits,
} from "../utils/inventoryFormat";
import {
  BatchActionModal,
  type BatchActionMode,
} from "./BatchActionModal";
import { ManualBatchModal } from "./ManualBatchModal";

interface InventoryStockTabProps {
  activeFilter: InventoryStockFilterKey;
  onFilterChange: (filter: InventoryStockFilterKey) => void;
  onMutated: (message?: string) => Promise<void> | void;
  onViewMovements: (product: InventoryStockItemDto) => void;
  onGoToProduct?: (productId: string) => void;
}

const FILTER_OPTIONS: Array<{ value: InventoryStockFilterKey; label: string }> =
  [
    { value: "ALL", label: "Todos" },
    { value: "WITH_STOCK", label: "Con stock" },
    { value: "LOW_STOCK", label: "Stock bajo" },
    { value: "OUT_OF_STOCK", label: "Sin stock" },
    { value: "EXPIRED", label: "Vencidos" },
    { value: "EXPIRING_SOON", label: "Por vencer" },
  ];

function MinStockCell({
  item,
  onSaved,
  onError,
}: {
  item: InventoryStockItemDto;
  onSaved: () => Promise<void>;
  onError: (msg: string) => void;
}) {
  const [editing, setEditing] = useState(false);
  const [draft, setDraft] = useState("");
  const [saving, setSaving] = useState(false);

  async function commit() {
    const parsed = qtyInputToBaseUnits(draft, item.unitScale);
    if (parsed === null || parsed < 0) {
      onError("Ingresá un stock mínimo válido (0 o mayor).");
      return;
    }
    if (parsed === item.minStock) {
      setEditing(false);
      return;
    }
    setSaving(true);
    try {
      await inventoryApi.inventorySetMinStock({
        productId: item.productId,
        minStock: parsed,
      });
      setEditing(false);
      await onSaved();
    } catch (err) {
      onError(formatBackendError(err));
    } finally {
      setSaving(false);
    }
  }

  if (editing) {
    return (
      <div className="inline-flex items-center justify-end gap-1">
        <input
          type="number"
          min="0"
          step={item.unitScale > 1 ? "0.01" : "1"}
          autoFocus
          disabled={saving}
          value={draft}
          onChange={(e) => setDraft(e.target.value)}
          onBlur={() => void commit()}
          onKeyDown={(e) => {
            if (e.key === "Enter") {
              e.preventDefault();
              void commit();
            } else if (e.key === "Escape") {
              setEditing(false);
            }
          }}
          className="w-20 rounded border border-slate-400 bg-white px-2 py-0.5 text-right text-xs font-semibold text-slate-900 focus:border-slate-900 focus:outline-none"
        />
      </div>
    );
  }

  return (
    <button
      type="button"
      onClick={() => {
        setDraft(baseUnitsToQtyInput(item.minStock, item.unitScale));
        setEditing(true);
      }}
      title="Clic para editar stock mínimo"
      className="rounded px-1.5 py-0.5 text-right text-xs text-slate-700 hover:bg-slate-200/70"
    >
      {item.minStock > 0
        ? formatQty(item.minStock, item.unitScale, item.unitSymbol)
        : "Sin mín."}
    </button>
  );
}

export function InventoryStockTab({
  activeFilter,
  onFilterChange,
  onMutated,
  onViewMovements,
  onGoToProduct,
}: InventoryStockTabProps) {
  const searchRef = useRef<HTMLInputElement>(null);
  const { status: adminStatus, openAdminModal } = useAdmin();

  const [query, setQuery] = useState("");
  const [sort, setSort] = useState<InventoryStockSortKey>("NAME_ASC");
  const [page, setPage] = useState(1);

  const [result, setResult] = useState<InventoryStockListResultDto | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  const [expandedIds, setExpandedIds] = useState<Record<string, boolean>>({});
  const [batchModal, setBatchModal] = useState<{
    product: InventoryStockItemDto;
    batch: InventoryBatchDto;
    mode: BatchActionMode;
  } | null>(null);
  const [manualBatchProduct, setManualBatchProduct] =
    useState<InventoryStockItemDto | null>(null);

  const loadList = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const res = await inventoryApi.inventoryStockList({
        query: query.trim() || null,
        filter: activeFilter,
        sort,
        page,
        pageSize: 50,
      });
      setResult(res);
    } catch (err) {
      setError(formatBackendError(err));
    } finally {
      setLoading(false);
    }
  }, [query, activeFilter, sort, page, adminStatus.unlocked]);

  useEffect(() => {
    const timer = window.setTimeout(() => {
      void loadList();
    }, 120);
    return () => window.clearTimeout(timer);
  }, [loadList]);

  useEffect(() => {
    setPage(1);
  }, [activeFilter]);

  useBarcodeScanner({
    enabled: batchModal === null && manualBatchProduct === null,
    targetInputRef: searchRef,
    onScan: ({ barcode }) => {
      setQuery(barcode);
      setPage(1);
    },
  });

  // Auto-expand when query narrows down to a single product
  useEffect(() => {
    if (query.trim() && result?.items.length === 1) {
      const only = result.items[0];
      setExpandedIds((prev) => ({ ...prev, [only.productId]: true }));
    }
  }, [query, result]);

  function toggleExpanded(productId: string) {
    setExpandedIds((prev) => ({ ...prev, [productId]: !prev[productId] }));
  }

  async function handleAfterMutation(message?: string) {
    await loadList();
    await onMutated(message);
  }

  const items = result?.items ?? [];
  const totalCount = result?.totalCount ?? 0;
  const pageSize = result?.pageSize ?? 50;
  const totalPages = Math.max(1, Math.ceil(totalCount / pageSize));

  return (
    <div className="space-y-4">
      <div className="flex flex-col gap-3 rounded-xl border border-slate-200 bg-white p-4">
        <div className="flex flex-wrap items-center gap-3">
          <div className="relative min-w-[240px] flex-1">
            <MagnifyingGlassIcon className="pointer-events-none absolute top-2.5 left-3 h-4 w-4 text-slate-400" />
            <input
              ref={searchRef}
              type="text"
              value={query}
              onChange={(e) => {
                setQuery(e.target.value);
                setPage(1);
              }}
              placeholder="Buscar por nombre, marca o escanear código de barras..."
              className="w-full rounded-lg border border-slate-300 bg-white py-2 pr-3 pl-9 text-sm text-slate-900 focus:border-slate-900 focus:outline-none"
            />
          </div>

          <select
            value={sort}
            onChange={(e) => {
              setSort(e.target.value as InventoryStockSortKey);
              setPage(1);
            }}
            className="rounded-lg border border-slate-300 bg-white px-3 py-2 text-xs font-medium text-slate-700 focus:border-slate-900 focus:outline-none"
          >
            <option value="NAME_ASC">Nombre (A–Z)</option>
            <option value="NAME_DESC">Nombre (Z–A)</option>
            <option value="STOCK_ASC">Stock (menor a mayor)</option>
            <option value="STOCK_DESC">Stock (mayor a menor)</option>
            <option value="EXPIRY_ASC">Vencimiento más próximo</option>
          </select>
        </div>

        <div className="flex flex-wrap items-center gap-1.5">
          {FILTER_OPTIONS.map((opt) => (
            <button
              key={opt.value}
              type="button"
              onClick={() => onFilterChange(opt.value)}
              className={`rounded-full border px-3 py-1 text-xs font-semibold transition ${
                activeFilter === opt.value
                  ? "border-slate-900 bg-slate-900 text-white"
                  : "border-slate-200 bg-slate-50 text-slate-700 hover:bg-slate-100"
              }`}
            >
              {opt.label}
            </button>
          ))}
        </div>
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
                <th className="w-8 px-3 py-3" />
                <th className="px-3 py-3">Producto</th>
                <th className="px-3 py-3 text-right">Stock actual</th>
                <th className="px-3 py-3 text-right">Mínimo</th>
                <th className="px-3 py-3">Estado</th>
                <th className="px-3 py-3">Próx. vencimiento</th>
                {adminStatus.unlocked && (
                  <th className="px-3 py-3 text-right">Valorización</th>
                )}
                <th className="px-3 py-3 text-right">Acciones</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-slate-100">
              {loading ? (
                <tr>
                  <td
                    colSpan={adminStatus.unlocked ? 8 : 7}
                    className="px-4 py-10 text-center text-slate-500"
                  >
                    Cargando inventario...
                  </td>
                </tr>
              ) : items.length === 0 ? (
                <tr>
                  <td
                    colSpan={adminStatus.unlocked ? 8 : 7}
                    className="px-4 py-10 text-center text-slate-500"
                  >
                    No hay productos que coincidan con el filtro actual.
                  </td>
                </tr>
              ) : (
                items.map((item) => {
                  const isExpanded = Boolean(expandedIds[item.productId]);
                  const imgUrl = toLocalAssetUrl(item.imagePreviewPath);
                  const stockDisplay = formatStockWithBoxEquivalent(
                    item.stockQuantity,
                    item.unitScale,
                    item.unitSymbol,
                    item.presentations,
                  );

                  return (
                    <Fragment key={item.productId}>
                      <tr className="hover:bg-slate-50/70">
                        <td className="px-3 py-2.5">
                          <button
                            type="button"
                            onClick={() => toggleExpanded(item.productId)}
                            aria-label={`Ver lotes de ${item.name}`}
                            className="rounded p-1 text-slate-500 hover:bg-slate-200 hover:text-slate-900"
                          >
                            {isExpanded ? (
                              <ChevronDownIcon className="h-4 w-4" />
                            ) : (
                              <ChevronRightIcon className="h-4 w-4" />
                            )}
                          </button>
                        </td>

                        <td className="px-3 py-2.5">
                          <div className="flex items-center gap-2.5">
                            <div className="flex h-9 w-9 shrink-0 items-center justify-center overflow-hidden rounded-lg border border-slate-200 bg-slate-50">
                              {imgUrl ? (
                                <img
                                  src={imgUrl}
                                  alt={item.name}
                                  className="h-full w-full object-contain"
                                />
                              ) : (
                                <PhotoIcon className="h-4 w-4 text-slate-400" />
                              )}
                            </div>
                            <div className="min-w-0">
                              <p className="truncate font-semibold text-slate-900">
                                {item.name}
                              </p>
                              <p className="truncate text-[11px] text-slate-500">
                                {item.brand ? `${item.brand} · ` : ""}
                                {item.barcode ? (
                                  <span className="font-mono">
                                    {item.barcode}
                                  </span>
                                ) : (
                                  "Sin código"
                                )}
                              </p>
                            </div>
                          </div>
                        </td>

                        <td className="whitespace-nowrap px-3 py-2.5 text-right">
                          <div className="font-semibold text-slate-900">
                            {stockDisplay.main}
                          </div>
                          {stockDisplay.boxNote && (
                            <div className="text-[10px] text-slate-500">
                              {stockDisplay.boxNote}
                            </div>
                          )}
                        </td>

                        <td className="whitespace-nowrap px-3 py-2.5 text-right">
                          <MinStockCell
                            item={item}
                            onSaved={() =>
                              handleAfterMutation(
                                `Stock mínimo actualizado para "${item.name}".`,
                              )
                            }
                            onError={(msg) => setError(msg)}
                          />
                        </td>

                        <td className="px-3 py-2.5">
                          <div className="flex flex-wrap gap-1">
                            {item.isOutOfStock && (
                              <span className="rounded-full bg-slate-200 px-2 py-0.5 text-[10px] font-semibold text-slate-700">
                                Sin stock
                              </span>
                            )}
                            {item.isLowStock && !item.isOutOfStock && (
                              <span className="rounded-full bg-amber-100 px-2 py-0.5 text-[10px] font-semibold text-amber-900">
                                Stock bajo
                              </span>
                            )}
                            {item.hasExpiredBatch && (
                              <span className="rounded-full bg-red-100 px-2 py-0.5 text-[10px] font-semibold text-red-800">
                                Vencido
                              </span>
                            )}
                            {item.hasExpiringSoonBatch &&
                              !item.hasExpiredBatch && (
                                <span className="rounded-full bg-amber-100 px-2 py-0.5 text-[10px] font-semibold text-amber-800">
                                  Por vencer
                                </span>
                              )}
                            {!item.isOutOfStock &&
                              !item.isLowStock &&
                              !item.hasExpiredBatch &&
                              !item.hasExpiringSoonBatch && (
                                <span className="rounded-full bg-emerald-100 px-2 py-0.5 text-[10px] font-semibold text-emerald-800">
                                  OK
                                </span>
                              )}
                          </div>
                        </td>

                        <td className="whitespace-nowrap px-3 py-2.5 text-slate-700">
                          {item.nearestExpiryDate ? (
                            isoDateToDisplay(item.nearestExpiryDate)
                          ) : item.isPerishable ? (
                            <span className="text-slate-400">—</span>
                          ) : (
                            <span className="text-slate-400">
                              No perecedero
                            </span>
                          )}
                        </td>

                        {adminStatus.unlocked && (
                          <td className="whitespace-nowrap px-3 py-2.5 text-right font-semibold text-slate-900">
                            {item.valuationCents !== undefined
                              ? formatMoneyCents(item.valuationCents)
                              : "—"}
                          </td>
                        )}

                        <td className="whitespace-nowrap px-3 py-2.5 text-right">
                          <div className="inline-flex items-center gap-1">
                            <button
                              type="button"
                              onClick={() => toggleExpanded(item.productId)}
                              className="rounded-md border border-slate-200 bg-white px-2 py-1 text-[11px] font-semibold text-slate-700 hover:bg-slate-100"
                            >
                              Lotes ({item.activeBatchesCount})
                            </button>
                            <button
                              type="button"
                              onClick={() => {
                                if (!adminStatus.unlocked) {
                                  openAdminModal("auto");
                                  return;
                                }
                                setManualBatchProduct(item);
                              }}
                              title={
                                adminStatus.unlocked
                                  ? "Agregar lote manual"
                                  : "Requiere modo administrador"
                              }
                              className="inline-flex items-center gap-1 rounded-md border border-slate-200 bg-white px-2 py-1 text-[11px] font-medium text-slate-700 hover:bg-slate-100"
                            >
                              {adminStatus.unlocked ? (
                                <PlusIcon className="h-3.5 w-3.5" />
                              ) : (
                                <LockClosedIcon className="h-3 w-3 text-slate-400" />
                              )}
                              <span>Lote</span>
                            </button>
                            <button
                              type="button"
                              onClick={() => onViewMovements(item)}
                              title="Ver movimientos de este producto"
                              className="rounded-md border border-slate-200 bg-white p-1 text-slate-600 hover:bg-slate-100 hover:text-slate-900"
                            >
                              <ClockIcon className="h-3.5 w-3.5" />
                            </button>
                            {onGoToProduct && (
                              <button
                                type="button"
                                onClick={() => onGoToProduct(item.productId)}
                                title="Abrir ficha del producto"
                                className="rounded-md border border-slate-200 bg-white p-1 text-slate-600 hover:bg-slate-100 hover:text-slate-900"
                              >
                                <DocumentTextIcon className="h-3.5 w-3.5" />
                              </button>
                            )}
                          </div>
                        </td>
                      </tr>

                      {isExpanded && (
                        <tr className="bg-slate-50/90">
                          <td
                            colSpan={adminStatus.unlocked ? 8 : 7}
                            className="px-6 py-3"
                          >
                            {item.batches.length === 0 ? (
                              <div className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-dashed border-slate-300 bg-white px-4 py-3 text-xs text-slate-500">
                                <span>
                                  Este producto no tiene lotes con stock
                                  disponible.
                                </span>
                                <button
                                  type="button"
                                  onClick={() => {
                                    if (!adminStatus.unlocked) {
                                      openAdminModal("auto");
                                      return;
                                    }
                                    setManualBatchProduct(item);
                                  }}
                                  className="inline-flex items-center gap-1 rounded-md border border-slate-300 bg-white px-2.5 py-1 text-[11px] font-semibold text-slate-800 hover:bg-slate-100"
                                >
                                  {adminStatus.unlocked ? (
                                    <PlusIcon className="h-3.5 w-3.5" />
                                  ) : (
                                    <LockClosedIcon className="h-3 w-3 text-slate-400" />
                                  )}
                                  <span>Agregar lote manual</span>
                                </button>
                              </div>
                            ) : (
                              <div className="overflow-hidden rounded-lg border border-slate-200 bg-white">
                                <table className="min-w-full divide-y divide-slate-100 text-left text-xs">
                                  <thead className="bg-slate-50 text-[10px] font-semibold uppercase tracking-wide text-slate-500">
                                    <tr>
                                      <th className="px-3 py-2">
                                        Vencimiento (orden FEFO)
                                      </th>
                                      <th className="px-3 py-2">Origen</th>
                                      <th className="px-3 py-2">Ingresado</th>
                                      <th className="px-3 py-2 text-right">
                                        Cantidad
                                      </th>
                                      {adminStatus.unlocked && (
                                        <>
                                          <th className="px-3 py-2 text-right">
                                            Costo/{item.unitSymbol}
                                          </th>
                                          <th className="px-3 py-2 text-right">
                                            Valorización
                                          </th>
                                        </>
                                      )}
                                      <th className="px-3 py-2 text-right">
                                        Acciones de lote
                                      </th>
                                    </tr>
                                  </thead>
                                  <tbody className="divide-y divide-slate-100">
                                    {item.batches.map((b) => (
                                      <tr key={b.id}>
                                        <td className="px-3 py-2">
                                          {b.expiryDate &&
                                          b.daysUntilExpiry !== null ? (
                                            <div className="flex flex-wrap items-center gap-1.5">
                                              <span className="font-medium text-slate-900">
                                                {isoDateToDisplay(b.expiryDate)}
                                              </span>
                                              <span
                                                className={`rounded-full px-2 py-0.5 text-[10px] font-semibold ${
                                                  b.isExpired
                                                    ? "bg-red-100 text-red-800"
                                                    : b.isExpiringSoon
                                                      ? "bg-amber-100 text-amber-900"
                                                      : "bg-slate-100 text-slate-600"
                                                }`}
                                              >
                                                {formatExpiryRelative(
                                                  b.expiryDate,
                                                  b.daysUntilExpiry,
                                                )}
                                              </span>
                                            </div>
                                          ) : (
                                            <span className="text-slate-500">
                                              No perecedero
                                            </span>
                                          )}
                                        </td>
                                        <td className="px-3 py-2">
                                          <span
                                            className={`rounded px-1.5 py-0.5 text-[10px] font-semibold ${
                                              b.sourceKind === "PURCHASE"
                                                ? "bg-emerald-50 text-emerald-800"
                                                : "bg-slate-100 text-slate-700"
                                            }`}
                                          >
                                            {b.sourceKind === "PURCHASE"
                                              ? "Compra"
                                              : "Manual"}
                                          </span>
                                        </td>
                                        <td className="whitespace-nowrap px-3 py-2 text-slate-500">
                                          {formatUtcToLocalDateTime(
                                            b.receivedAt,
                                          )}
                                        </td>
                                        <td className="whitespace-nowrap px-3 py-2 text-right font-semibold text-slate-900">
                                          {formatQty(
                                            b.quantity,
                                            item.unitScale,
                                            item.unitSymbol,
                                          )}
                                        </td>
                                        {adminStatus.unlocked && (
                                          <>
                                            <td className="whitespace-nowrap px-3 py-2 text-right text-slate-700">
                                              {b.unitCostCents !== undefined
                                                ? formatMoneyCents(
                                                    b.unitCostCents,
                                                  )
                                                : "—"}
                                            </td>
                                            <td className="whitespace-nowrap px-3 py-2 text-right font-semibold text-slate-900">
                                              {b.valuationCents !== undefined
                                                ? formatMoneyCents(
                                                    b.valuationCents,
                                                  )
                                                : "—"}
                                            </td>
                                          </>
                                        )}
                                        <td className="whitespace-nowrap px-3 py-2 text-right">
                                          <div className="inline-flex items-center gap-1.5">
                                            <button
                                              type="button"
                                              onClick={() =>
                                                setBatchModal({
                                                  product: item,
                                                  batch: b,
                                                  mode: "waste",
                                                })
                                              }
                                              className="inline-flex items-center gap-1 rounded border border-red-200 bg-white px-2 py-1 text-[11px] font-medium text-red-700 hover:bg-red-50"
                                            >
                                              <TrashIcon className="h-3.5 w-3.5" />
                                              Merma / Baja
                                            </button>
                                            <button
                                              type="button"
                                              onClick={() =>
                                                setBatchModal({
                                                  product: item,
                                                  batch: b,
                                                  mode: "adjust",
                                                })
                                              }
                                              className="inline-flex items-center gap-1 rounded border border-slate-300 bg-white px-2 py-1 text-[11px] font-medium text-slate-700 hover:bg-slate-100"
                                            >
                                              {!adminStatus.unlocked ? (
                                                <LockClosedIcon className="h-3 w-3 text-slate-400" />
                                              ) : (
                                                <ArrowsRightLeftIcon className="h-3.5 w-3.5" />
                                              )}
                                              Ajustar
                                            </button>
                                          </div>
                                        </td>
                                      </tr>
                                    ))}
                                  </tbody>
                                </table>
                              </div>
                            )}
                          </td>
                        </tr>
                      )}
                    </Fragment>
                  );
                })
              )}
            </tbody>
          </table>
        </div>

        {totalCount > 0 && (
          <div className="flex flex-wrap items-center justify-between gap-2 border-t border-slate-200 bg-slate-50 px-4 py-2.5 text-xs text-slate-600">
            <span>
              Mostrando {items.length} de {totalCount} productos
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

      <BatchActionModal
        open={batchModal !== null}
        initialMode={batchModal?.mode ?? "waste"}
        product={batchModal?.product ?? null}
        batch={batchModal?.batch ?? null}
        onClose={() => setBatchModal(null)}
        onSaved={handleAfterMutation}
      />

      <ManualBatchModal
        open={manualBatchProduct !== null}
        product={manualBatchProduct}
        onClose={() => setManualBatchProduct(null)}
        onSaved={handleAfterMutation}
      />
    </div>
  );
}
