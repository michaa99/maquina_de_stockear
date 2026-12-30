import { useCallback, useEffect, useRef, useState } from "react";
import {
  CheckCircleIcon,
  ClipboardDocumentCheckIcon,
  ExclamationTriangleIcon,
  EyeIcon,
  LockClosedIcon,
  MagnifyingGlassIcon,
  TrashIcon,
  XMarkIcon,
} from "@heroicons/react/24/outline";
import { formatQty } from "../../../api/tauri";
import { ConfirmDialog } from "../../../shared/components/ConfirmDialog";
import { useAdmin } from "../../../shared/context/AdminContext";
import { useBarcodeScanner } from "../../../shared/hooks/useBarcodeScanner";
import { formatBackendError } from "../../purchases/api/purchasesApi";
import {
  formatMoneyCents,
  isoDateToDisplay,
} from "../../purchases/utils/expiryDate";
import {
  productsApi,
  type ProductListItemDto,
} from "../../products/api/productsApi";
import {
  inventoryApi,
  type StockCountDetailDto,
  type StockCountItemDto,
  type StockCountSummaryDto,
} from "../api/inventoryApi";
import {
  baseUnitsToQtyInput,
  formatSignedQty,
  formatUtcToLocalDateTime,
  isAdminRequiredError,
  qtyInputToBaseUnits,
} from "../utils/inventoryFormat";

interface InventoryCountsTabProps {
  onMutated: (message?: string) => Promise<void> | void;
}

function CountedQtyInput({
  item,
  disabled,
  onSave,
}: {
  item: StockCountItemDto;
  disabled: boolean;
  onSave: (batchId: string, countedQty: number) => Promise<void>;
}) {
  const [draft, setDraft] = useState(
    baseUnitsToQtyInput(item.countedQty, item.unitScale),
  );
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    setDraft(baseUnitsToQtyInput(item.countedQty, item.unitScale));
  }, [item.countedQty, item.unitScale]);

  async function commit() {
    const parsed = qtyInputToBaseUnits(draft, item.unitScale);
    if (parsed === null || parsed < 0) {
      setDraft(baseUnitsToQtyInput(item.countedQty, item.unitScale));
      return;
    }
    if (parsed === item.countedQty) return;
    setSaving(true);
    try {
      await onSave(item.batchId, parsed);
    } finally {
      setSaving(false);
    }
  }

  return (
    <input
      type="number"
      min="0"
      step={item.unitScale > 1 ? "0.001" : "1"}
      disabled={disabled || saving}
      value={draft}
      onChange={(e) => setDraft(e.target.value)}
      onBlur={() => void commit()}
      onKeyDown={(e) => {
        if (e.key === "Enter") {
          e.preventDefault();
          (e.currentTarget as HTMLInputElement).blur();
        }
      }}
      aria-label={`Cantidad contada de ${item.productName}`}
      className="w-24 rounded-md border border-slate-300 bg-white px-2.5 py-1 text-right text-xs font-semibold text-slate-900 focus:border-slate-900 focus:outline-none disabled:bg-slate-100"
    />
  );
}

export function InventoryCountsTab({ onMutated }: InventoryCountsTabProps) {
  const scanInputRef = useRef<HTMLInputElement>(null);
  const { status: adminStatus, openAdminModal, refreshStatus } = useAdmin();

  const [openCount, setOpenCount] = useState<StockCountDetailDto | null>(null);
  const [history, setHistory] = useState<StockCountSummaryDto[]>([]);
  const [loading, setLoading] = useState(true);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const [newNote, setNewNote] = useState("");
  const [activeNote, setActiveNote] = useState("");
  const [onlyDiffs, setOnlyDiffs] = useState(false);
  const [highlightedProductId, setHighlightedProductId] = useState<
    string | null
  >(null);

  const [addSearch, setAddSearch] = useState("");
  const [addResults, setAddResults] = useState<ProductListItemDto[]>([]);
  const [addSearching, setAddSearching] = useState(false);

  const [confirmCancel, setConfirmCancel] = useState(false);
  const [confirmClose, setConfirmClose] = useState(false);
  const [detailModal, setDetailModal] = useState<StockCountDetailDto | null>(
    null,
  );

  const loadAll = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const [curOpen, list] = await Promise.all([
        inventoryApi.stockCountGetOpen(),
        inventoryApi.stockCountList(),
      ]);
      setOpenCount(curOpen);
      setActiveNote(curOpen?.note ?? "");
      setHistory(list);
    } catch (err) {
      setError(formatBackendError(err));
    } finally {
      setLoading(false);
    }
  }, [adminStatus.unlocked]);

  useEffect(() => {
    void loadAll();
  }, [loadAll]);

  useEffect(() => {
    const q = addSearch.trim();
    if (!openCount || q.length < 2) {
      setAddResults([]);
      return;
    }
    let cancelled = false;
    const timer = window.setTimeout(async () => {
      setAddSearching(true);
      try {
        const res = await productsApi.productList({
          query: q,
          stockFilter: "ALL",
          sort: "NAME_ASC",
          page: 1,
          pageSize: 10,
        });
        if (!cancelled) setAddResults(res.items);
      } catch {
        if (!cancelled) setAddResults([]);
      } finally {
        if (!cancelled) setAddSearching(false);
      }
    }, 150);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [addSearch, openCount]);

  const handleScanBarcode = useCallback(
    async (barcode: string) => {
      if (!openCount) return;
      setError(null);
      setBusy(true);
      try {
        const res = await inventoryApi.stockCountScanBarcode({
          countId: openCount.id,
          barcode,
        });
        setOpenCount(res.detail);
        setHighlightedProductId(res.matchedProductId);
        setAddSearch("");
        setAddResults([]);
        window.setTimeout(() => setHighlightedProductId(null), 3000);
      } catch (err) {
        setError(formatBackendError(err));
      } finally {
        setBusy(false);
      }
    },
    [openCount],
  );

  useBarcodeScanner({
    enabled:
      Boolean(openCount) &&
      !confirmCancel &&
      !confirmClose &&
      detailModal === null,
    targetInputRef: scanInputRef,
    onScan: ({ barcode }) => {
      void handleScanBarcode(barcode);
    },
  });

  async function handleOpen(scope: "ALL_WITH_STOCK" | "EMPTY") {
    setBusy(true);
    setError(null);
    try {
      const detail = await inventoryApi.stockCountOpen({
        scope,
        note: newNote.trim() || null,
      });
      setOpenCount(detail);
      setActiveNote(detail.note ?? "");
      setNewNote("");
      await onMutated(
        scope === "ALL_WITH_STOCK"
          ? "Conteo físico completo iniciado."
          : "Conteo físico parcial iniciado.",
      );
      const list = await inventoryApi.stockCountList();
      setHistory(list);
    } catch (err) {
      setError(formatBackendError(err));
    } finally {
      setBusy(false);
    }
  }

  async function handleAddProduct(productId: string) {
    if (!openCount) return;
    setBusy(true);
    setError(null);
    try {
      const detail = await inventoryApi.stockCountAddProduct({
        countId: openCount.id,
        productId,
      });
      setOpenCount(detail);
      setHighlightedProductId(productId);
      setAddSearch("");
      setAddResults([]);
      window.setTimeout(() => setHighlightedProductId(null), 3000);
    } catch (err) {
      setError(formatBackendError(err));
    } finally {
      setBusy(false);
    }
  }

  async function handleSetItem(batchId: string, countedQty: number) {
    if (!openCount) return;
    setError(null);
    try {
      const detail = await inventoryApi.stockCountSetItem({
        countId: openCount.id,
        batchId,
        countedQty,
      });
      setOpenCount(detail);
    } catch (err) {
      setError(formatBackendError(err));
    }
  }

  async function handleRemoveItem(batchId: string) {
    if (!openCount) return;
    setBusy(true);
    setError(null);
    try {
      const detail = await inventoryApi.stockCountRemoveItem({
        countId: openCount.id,
        batchId,
      });
      setOpenCount(detail);
    } catch (err) {
      setError(formatBackendError(err));
    } finally {
      setBusy(false);
    }
  }

  async function handleSaveNote() {
    if (!openCount) return;
    if ((openCount.note ?? "") === activeNote.trim()) return;
    try {
      const detail = await inventoryApi.stockCountUpdateNote({
        countId: openCount.id,
        note: activeNote.trim() || null,
      });
      setOpenCount(detail);
    } catch (err) {
      setError(formatBackendError(err));
    }
  }

  async function handleConfirmClose() {
    if (!openCount) return;
    setConfirmClose(false);
    if (!adminStatus.unlocked) {
      openAdminModal("auto");
      return;
    }
    setBusy(true);
    setError(null);
    try {
      const closed = await inventoryApi.stockCountClose({
        countId: openCount.id,
        note: activeNote.trim() || null,
      });
      await refreshStatus();
      setOpenCount(null);
      setActiveNote("");
      const list = await inventoryApi.stockCountList();
      setHistory(list);
      await onMutated(
        `Conteo físico cerrado (${closed.itemsWithDiff} ${closed.itemsWithDiff === 1 ? "lote ajustado" : "lotes ajustados"}).`,
      );
    } catch (err) {
      if (isAdminRequiredError(err)) {
        await refreshStatus();
        openAdminModal("auto");
      } else {
        setError(formatBackendError(err));
      }
    } finally {
      setBusy(false);
    }
  }

  async function handleConfirmCancel() {
    if (!openCount) return;
    setConfirmCancel(false);
    setBusy(true);
    setError(null);
    try {
      await inventoryApi.stockCountCancel({ countId: openCount.id });
      setOpenCount(null);
      setActiveNote("");
      const list = await inventoryApi.stockCountList();
      setHistory(list);
      await onMutated("Conteo físico cancelado sin modificar el stock.");
    } catch (err) {
      setError(formatBackendError(err));
    } finally {
      setBusy(false);
    }
  }

  async function openHistoryDetail(countId: string) {
    setError(null);
    try {
      const detail = await inventoryApi.stockCountGet(countId);
      setDetailModal(detail);
    } catch (err) {
      setError(formatBackendError(err));
    }
  }

  const visibleItems = openCount
    ? onlyDiffs
      ? openCount.items.filter((i) => i.diffQty !== 0)
      : openCount.items
    : [];

  return (
    <div className="space-y-5">
      {error && (
        <div className="rounded-lg border border-red-200 bg-red-50 px-4 py-3 text-xs font-medium text-red-700">
          {error}
        </div>
      )}

      {loading ? (
        <div className="rounded-xl border border-slate-200 bg-white px-4 py-10 text-center text-xs text-slate-500">
          Cargando conteo físico...
        </div>
      ) : openCount ? (
        <div className="space-y-4 rounded-xl border border-amber-200 bg-white p-4 shadow-xs">
          <div className="flex flex-wrap items-start justify-between gap-3 border-b border-slate-200 pb-3">
            <div className="space-y-1">
              <div className="flex flex-wrap items-center gap-2">
                <span className="inline-flex items-center gap-1 rounded-full bg-amber-100 px-2.5 py-0.5 text-[11px] font-semibold text-amber-900">
                  <ClipboardDocumentCheckIcon className="h-3.5 w-3.5" />
                  Conteo en curso
                </span>
                <span className="text-xs text-slate-500">
                  Iniciado el {formatUtcToLocalDateTime(openCount.startedAt)}
                </span>
              </div>
              <input
                type="text"
                value={activeNote}
                onChange={(e) => setActiveNote(e.target.value)}
                onBlur={() => void handleSaveNote()}
                placeholder="Agregar nota u observación de este conteo..."
                className="w-full min-w-[260px] rounded-md border border-slate-200 bg-slate-50 px-2.5 py-1 text-xs text-slate-800 focus:border-slate-500 focus:bg-white focus:outline-none sm:w-96"
              />
            </div>

            <div className="flex flex-wrap items-center gap-2 text-xs">
              <span className="rounded-md bg-slate-100 px-2.5 py-1 font-medium text-slate-700">
                Lotes: <strong>{openCount.totalItems}</strong>
              </span>
              <span className="rounded-md bg-amber-50 px-2.5 py-1 font-medium text-amber-900">
                Con dif.: <strong>{openCount.itemsWithDiff}</strong>
              </span>
              <span className="rounded-md bg-emerald-50 px-2.5 py-1 font-medium text-emerald-800">
                Sobrantes: <strong>{openCount.surplusItems}</strong>
              </span>
              <span className="rounded-md bg-red-50 px-2.5 py-1 font-medium text-red-800">
                Faltantes: <strong>{openCount.shortageItems}</strong>
              </span>
              {adminStatus.unlocked &&
                openCount.netDiffCostCents !== undefined && (
                  <span className="rounded-md border border-slate-200 bg-white px-2.5 py-1 font-semibold text-slate-900">
                    Impacto neto:{" "}
                    <span
                      className={
                        openCount.netDiffCostCents >= 0
                          ? "text-emerald-700"
                          : "text-red-700"
                      }
                    >
                      {openCount.netDiffCostCents > 0 ? "+" : ""}
                      {formatMoneyCents(openCount.netDiffCostCents)}
                    </span>
                  </span>
                )}
            </div>
          </div>

          <div className="flex flex-wrap items-center justify-between gap-3">
            <div className="relative min-w-[260px] flex-1">
              <MagnifyingGlassIcon className="pointer-events-none absolute top-2.5 left-3 h-4 w-4 text-slate-400" />
              <input
                ref={scanInputRef}
                type="text"
                value={addSearch}
                onChange={(e) => setAddSearch(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Enter" && addSearch.trim()) {
                    e.preventDefault();
                    void handleScanBarcode(addSearch.trim());
                  }
                }}
                placeholder="Escaneá un código de barras o buscá un producto para agregar..."
                className="w-full rounded-lg border border-slate-300 bg-white py-2 pr-3 pl-9 text-sm text-slate-900 focus:border-slate-900 focus:outline-none"
              />
              {addSearch.trim().length >= 2 && (
                <div className="absolute z-20 mt-1 max-h-60 w-full divide-y divide-slate-100 overflow-y-auto rounded-lg border border-slate-200 bg-white shadow-lg">
                  {addSearching ? (
                    <div className="px-3 py-2 text-xs text-slate-500">
                      Buscando productos...
                    </div>
                  ) : addResults.length === 0 ? (
                    <div className="px-3 py-2 text-xs text-slate-500">
                      Sin coincidencias.
                    </div>
                  ) : (
                    addResults.map((p) => (
                      <button
                        key={p.id}
                        type="button"
                        onClick={() => void handleAddProduct(p.id)}
                        className="flex w-full items-center justify-between px-3 py-2 text-left text-xs hover:bg-slate-50"
                      >
                        <div>
                          <p className="font-semibold text-slate-900">
                            {p.name}
                          </p>
                          <p className="text-[11px] text-slate-500">
                            {p.brand ? `${p.brand} · ` : ""}
                            {p.barcode || "Sin código"} · Stock:{" "}
                            {formatQty(
                              p.stockQuantity,
                              p.unitScale,
                              p.unitSymbol,
                            )}
                          </p>
                        </div>
                        <span className="font-semibold text-sky-700">
                          Agregar
                        </span>
                      </button>
                    ))
                  )}
                </div>
              )}
            </div>

            <div className="inline-flex rounded-lg border border-slate-200 bg-slate-100 p-0.5 text-xs font-semibold">
              <button
                type="button"
                onClick={() => setOnlyDiffs(false)}
                className={`rounded-md px-3 py-1 transition ${
                  !onlyDiffs
                    ? "bg-white text-slate-900 shadow-xs"
                    : "text-slate-600"
                }`}
              >
                Todos ({openCount.totalItems})
              </button>
              <button
                type="button"
                onClick={() => setOnlyDiffs(true)}
                className={`rounded-md px-3 py-1 transition ${
                  onlyDiffs
                    ? "bg-white text-slate-900 shadow-xs"
                    : "text-slate-600"
                }`}
              >
                Con diferencia ({openCount.itemsWithDiff})
              </button>
            </div>
          </div>

          <div className="overflow-x-auto rounded-lg border border-slate-200">
            <table className="min-w-full divide-y divide-slate-200 text-left text-xs">
              <thead className="bg-slate-50 text-[11px] font-semibold uppercase tracking-wide text-slate-600">
                <tr>
                  <th className="px-3 py-2.5">Producto</th>
                  <th className="px-3 py-2.5">Lote</th>
                  <th className="px-3 py-2.5 text-right">Stock sistema</th>
                  <th className="px-3 py-2.5 text-right">Contado</th>
                  <th className="px-3 py-2.5 text-right">Diferencia</th>
                  {adminStatus.unlocked && (
                    <th className="px-3 py-2.5 text-right">Impacto</th>
                  )}
                  <th className="w-10 px-2 py-2.5" />
                </tr>
              </thead>
              <tbody className="divide-y divide-slate-100">
                {visibleItems.length === 0 ? (
                  <tr>
                    <td
                      colSpan={adminStatus.unlocked ? 7 : 6}
                      className="px-4 py-8 text-center text-slate-500"
                    >
                      {onlyDiffs
                        ? "No hay lotes con diferencias hasta ahora."
                        : "Escaneá o agregá un producto arriba para comenzar a contar."}
                    </td>
                  </tr>
                ) : (
                  visibleItems.map((item) => {
                    const isHighlighted =
                      highlightedProductId === item.productId;
                    return (
                      <tr
                        key={item.id}
                        className={
                          isHighlighted
                            ? "bg-sky-50"
                            : item.diffQty !== 0
                              ? "bg-amber-50/30"
                              : undefined
                        }
                      >
                        <td className="px-3 py-2">
                          <div className="font-semibold text-slate-900">
                            {item.productName}
                          </div>
                          {item.productBrand && (
                            <div className="text-[11px] text-slate-500">
                              {item.productBrand}
                            </div>
                          )}
                        </td>
                        <td className="whitespace-nowrap px-3 py-2 text-slate-600">
                          {item.expiryDate
                            ? `Vto ${isoDateToDisplay(item.expiryDate)}`
                            : "No perecedero"}
                        </td>
                        <td className="whitespace-nowrap px-3 py-2 text-right">
                          <div className="font-medium text-slate-800">
                            {formatQty(
                              item.currentQty,
                              item.unitScale,
                              item.unitSymbol,
                            )}
                          </div>
                          {item.stockChangedSinceSnapshot && (
                            <div
                              className="inline-flex items-center gap-0.5 text-[10px] font-semibold text-amber-700"
                              title={`Al iniciar el conteo había ${formatQty(item.expectedQty, item.unitScale, item.unitSymbol)}`}
                            >
                              <ExclamationTriangleIcon className="h-3 w-3" />
                              Cambió (antes{" "}
                              {formatQty(
                                item.expectedQty,
                                item.unitScale,
                                item.unitSymbol,
                              )}
                              )
                            </div>
                          )}
                        </td>
                        <td className="whitespace-nowrap px-3 py-2 text-right">
                          <CountedQtyInput
                            item={item}
                            disabled={busy}
                            onSave={handleSetItem}
                          />
                        </td>
                        <td
                          className={`whitespace-nowrap px-3 py-2 text-right font-semibold ${
                            item.diffQty > 0
                              ? "text-emerald-700"
                              : item.diffQty < 0
                                ? "text-red-700"
                                : "text-slate-400"
                          }`}
                        >
                          {formatSignedQty(
                            item.diffQty,
                            item.unitScale,
                            item.unitSymbol,
                          )}
                        </td>
                        {adminStatus.unlocked && (
                          <td className="whitespace-nowrap px-3 py-2 text-right font-medium text-slate-700">
                            {item.diffCostCents !== undefined &&
                            item.diffQty !== 0
                              ? `${item.diffCostCents > 0 ? "+" : ""}${formatMoneyCents(item.diffCostCents)}`
                              : "—"}
                          </td>
                        )}
                        <td className="px-2 py-2 text-right">
                          <button
                            type="button"
                            disabled={busy}
                            onClick={() => void handleRemoveItem(item.batchId)}
                            title="Quitar lote del conteo"
                            className="rounded p-1 text-slate-400 hover:bg-red-50 hover:text-red-600"
                          >
                            <TrashIcon className="h-4 w-4" />
                          </button>
                        </td>
                      </tr>
                    );
                  })
                )}
              </tbody>
            </table>
          </div>

          <div className="flex flex-wrap items-center justify-between gap-3 border-t border-slate-200 pt-3">
            <button
              type="button"
              disabled={busy}
              onClick={() => setConfirmCancel(true)}
              className="rounded-lg border border-red-200 bg-white px-3.5 py-2 text-xs font-semibold text-red-700 hover:bg-red-50 disabled:opacity-50"
            >
              Cancelar conteo
            </button>

            <button
              type="button"
              disabled={busy}
              onClick={() => {
                if (!adminStatus.unlocked) {
                  openAdminModal("auto");
                  return;
                }
                setConfirmClose(true);
              }}
              className="inline-flex items-center gap-1.5 rounded-lg bg-slate-900 px-4 py-2 text-xs font-semibold text-white hover:bg-slate-800 disabled:opacity-50"
            >
              {adminStatus.unlocked ? (
                <CheckCircleIcon className="h-4 w-4" />
              ) : (
                <LockClosedIcon className="h-4 w-4" />
              )}
              <span>Aplicar y cerrar conteo</span>
            </button>
          </div>
        </div>
      ) : (
        <div className="rounded-xl border border-slate-200 bg-white p-6">
          <div className="mx-auto max-w-2xl space-y-4 text-center">
            <div className="mx-auto flex h-12 w-12 items-center justify-center rounded-full bg-slate-100 text-slate-700">
              <ClipboardDocumentCheckIcon className="h-6 w-6" />
            </div>
            <div>
              <h2 className="text-base font-bold text-slate-900">
                Iniciar nuevo conteo físico
              </h2>
              <p className="mt-1 text-xs text-slate-500">
                Cualquiera puede cargar las cantidades contadas. Solo el cierre
                que aplica los ajustes al stock real requiere Modo
                Administrador.
              </p>
            </div>

            <input
              type="text"
              value={newNote}
              onChange={(e) => setNewNote(e.target.value)}
              placeholder="Nota opcional (ej: Conteo fin de mes, góndola lácteos...)"
              className="mx-auto block w-full max-w-md rounded-lg border border-slate-300 bg-white px-3 py-2 text-xs text-slate-900 focus:border-slate-900 focus:outline-none"
            />

            <div className="flex flex-wrap items-center justify-center gap-3 pt-1">
              <button
                type="button"
                disabled={busy}
                onClick={() => void handleOpen("ALL_WITH_STOCK")}
                className="rounded-lg bg-slate-900 px-4 py-2.5 text-xs font-semibold text-white hover:bg-slate-800 disabled:opacity-50"
              >
                Conteo completo (todos los lotes con stock)
              </button>
              <button
                type="button"
                disabled={busy}
                onClick={() => void handleOpen("EMPTY")}
                className="rounded-lg border border-slate-300 bg-white px-4 py-2.5 text-xs font-semibold text-slate-800 hover:bg-slate-100 disabled:opacity-50"
              >
                Conteo parcial (escanear o elegir productos)
              </button>
            </div>
          </div>
        </div>
      )}

      {/* History */}
      <div className="overflow-hidden rounded-xl border border-slate-200 bg-white">
        <div className="border-b border-slate-200 bg-slate-50 px-4 py-3">
          <h3 className="text-xs font-semibold uppercase tracking-wide text-slate-700">
            Historial de conteos físicos
          </h3>
        </div>
        <div className="overflow-x-auto">
          <table className="min-w-full divide-y divide-slate-200 text-left text-xs">
            <thead className="bg-slate-50/70 text-[11px] font-semibold text-slate-600">
              <tr>
                <th className="px-4 py-2.5">Inicio</th>
                <th className="px-4 py-2.5">Cierre</th>
                <th className="px-4 py-2.5">Estado</th>
                <th className="px-4 py-2.5">Nota</th>
                <th className="px-4 py-2.5 text-right">Lotes</th>
                <th className="px-4 py-2.5 text-right">Con dif.</th>
                {adminStatus.unlocked && (
                  <th className="px-4 py-2.5 text-right">Impacto neto</th>
                )}
                <th className="px-4 py-2.5 text-right">Detalle</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-slate-100">
              {history.length === 0 ? (
                <tr>
                  <td
                    colSpan={adminStatus.unlocked ? 8 : 7}
                    className="px-4 py-8 text-center text-slate-500"
                  >
                    Todavía no hay conteos registrados.
                  </td>
                </tr>
              ) : (
                history.map((c) => (
                  <tr key={c.id} className="hover:bg-slate-50/70">
                    <td className="whitespace-nowrap px-4 py-2.5 text-slate-700">
                      {formatUtcToLocalDateTime(c.startedAt)}
                    </td>
                    <td className="whitespace-nowrap px-4 py-2.5 text-slate-500">
                      {c.closedAt ? formatUtcToLocalDateTime(c.closedAt) : "—"}
                    </td>
                    <td className="whitespace-nowrap px-4 py-2.5">
                      <span
                        className={`rounded-full px-2 py-0.5 text-[10px] font-semibold ${
                          c.status === "CLOSED"
                            ? "bg-emerald-100 text-emerald-800"
                            : c.status === "OPEN"
                              ? "bg-amber-100 text-amber-900"
                              : "bg-slate-200 text-slate-600"
                        }`}
                      >
                        {c.status === "CLOSED"
                          ? "Cerrado"
                          : c.status === "OPEN"
                            ? "Abierto"
                            : "Cancelado"}
                      </span>
                    </td>
                    <td className="max-w-xs truncate px-4 py-2.5 text-slate-600">
                      {c.note || "—"}
                    </td>
                    <td className="whitespace-nowrap px-4 py-2.5 text-right font-medium text-slate-800">
                      {c.totalItems}
                    </td>
                    <td className="whitespace-nowrap px-4 py-2.5 text-right font-semibold text-slate-800">
                      {c.itemsWithDiff}
                    </td>
                    {adminStatus.unlocked && (
                      <td
                        className={`whitespace-nowrap px-4 py-2.5 text-right font-semibold ${
                          (c.netDiffCostCents ?? 0) >= 0
                            ? "text-emerald-700"
                            : "text-red-700"
                        }`}
                      >
                        {c.netDiffCostCents !== undefined
                          ? `${c.netDiffCostCents > 0 ? "+" : ""}${formatMoneyCents(c.netDiffCostCents)}`
                          : "—"}
                      </td>
                    )}
                    <td className="whitespace-nowrap px-4 py-2.5 text-right">
                      <button
                        type="button"
                        onClick={() => void openHistoryDetail(c.id)}
                        className="inline-flex items-center gap-1 rounded border border-slate-200 bg-white px-2.5 py-1 text-[11px] font-medium text-slate-700 hover:bg-slate-100"
                      >
                        <EyeIcon className="h-3.5 w-3.5" />
                        Ver
                      </button>
                    </td>
                  </tr>
                ))
              )}
            </tbody>
          </table>
        </div>
      </div>

      {/* Read-only detail modal */}
      {detailModal && (
        <div
          className="fixed inset-0 z-50 flex items-center justify-center bg-slate-900/50 p-4"
          onClick={(e) => {
            if (e.target === e.currentTarget) setDetailModal(null);
          }}
        >
          <div
            role="dialog"
            aria-modal="true"
            className="flex max-h-[85vh] w-full max-w-3xl flex-col rounded-xl border border-slate-200 bg-white shadow-xl"
          >
            <div className="flex items-start justify-between gap-3 border-b border-slate-200 px-5 py-4">
              <div>
                <h3 className="text-base font-semibold text-slate-900">
                  Detalle de conteo físico
                </h3>
                <p className="mt-0.5 text-xs text-slate-500">
                  Inicio: {formatUtcToLocalDateTime(detailModal.startedAt)}
                  {detailModal.closedAt
                    ? ` · Cierre: ${formatUtcToLocalDateTime(detailModal.closedAt)}`
                    : ""}
                  {detailModal.note ? ` · ${detailModal.note}` : ""}
                </p>
              </div>
              <button
                type="button"
                onClick={() => setDetailModal(null)}
                className="rounded-lg p-1.5 text-slate-500 hover:bg-slate-100"
              >
                <XMarkIcon className="h-5 w-5" />
              </button>
            </div>
            <div className="flex-1 overflow-y-auto p-4">
              <table className="min-w-full divide-y divide-slate-200 text-left text-xs">
                <thead className="bg-slate-50 text-[11px] font-semibold text-slate-600">
                  <tr>
                    <th className="px-3 py-2">Producto</th>
                    <th className="px-3 py-2">Lote</th>
                    <th className="px-3 py-2 text-right">Esperado</th>
                    <th className="px-3 py-2 text-right">Contado</th>
                    <th className="px-3 py-2 text-right">Diferencia</th>
                    {adminStatus.unlocked && (
                      <th className="px-3 py-2 text-right">Impacto</th>
                    )}
                  </tr>
                </thead>
                <tbody className="divide-y divide-slate-100">
                  {detailModal.items.map((it) => (
                    <tr key={it.id}>
                      <td className="px-3 py-2 font-medium text-slate-900">
                        {it.productName}
                      </td>
                      <td className="px-3 py-2 text-slate-600">
                        {it.expiryDate
                          ? `Vto ${isoDateToDisplay(it.expiryDate)}`
                          : "No perecedero"}
                      </td>
                      <td className="px-3 py-2 text-right text-slate-700">
                        {formatQty(
                          it.expectedQty,
                          it.unitScale,
                          it.unitSymbol,
                        )}
                      </td>
                      <td className="px-3 py-2 text-right font-semibold text-slate-900">
                        {formatQty(
                          it.countedQty,
                          it.unitScale,
                          it.unitSymbol,
                        )}
                      </td>
                      <td
                        className={`px-3 py-2 text-right font-semibold ${
                          it.diffQty > 0
                            ? "text-emerald-700"
                            : it.diffQty < 0
                              ? "text-red-700"
                              : "text-slate-400"
                        }`}
                      >
                        {formatSignedQty(
                          it.diffQty,
                          it.unitScale,
                          it.unitSymbol,
                        )}
                      </td>
                      {adminStatus.unlocked && (
                        <td className="px-3 py-2 text-right font-medium text-slate-700">
                          {it.diffCostCents !== undefined && it.diffQty !== 0
                            ? `${it.diffCostCents > 0 ? "+" : ""}${formatMoneyCents(it.diffCostCents)}`
                            : "—"}
                        </td>
                      )}
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          </div>
        </div>
      )}

      <ConfirmDialog
        open={confirmCancel}
        variant="warning"
        confirmTone="danger"
        title="¿Cancelar conteo físico?"
        description="Se descartarán las cantidades ingresadas y no se modificará ningún lote de stock."
        cancelLabel="Seguir contando"
        confirmLabel="Cancelar conteo"
        onCancel={() => setConfirmCancel(false)}
        onConfirm={() => void handleConfirmCancel()}
      />

      <ConfirmDialog
        open={confirmClose}
        variant="success"
        confirmTone="primary"
        title="¿Aplicar y cerrar conteo físico?"
        description={
          openCount
            ? `Se ajustarán ${openCount.itemsWithDiff} ${openCount.itemsWithDiff === 1 ? "lote con diferencia" : "lotes con diferencias"} contra el stock actual en vivo. Los movimientos quedarán registrados en auditoría.`
            : ""
        }
        cancelLabel="Volver"
        confirmLabel="Aplicar y cerrar"
        onCancel={() => setConfirmClose(false)}
        onConfirm={() => void handleConfirmClose()}
      />
    </div>
  );
}
