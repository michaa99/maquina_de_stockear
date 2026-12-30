import { useCallback, useEffect, useState, useRef } from "react";
import {
  AdjustmentsHorizontalIcon,
  ClockIcon,
  LockClosedIcon,
  MagnifyingGlassIcon,
  PencilSquareIcon,
  PhotoIcon,
} from "@heroicons/react/24/outline";
import { formatCents } from "../../../api/tauri";
import { AlertDialog } from "../../../shared/components/AlertDialog";
import { useAdmin } from "../../../shared/context/AdminContext";
import { useBarcodeScanner } from "../../../shared/hooks/useBarcodeScanner";
import {
  formatBackendError,
  toLocalAssetUrl,
} from "../../purchases/api/purchasesApi";
import {
  productsApi,
  type PriceUpdateResultDto,
  type ProductListResultDto,
  type ProductSortOption,
  type ProductStockFilter,
} from "../api/productsApi";
import { BulkPriceAdjustModal } from "../components/BulkPriceAdjustModal";
import { InlinePriceCell } from "../components/InlinePriceCell";
import { PriceAdjustHistoryModal } from "../components/PriceAdjustHistoryModal";
import { ProductDetailModal } from "../components/ProductDetailModal";
import { formatStockWithBoxEquivalent } from "../utils/priceInput";

interface ProductsPageProps {
  initialProductId?: string | null;
  onInitialProductHandled?: () => void;
}

const FILTER_OPTIONS: Array<{ value: ProductStockFilter; label: string }> = [
  { value: "ALL", label: "Todos" },
  { value: "LOW_STOCK", label: "Stock bajo" },
  { value: "OUT_OF_STOCK", label: "Sin stock" },
  { value: "PERISHABLE", label: "Perecederos" },
  { value: "EXPIRING_SOON", label: "Vencimiento próximo" },
];

export function ProductsPage({
  initialProductId,
  onInitialProductHandled,
}: ProductsPageProps) {
  const searchRef = useRef<HTMLInputElement>(null);
  const { status: adminStatus, openAdminModal, refreshStatus } = useAdmin();

  const [query, setQuery] = useState("");
  const [stockFilter, setStockFilter] = useState<ProductStockFilter>("ALL");
  const [sort, setSort] = useState<ProductSortOption>("NAME_ASC");
  const [page, setPage] = useState(1);

  const [result, setResult] = useState<ProductListResultDto | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  const [selectedIds, setSelectedIds] = useState<string[]>([]);
  const [selectedProductId, setSelectedProductId] = useState<string | null>(
    null,
  );
  const [bulkModalOpen, setBulkModalOpen] = useState(false);
  const [historyModalOpen, setHistoryModalOpen] = useState(false);

  useEffect(() => {
    if (!initialProductId) return;
    setSelectedProductId(initialProductId);
    onInitialProductHandled?.();
  }, [initialProductId, onInitialProductHandled]);

  // If admin locks while sorting by margin, fall back to NAME_ASC cleanly
  useEffect(() => {
    if (
      !adminStatus.unlocked &&
      (sort === "MARGIN_ASC" || sort === "MARGIN_DESC")
    ) {
      setSort("NAME_ASC");
    }
  }, [adminStatus.unlocked, sort]);

  const loadProducts = useCallback(async () => {
    const effectiveSort: ProductSortOption =
      !adminStatus.unlocked &&
      (sort === "MARGIN_ASC" || sort === "MARGIN_DESC")
        ? "NAME_ASC"
        : sort;

    setLoading(true);
    setError(null);
    try {
      const res = await productsApi.productList({
        query: query.trim() || null,
        stockFilter,
        sort: effectiveSort,
        page,
        pageSize: 50,
      });
      setResult(res);
    } catch (err) {
      setError(formatBackendError(err));
    } finally {
      setLoading(false);
    }
  }, [query, stockFilter, sort, page, adminStatus.unlocked]);

  useEffect(() => {
    const timer = window.setTimeout(() => {
      void loadProducts();
    }, 120);
    return () => window.clearTimeout(timer);
  }, [loadProducts]);

  useBarcodeScanner({
    enabled:
      selectedProductId === null && !bulkModalOpen && !historyModalOpen,
    targetInputRef: searchRef,
    onScan: ({ barcode }) => {
      setQuery(barcode);
      setPage(1);
    },
  });

  function handleInlinePriceSaved(updated: PriceUpdateResultDto) {
    if (adminStatus.unlocked) {
      void refreshStatus();
    }
    setResult((prev) => {
      if (!prev) return prev;
      return {
        ...prev,
        items: prev.items.map((item) => {
          if (item.id !== updated.productId) return item;
          let nextBaseSale = item.baseSalePriceCents;
          let nextBaseMarginPct = item.baseMarginPct;
          let nextBaseMarginStatus = item.baseMarginStatus;

          const nextPresentations = item.presentations.map((pr) => {
            if (pr.id !== updated.presentationId) return pr;
            if (pr.isBase) {
              nextBaseSale = updated.priceCents;
              if (adminStatus.unlocked) {
                nextBaseMarginPct = updated.marginPct;
                nextBaseMarginStatus = updated.marginStatus;
              }
            }
            return {
              ...pr,
              salePriceCents: updated.priceCents,
              ...(adminStatus.unlocked
                ? {
                    costCents: updated.costCents ?? pr.costCents,
                    marginPct: updated.marginPct,
                    marginStatus: updated.marginStatus,
                  }
                : {}),
            };
          });

          return {
            ...item,
            baseSalePriceCents: nextBaseSale,
            baseMarginPct: nextBaseMarginPct,
            baseMarginStatus: nextBaseMarginStatus,
            presentations: nextPresentations,
          };
        }),
      };
    });
  }

  function toggleRowSelected(id: string) {
    setSelectedIds((prev) =>
      prev.includes(id) ? prev.filter((x) => x !== id) : [...prev, id],
    );
  }

  const pageItemIds = result?.items.map((i) => i.id) ?? [];
  const allPageSelected =
    pageItemIds.length > 0 &&
    pageItemIds.every((id) => selectedIds.includes(id));

  function toggleSelectPage() {
    if (allPageSelected) {
      setSelectedIds((prev) => prev.filter((id) => !pageItemIds.includes(id)));
    } else {
      setSelectedIds((prev) => Array.from(new Set([...prev, ...pageItemIds])));
    }
  }

  function requireAdminThen(action: () => void) {
    if (adminStatus.unlocked) {
      action();
    } else {
      openAdminModal("auto");
    }
  }

  const totalPages = result
    ? Math.max(1, Math.ceil(result.totalCount / result.pageSize))
    : 1;

  // Build deterministic running cell index for Tab navigation across price cells
  let runningCellIdx = 0;

  return (
    <div className="flex h-full flex-col overflow-y-auto p-6">
      <div className="mx-auto w-full max-w-6xl space-y-4">
        <header className="flex flex-wrap items-center justify-between gap-3 border-b border-slate-200 pb-3">
          <div>
            <h1 className="text-xl font-bold text-slate-900">Productos</h1>
            <p className="text-xs text-slate-500">
              Buscá rápido, editá precios en la tabla (clic, Enter guarda, Tab
              avanza) o revisá presentaciones y lotes.
            </p>
          </div>

          <div className="flex flex-wrap items-center gap-2">
            <button
              type="button"
              onClick={() => requireAdminThen(() => setBulkModalOpen(true))}
              className="inline-flex items-center gap-1.5 rounded-lg border border-slate-300 bg-white px-3 py-1.5 text-xs font-semibold text-slate-800 hover:bg-slate-100"
            >
              {!adminStatus.unlocked && (
                <LockClosedIcon className="h-3.5 w-3.5 text-slate-500" />
              )}
              <AdjustmentsHorizontalIcon className="h-4 w-4 text-slate-600" />
              Ajuste masivo
              {selectedIds.length > 0 ? ` (${selectedIds.length})` : ""}
            </button>

            <button
              type="button"
              onClick={() => requireAdminThen(() => setHistoryModalOpen(true))}
              className="inline-flex items-center gap-1.5 rounded-lg border border-slate-300 bg-white px-3 py-1.5 text-xs font-semibold text-slate-800 hover:bg-slate-100"
            >
              {!adminStatus.unlocked && (
                <LockClosedIcon className="h-3.5 w-3.5 text-slate-500" />
              )}
              <ClockIcon className="h-4 w-4 text-slate-600" />
              Historial ajustes
            </button>
          </div>
        </header>

        <section className="space-y-3 rounded-xl border border-slate-200 bg-white p-4 shadow-xs">
          <div className="flex flex-wrap items-center gap-3">
            <div className="relative min-w-[260px] flex-1">
              <MagnifyingGlassIcon className="pointer-events-none absolute top-2.5 left-3 h-4 w-4 text-slate-400" />
              <input
                ref={searchRef}
                type="text"
                value={query}
                onChange={(e) => {
                  setQuery(e.target.value);
                  setPage(1);
                }}
                placeholder="Buscá por nombre, marca o escaneá código de unidad / caja..."
                className="w-full rounded-lg border border-slate-300 py-2 pr-3 pl-9 text-sm text-slate-900 placeholder:text-slate-400 focus:border-slate-900 focus:outline-none"
              />
            </div>

            <div className="flex items-center gap-2 text-xs">
              <label className="font-medium text-slate-600">Orden:</label>
              <select
                value={sort}
                onChange={(e) => {
                  setSort(e.target.value as ProductSortOption);
                  setPage(1);
                }}
                className="rounded-lg border border-slate-300 bg-white px-2.5 py-2 text-xs font-medium text-slate-800"
              >
                <option value="NAME_ASC">Nombre (A–Z)</option>
                <option value="NAME_DESC">Nombre (Z–A)</option>
                <option value="STOCK_ASC">Stock (menor a mayor)</option>
                <option value="STOCK_DESC">Stock (mayor a menor)</option>
                <option value="PRICE_ASC">Precio base (menor a mayor)</option>
                <option value="PRICE_DESC">Precio base (mayor a menor)</option>
                {adminStatus.unlocked && (
                  <>
                    <option value="MARGIN_ASC">Margen (menor a mayor)</option>
                    <option value="MARGIN_DESC">Margen (mayor a menor)</option>
                  </>
                )}
              </select>
            </div>
          </div>

          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="flex flex-wrap items-center gap-1.5">
              {FILTER_OPTIONS.map((opt) => {
                const active = stockFilter === opt.value;
                return (
                  <button
                    key={opt.value}
                    type="button"
                    onClick={() => {
                      setStockFilter(opt.value);
                      setPage(1);
                    }}
                    className={`rounded-full px-3 py-1 text-xs font-semibold transition ${
                      active
                        ? "bg-slate-900 text-white"
                        : "bg-slate-100 text-slate-700 hover:bg-slate-200"
                    }`}
                  >
                    {opt.label}
                  </button>
                );
              })}
            </div>

            {selectedIds.length > 0 && (
              <div className="flex items-center gap-2 text-xs text-slate-600">
                <span>{selectedIds.length} seleccionados</span>
                <button
                  type="button"
                  onClick={() => setSelectedIds([])}
                  className="font-medium text-slate-700 underline hover:text-slate-900"
                >
                  Limpiar selección
                </button>
              </div>
            )}
          </div>
        </section>

        <div className="overflow-x-auto rounded-xl border border-slate-200 bg-white shadow-xs">
          <table className="min-w-full divide-y divide-slate-200 text-left text-xs">
            <thead className="bg-slate-50 text-slate-600">
              <tr>
                <th className="w-9 px-3 py-2.5">
                  <input
                    type="checkbox"
                    checked={allPageSelected}
                    onChange={toggleSelectPage}
                    aria-label="Seleccionar toda la página"
                    className="h-4 w-4 rounded border-slate-300 text-slate-900"
                  />
                </th>
                <th className="px-4 py-2.5 font-semibold">Producto</th>
                <th className="px-4 py-2.5 text-right font-semibold">Stock</th>
                <th className="px-4 py-2.5 text-right font-semibold">
                  Precio venta
                </th>
                <th className="px-4 py-2.5 text-right font-semibold">
                  Otras presentaciones
                </th>
                <th className="px-4 py-2.5 text-right font-semibold">
                  Costo (base)
                </th>
                <th className="px-4 py-2.5 text-right font-semibold">Margen</th>
                <th className="px-4 py-2.5 text-right font-semibold">
                  Acciones
                </th>
              </tr>
            </thead>
            <tbody className="divide-y divide-slate-100">
              {loading && !result ? (
                <tr>
                  <td
                    colSpan={8}
                    className="px-4 py-10 text-center text-slate-500"
                  >
                    Cargando productos...
                  </td>
                </tr>
              ) : !result || result.items.length === 0 ? (
                <tr>
                  <td
                    colSpan={8}
                    className="px-4 py-10 text-center text-slate-500"
                  >
                    No se encontraron productos con ese criterio.
                  </td>
                </tr>
              ) : (
                result.items.map((item) => {
                  const imgUrl = toLocalAssetUrl(item.imagePreviewPath);
                  const basePres =
                    item.presentations.find((p) => p.isBase) ??
                    item.presentations[0];
                  const extraPres = item.presentations.filter((p) => !p.isBase);
                  const stockInfo = formatStockWithBoxEquivalent(
                    item.stockQuantity,
                    item.unitScale,
                    item.unitSymbol,
                    item.presentations,
                  );

                  const baseCellIdx = runningCellIdx++;
                  const extraStartIdx = runningCellIdx;
                  runningCellIdx += extraPres.length;

                  const marginBg =
                    item.baseMarginStatus === "NEGATIVE"
                      ? "bg-red-100 text-red-800"
                      : item.baseMarginStatus === "LOW"
                        ? "bg-amber-100 text-amber-900"
                        : "bg-emerald-100 text-emerald-800";

                  return (
                    <tr
                      key={item.id}
                      onClick={() => setSelectedProductId(item.id)}
                      className="cursor-pointer hover:bg-slate-50"
                    >
                      <td
                        className="px-3 py-2.5"
                        onClick={(e) => e.stopPropagation()}
                      >
                        <input
                          type="checkbox"
                          checked={selectedIds.includes(item.id)}
                          onChange={() => toggleRowSelected(item.id)}
                          aria-label={`Seleccionar ${item.name}`}
                          className="h-4 w-4 rounded border-slate-300 text-slate-900"
                        />
                      </td>

                      <td className="px-4 py-2.5">
                        <div className="flex items-center gap-3">
                          <div className="flex h-10 w-10 shrink-0 items-center justify-center overflow-hidden rounded-lg border border-slate-200 bg-slate-50">
                            {imgUrl ? (
                              <img
                                src={imgUrl}
                                alt={item.name}
                                className="h-full w-full object-contain"
                              />
                            ) : (
                              <PhotoIcon className="h-5 w-5 text-slate-400" />
                            )}
                          </div>
                          <div>
                            <div className="flex flex-wrap items-center gap-1.5">
                              <span className="font-semibold text-slate-900">
                                {item.name}
                              </span>
                              {item.brand && (
                                <span className="rounded bg-slate-100 px-1.5 py-0.5 text-[10px] font-medium text-slate-600">
                                  {item.brand}
                                </span>
                              )}
                            </div>
                            <div className="mt-0.5 flex flex-wrap items-center gap-1.5">
                              <span className="font-mono text-[11px] text-slate-400">
                                {item.barcode ?? "Sin código base"}
                              </span>
                              {item.isOutOfStock ? (
                                <span className="rounded-full bg-red-100 px-2 py-0.5 text-[10px] font-semibold text-red-800">
                                  Sin stock
                                </span>
                              ) : (
                                item.isLowStock && (
                                  <span className="rounded-full bg-amber-100 px-2 py-0.5 text-[10px] font-semibold text-amber-900">
                                    Stock bajo
                                  </span>
                                )
                              )}
                              {item.isExpiringSoon && (
                                <span className="rounded-full bg-orange-100 px-2 py-0.5 text-[10px] font-semibold text-orange-900">
                                  Vence pronto
                                </span>
                              )}
                            </div>
                          </div>
                        </div>
                      </td>

                      <td className="whitespace-nowrap px-4 py-2.5 text-right">
                        <div className="font-semibold text-slate-900">
                          {stockInfo.main}
                        </div>
                        {stockInfo.boxNote && (
                          <div className="text-[11px] text-slate-500">
                            {stockInfo.boxNote}
                          </div>
                        )}
                      </td>

                      <td
                        className="whitespace-nowrap px-4 py-2.5 text-right"
                        onClick={(e) => e.stopPropagation()}
                      >
                        {basePres ? (
                          <InlinePriceCell
                            presentationId={basePres.id}
                            priceCents={basePres.salePriceCents}
                            cellIndex={baseCellIdx}
                            highlight={
                              item.matchedPresentationId === basePres.id
                            }
                            adminUnlocked={adminStatus.unlocked}
                            onSaved={handleInlinePriceSaved}
                          />
                        ) : (
                          "—"
                        )}
                      </td>

                      <td
                        className="px-4 py-2.5 text-right"
                        onClick={(e) => e.stopPropagation()}
                      >
                        {extraPres.length === 0 ? (
                          <span className="text-slate-400">—</span>
                        ) : (
                          <div className="flex flex-col items-end gap-1">
                            {extraPres.map((pr, idx) => (
                              <InlinePriceCell
                                key={pr.id}
                                presentationId={pr.id}
                                priceCents={pr.salePriceCents}
                                cellIndex={extraStartIdx + idx}
                                labelPrefix={pr.name}
                                highlight={item.matchedPresentationId === pr.id}
                                adminUnlocked={adminStatus.unlocked}
                                onSaved={handleInlinePriceSaved}
                              />
                            ))}
                          </div>
                        )}
                      </td>

                      <td
                        className="whitespace-nowrap px-4 py-2.5 text-right"
                        onClick={(e) => {
                          if (!adminStatus.unlocked) {
                            e.stopPropagation();
                            openAdminModal("auto");
                          }
                        }}
                      >
                        {!adminStatus.unlocked ? (
                          <span
                            title="Ingresá clave de administrador"
                            className="inline-flex items-center gap-1 text-slate-400"
                          >
                            <span>—</span>
                            <LockClosedIcon className="h-3.5 w-3.5" />
                          </span>
                        ) : item.baseCostCents !== undefined ? (
                          <div className="inline-flex items-center gap-1">
                            <span className="font-medium text-slate-800">
                              {formatCents(item.baseCostCents)}
                            </span>
                            {item.costIsEstimated && (
                              <span
                                title="Costo estimado de Stock inicial"
                                className="rounded bg-amber-100 px-1.5 py-0.5 text-[10px] font-semibold text-amber-900"
                              >
                                Est.
                              </span>
                            )}
                          </div>
                        ) : (
                          <span className="text-slate-400">—</span>
                        )}
                      </td>

                      <td
                        className="whitespace-nowrap px-4 py-2.5 text-right"
                        onClick={(e) => {
                          if (!adminStatus.unlocked) {
                            e.stopPropagation();
                            openAdminModal("auto");
                          }
                        }}
                      >
                        {!adminStatus.unlocked ? (
                          <span
                            title="Ingresá clave de administrador"
                            className="inline-flex items-center gap-1 text-slate-400"
                          >
                            <span>—</span>
                            <LockClosedIcon className="h-3.5 w-3.5" />
                          </span>
                        ) : item.baseMarginPct !== undefined ? (
                          <span
                            className={`inline-flex items-center rounded-full px-2 py-0.5 text-[11px] font-semibold ${marginBg}`}
                          >
                            {item.baseMarginPct.toFixed(1)}%
                          </span>
                        ) : (
                          <span className="text-slate-400">—</span>
                        )}
                      </td>

                      <td
                        className="whitespace-nowrap px-4 py-2.5 text-right"
                        onClick={(e) => e.stopPropagation()}
                      >
                        <button
                          type="button"
                          onClick={() => setSelectedProductId(item.id)}
                          className="inline-flex items-center gap-1 rounded-md border border-slate-200 bg-white px-2.5 py-1 text-xs font-medium text-slate-700 hover:bg-slate-100"
                        >
                          <PencilSquareIcon className="h-3.5 w-3.5" />
                          Detalle
                        </button>
                      </td>
                    </tr>
                  );
                })
              )}
            </tbody>
          </table>
        </div>

        <footer className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-slate-200 bg-white px-4 py-3 text-xs text-slate-600 shadow-xs">
          <span>
            {result ? `${result.totalCount} productos` : "0 productos"} · Página{" "}
            {page} de {totalPages}
          </span>
          {totalPages > 1 && (
            <div className="inline-flex items-center gap-1">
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
        </footer>
      </div>

      <ProductDetailModal
        productId={selectedProductId}
        onClose={() => setSelectedProductId(null)}
        onChanged={loadProducts}
      />

      <BulkPriceAdjustModal
        open={bulkModalOpen}
        selectedProductIds={selectedIds}
        currentFilter={{ query, stockFilter, sort }}
        onClose={() => setBulkModalOpen(false)}
        onApplied={loadProducts}
      />

      <PriceAdjustHistoryModal
        open={historyModalOpen}
        onClose={() => setHistoryModalOpen(false)}
        onUndone={loadProducts}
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
