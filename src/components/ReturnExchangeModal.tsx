import { useEffect, useState } from "react";
import {
  MagnifyingGlassIcon,
  PlusIcon,
  TrashIcon,
  XMarkIcon,
} from "@heroicons/react/24/outline";
import {
  api,
  computeProportionalRefundCents,
  computeSaleLineTotalCents,
  formatCents,
  formatLocalTime,
  formatQty,
} from "../api/tauri";
import type {
  CreateSaleReturnInput,
  ProductSearch,
  ReturnDestination,
  ReturnReason,
  SaleDetail,
  SalePresentation,
  Scanner,
} from "../types/domain";

interface ReturnExchangeModalProps {
  saleId: string | null;
  scanners: Scanner[];
  onClose: () => void;
  onSubmit: (input: CreateSaleReturnInput) => Promise<void>;
}

interface ReturnSelection {
  selected: boolean;
  quantityBase: number;
  reason: ReturnReason;
  destination: ReturnDestination;
  refundCents: number;
}

interface ReplacementDraft {
  product: ProductSearch;
  presentation: SalePresentation;
  packCount: number;
  quantityBase: number;
  chargedPriceCents: number;
}

export function ReturnExchangeModal({
  saleId,
  scanners,
  onClose,
  onSubmit,
}: ReturnExchangeModalProps) {
  const [detail, setDetail] = useState<SaleDetail | null>(null);
  const [loading, setLoading] = useState(false);
  const [submitting, setSubmitting] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [scannerId, setScannerId] = useState("");
  const [note, setNote] = useState("");
  const [selections, setSelections] = useState<Record<string, ReturnSelection>>(
    {},
  );

  const [replacements, setReplacements] = useState<ReplacementDraft[]>([]);
  const [searchQuery, setSearchQuery] = useState("");
  const [searchResults, setSearchResults] = useState<ProductSearch[]>([]);
  const [selectedPresByProd, setSelectedPresByProd] = useState<
    Record<string, string>
  >({});

  useEffect(() => {
    if (!saleId) return;
    let cancelled = false;
    setLoading(true);
    setError(null);
    setNote("");
    setReplacements([]);
    setSearchQuery("");
    setSelectedPresByProd({});

    api
      .getSaleDetail(saleId)
      .then((res) => {
        if (cancelled) return;
        setDetail(res);
        setScannerId(res.scannerId || scanners[0]?.id || "");
        const initial: Record<string, ReturnSelection> = {};
        for (const item of res.items) {
          const pending = Math.max(0, item.quantity - item.returnedQuantity);
          initial[item.id] = {
            selected: false,
            quantityBase: pending > 0 ? pending : 0,
            reason: "EXCHANGE",
            destination: "RESTOCK",
            refundCents: computeProportionalRefundCents(
              pending,
              item.chargedPriceCents,
              item.unitsPerPack,
              item.unitScale,
            ),
          };
        }
        setSelections(initial);
      })
      .catch((err) => {
        if (!cancelled) setError(String(err));
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });

    return () => {
      cancelled = true;
    };
  }, [saleId, scanners]);

  useEffect(() => {
    if (!saleId) return;
    let cancelled = false;
    api
      .searchProductsForSale(searchQuery)
      .then((rows) => {
        if (!cancelled) setSearchResults(rows);
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [saleId, searchQuery]);

  if (!saleId) return null;

  const totalRefundCents = detail
    ? detail.items.reduce((sum, item) => {
        const sel = selections[item.id];
        return sel?.selected ? sum + sel.refundCents : sum;
      }, 0)
    : 0;

  const replacementTotalCents = replacements.reduce(
    (sum, r) =>
      sum +
      computeSaleLineTotalCents(
        r.packCount,
        r.quantityBase,
        r.chargedPriceCents,
        r.product.unitScale,
      ),
    0,
  );

  const netDiffCents = replacementTotalCents - totalRefundCents;

  function getSelectedPresForSearch(
    prod: ProductSearch,
  ): SalePresentation | null {
    if (prod.presentations.length === 0) return null;
    const chosenId = selectedPresByProd[prod.id];
    if (chosenId) {
      const found = prod.presentations.find((p) => p.id === chosenId);
      if (found) return found;
    }
    return prod.presentations.find((p) => p.isBase) ?? prod.presentations[0];
  }

  function addReplacementProduct(prod: ProductSearch, pres: SalePresentation) {
    if (pres.salePriceCents === null || prod.stockQuantity <= 0) return;
    const isWeight = prod.unitScale > 1;
    const unitBase = isWeight ? prod.unitScale : pres.unitsPerPack;
    if (prod.stockQuantity < unitBase) return;

    setReplacements((prev) => {
      const existing = prev.find((p) => p.presentation.id === pres.id);
      if (existing) {
        const nextBase = existing.quantityBase + unitBase;
        if (nextBase > prod.stockQuantity) return prev;
        return prev.map((p) =>
          p.presentation.id === pres.id
            ? {
                ...p,
                packCount: isWeight ? 1 : p.packCount + 1,
                quantityBase: nextBase,
              }
            : p,
        );
      }
      return [
        ...prev,
        {
          product: prod,
          presentation: pres,
          packCount: 1,
          quantityBase: unitBase,
          chargedPriceCents: pres.salePriceCents ?? 0,
        },
      ];
    });
  }

  async function handleConfirm(e: React.FormEvent) {
    e.preventDefault();
    if (!detail) return;
    const selectedItems = detail.items
      .filter((item) => selections[item.id]?.selected)
      .map((item) => {
        const sel = selections[item.id];
        return {
          saleItemId: item.id,
          quantity: sel.quantityBase,
          reason: sel.reason,
          destination: sel.destination,
          refundCents: sel.refundCents,
        };
      });

    if (selectedItems.length === 0) {
      setError("Marcá al menos un ítem de la venta para devolver o cambiar.");
      return;
    }

    setError(null);
    setSubmitting(true);
    try {
      await onSubmit({
        saleId: detail.id,
        scannerId,
        note: note.trim() || null,
        items: selectedItems,
        replacementItems: replacements.map((r) => ({
          productId: r.product.id,
          presentationId: r.presentation.id,
          packCount: r.product.unitScale > 1 ? null : r.packCount,
          quantity: r.quantityBase,
          chargedPriceCents: r.chargedPriceCents,
        })),
      });
      onClose();
    } catch (err) {
      setError(String(err));
    } finally {
      setSubmitting(false);
    }
  }

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-slate-900/50 p-4">
      <form
        onSubmit={handleConfirm}
        className="flex max-h-[90vh] w-full max-w-4xl flex-col rounded-xl bg-white shadow-xl"
      >
        <div className="flex items-center justify-between border-b border-slate-200 px-5 py-4">
          <div>
            <h3 className="text-base font-semibold text-slate-900">
              Devolución o cambio de venta
            </h3>
            {detail && (
              <p className="text-xs text-slate-500">
                Venta de las {formatLocalTime(detail.createdAt)} ·{" "}
                {detail.scannerName} · Total original{" "}
                {formatCents(detail.totalCents)}
              </p>
            )}
          </div>
          <button
            type="button"
            onClick={onClose}
            className="rounded-lg p-1.5 text-slate-500 hover:bg-slate-100 hover:text-slate-900"
          >
            <XMarkIcon className="h-5 w-5" />
          </button>
        </div>

        <div className="flex-1 space-y-5 overflow-y-auto px-5 py-4">
          {error && (
            <div className="rounded-lg border border-red-200 bg-red-50 px-3 py-2 text-xs font-medium text-red-700">
              {error}
            </div>
          )}

          {loading || !detail ? (
            <p className="py-8 text-center text-sm text-slate-500">
              Cargando detalle de la venta...
            </p>
          ) : (
            <>
              <div>
                <h4 className="mb-2 text-xs font-semibold tracking-wide text-slate-500 uppercase">
                  1. Productos a devolver de la venta
                </h4>
                <div className="divide-y divide-slate-200 rounded-lg border border-slate-200">
                  {detail.items.map((item) => {
                    const pending = Math.max(
                      0,
                      item.quantity - item.returnedQuantity,
                    );
                    const sel = selections[item.id];
                    if (!sel) return null;
                    const isPack =
                      item.unitScale <= 1 && item.unitsPerPack > 1;
                    const unitLabel = isPack
                      ? item.presentationName
                      : item.unitSymbol;

                    return (
                      <div
                        key={item.id}
                        className="flex flex-wrap items-center gap-3 p-3 text-xs"
                      >
                        <input
                          type="checkbox"
                          disabled={pending <= 0}
                          checked={sel.selected}
                          onChange={(e) =>
                            setSelections((prev) => ({
                              ...prev,
                              [item.id]: {
                                ...sel,
                                selected: e.target.checked,
                              },
                            }))
                          }
                          className="h-4 w-4 rounded border-slate-300 text-slate-900"
                        />

                        <div className="min-w-[180px] flex-1">
                          <p className="text-sm font-medium text-slate-900">
                            {item.productName}
                          </p>
                          <p className="text-slate-500">
                            Vendido:{" "}
                            {isPack
                              ? `${item.packCount} × ${item.presentationName} (${item.quantity} ${item.unitSymbol})`
                              : formatQty(
                                  item.quantity,
                                  item.unitScale,
                                  item.unitSymbol,
                                )}{" "}
                            · Pendiente:{" "}
                            {formatQty(
                              pending,
                              item.unitScale,
                              item.unitSymbol,
                            )}{" "}
                            · {formatCents(item.chargedPriceCents)}/{unitLabel}
                          </p>
                        </div>

                        {pending > 0 && (
                          <div className="flex flex-wrap items-center gap-2">
                            <input
                              type="number"
                              min={item.unitScale > 1 ? "0.001" : "1"}
                              max={
                                item.unitScale > 1
                                  ? pending / item.unitScale
                                  : pending
                              }
                              step={item.unitScale > 1 ? "0.1" : "1"}
                              value={
                                item.unitScale > 1
                                  ? sel.quantityBase / item.unitScale
                                  : sel.quantityBase
                              }
                              onChange={(e) => {
                                const raw = Number.parseFloat(e.target.value);
                                if (!Number.isFinite(raw) || raw <= 0) return;
                                const base = Math.min(
                                  pending,
                                  item.unitScale > 1
                                    ? Math.round(raw * item.unitScale)
                                    : Math.round(raw),
                                );
                                setSelections((prev) => ({
                                  ...prev,
                                  [item.id]: {
                                    ...sel,
                                    selected: true,
                                    quantityBase: base,
                                    refundCents: computeProportionalRefundCents(
                                      base,
                                      item.chargedPriceCents,
                                      item.unitsPerPack,
                                      item.unitScale,
                                    ),
                                  },
                                }));
                              }}
                              className="w-20 rounded-md border border-slate-300 px-2 py-1 text-right text-slate-900"
                            />

                            <select
                              value={sel.reason}
                              onChange={(e) =>
                                setSelections((prev) => ({
                                  ...prev,
                                  [item.id]: {
                                    ...sel,
                                    reason: e.target.value as ReturnReason,
                                  },
                                }))
                              }
                              className="rounded-md border border-slate-300 bg-white px-2 py-1 text-slate-900"
                            >
                              <option value="EXCHANGE">Cambio</option>
                              <option value="EXPIRED">Vencido</option>
                              <option value="DAMAGED">Dañado</option>
                              <option value="OTHER">Otro</option>
                            </select>

                            <select
                              value={sel.destination}
                              onChange={(e) =>
                                setSelections((prev) => ({
                                  ...prev,
                                  [item.id]: {
                                    ...sel,
                                    destination: e.target
                                      .value as ReturnDestination,
                                  },
                                }))
                              }
                              className="rounded-md border border-slate-300 bg-white px-2 py-1 text-slate-900"
                            >
                              <option value="RESTOCK">Vuelve al stock</option>
                              <option value="DISCARD">Descartar</option>
                            </select>
                          </div>
                        )}
                      </div>
                    );
                  })}
                </div>
              </div>

              <div className="grid grid-cols-1 gap-4 lg:grid-cols-2">
                <div className="space-y-2 rounded-lg border border-slate-200 p-3">
                  <h4 className="text-xs font-semibold tracking-wide text-slate-500 uppercase">
                    2. Producto nuevo si es cambio (opcional)
                  </h4>
                  <div className="relative">
                    <MagnifyingGlassIcon className="pointer-events-none absolute top-2 left-2.5 h-4 w-4 text-slate-400" />
                    <input
                      type="text"
                      value={searchQuery}
                      onChange={(e) => setSearchQuery(e.target.value)}
                      placeholder="Buscar o escanear reemplazo..."
                      className="w-full rounded-md border border-slate-300 py-1.5 pr-3 pl-8 text-xs focus:border-slate-500 focus:outline-none"
                    />
                  </div>
                  <div className="max-h-40 divide-y divide-slate-100 overflow-y-auto">
                    {searchResults.slice(0, 8).map((prod) => {
                      const pres = getSelectedPresForSearch(prod);
                      const isWeight = prod.unitScale > 1;
                      const minBase = isWeight
                        ? prod.unitScale
                        : pres?.unitsPerPack ?? 1;
                      const canAdd =
                        pres !== null &&
                        pres.salePriceCents !== null &&
                        prod.stockQuantity >= minBase;

                      return (
                        <div
                          key={prod.id}
                          className="flex items-center justify-between gap-2 py-1.5 text-xs"
                        >
                          <div className="min-w-0 flex-1 space-y-0.5">
                            <p className="truncate font-medium text-slate-800">
                              {prod.name}
                            </p>
                            <p className="text-slate-500">
                              {pres?.salePriceCents != null
                                ? formatCents(pres.salePriceCents)
                                : "Sin precio"}{" "}
                              · Stock:{" "}
                              {formatQty(
                                prod.stockQuantity,
                                prod.unitScale,
                                prod.unitSymbol,
                              )}
                            </p>
                            {prod.presentations.length > 1 && pres && (
                              <select
                                value={pres.id}
                                onChange={(e) =>
                                  setSelectedPresByProd((prev) => ({
                                    ...prev,
                                    [prod.id]: e.target.value,
                                  }))
                                }
                                className="rounded border border-slate-300 bg-slate-50 px-1.5 py-0.5 text-[10px] font-semibold text-slate-800"
                              >
                                {prod.presentations.map((pr) => (
                                  <option key={pr.id} value={pr.id}>
                                    {pr.name}
                                    {pr.unitsPerPack > 1
                                      ? ` (${pr.unitsPerPack})`
                                      : ""}
                                    {pr.salePriceCents !== null
                                      ? ` · ${formatCents(pr.salePriceCents)}`
                                      : " · Sin precio"}
                                  </option>
                                ))}
                              </select>
                            )}
                          </div>
                          <button
                            type="button"
                            disabled={!canAdd}
                            onClick={() =>
                              pres && addReplacementProduct(prod, pres)
                            }
                            className="inline-flex shrink-0 items-center gap-1 rounded-md border border-slate-200 px-2 py-1 font-medium text-slate-700 hover:bg-slate-100 disabled:opacity-40"
                          >
                            <PlusIcon className="h-3.5 w-3.5" />
                            Agregar
                          </button>
                        </div>
                      );
                    })}
                  </div>
                </div>

                <div className="flex flex-col justify-between space-y-3 rounded-lg border border-slate-200 p-3">
                  <div>
                    <h4 className="mb-2 text-xs font-semibold tracking-wide text-slate-500 uppercase">
                      Productos que se lleva en reemplazo
                    </h4>
                    {replacements.length === 0 ? (
                      <p className="py-4 text-center text-xs text-slate-400">
                        Solo devolución (sin producto de reemplazo).
                      </p>
                    ) : (
                      <div className="space-y-2">
                        {replacements.map((rep) => {
                          const isPack =
                            rep.product.unitScale <= 1 &&
                            rep.presentation.unitsPerPack > 1;
                          return (
                            <div
                              key={rep.presentation.id}
                              className="flex items-center justify-between gap-2 rounded-md bg-slate-50 px-2.5 py-1.5 text-xs"
                            >
                              <span className="truncate font-medium text-slate-800">
                                {isPack
                                  ? `${rep.packCount} × ${rep.presentation.name} ${rep.product.name}`
                                  : `${formatQty(
                                      rep.quantityBase,
                                      rep.product.unitScale,
                                      rep.product.unitSymbol,
                                    )} ${rep.product.name}`}
                              </span>
                              <div className="flex items-center gap-2">
                                <span className="font-semibold text-slate-900">
                                  {formatCents(
                                    computeSaleLineTotalCents(
                                      rep.packCount,
                                      rep.quantityBase,
                                      rep.chargedPriceCents,
                                      rep.product.unitScale,
                                    ),
                                  )}
                                </span>
                                <button
                                  type="button"
                                  onClick={() =>
                                    setReplacements((prev) =>
                                      prev.filter(
                                        (p) =>
                                          p.presentation.id !==
                                          rep.presentation.id,
                                      ),
                                    )
                                  }
                                  className="text-slate-400 hover:text-red-600"
                                >
                                  <TrashIcon className="h-4 w-4" />
                                </button>
                              </div>
                            </div>
                          );
                        })}
                      </div>
                    )}
                  </div>

                  <div className="space-y-2 border-t border-slate-200 pt-2 text-xs">
                    <div className="grid grid-cols-2 gap-2">
                      <div>
                        <label className="block font-medium text-slate-600">
                          Scanner que opera
                        </label>
                        <select
                          value={scannerId}
                          onChange={(e) => setScannerId(e.target.value)}
                          className="mt-1 w-full rounded-md border border-slate-300 bg-white px-2 py-1 text-slate-900"
                        >
                          {scanners.map((sc) => (
                            <option key={sc.id} value={sc.id}>
                              {sc.name}
                            </option>
                          ))}
                        </select>
                      </div>
                      <div>
                        <label className="block font-medium text-slate-600">
                          Nota (opcional)
                        </label>
                        <input
                          type="text"
                          value={note}
                          onChange={(e) => setNote(e.target.value)}
                          placeholder="Ej. Cambio por sabor"
                          className="mt-1 w-full rounded-md border border-slate-300 px-2 py-1 text-slate-900"
                        />
                      </div>
                    </div>
                  </div>
                </div>
              </div>
            </>
          )}
        </div>

        <div className="flex flex-wrap items-center justify-between gap-3 border-t border-slate-200 bg-slate-50 px-5 py-3.5">
          <div className="flex flex-wrap items-center gap-4 text-xs">
            <span>
              Devuelve:{" "}
              <strong className="text-slate-900">
                {formatCents(totalRefundCents)}
              </strong>
            </span>
            <span>
              Reemplazo:{" "}
              <strong className="text-slate-900">
                {formatCents(replacementTotalCents)}
              </strong>
            </span>
            <span
              className={`rounded-md px-2 py-1 font-semibold ${
                netDiffCents > 0
                  ? "bg-emerald-100 text-emerald-800"
                  : netDiffCents < 0
                    ? "bg-amber-100 text-amber-900"
                    : "bg-slate-200 text-slate-700"
              }`}
            >
              {netDiffCents > 0
                ? `Cliente abona ${formatCents(netDiffCents)}`
                : netDiffCents < 0
                  ? `Reintegrar ${formatCents(Math.abs(netDiffCents))}`
                  : "Saldo $0,00"}
            </span>
          </div>

          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={onClose}
              className="rounded-lg border border-slate-300 bg-white px-3.5 py-2 text-xs font-medium text-slate-700 hover:bg-slate-100"
            >
              Cancelar
            </button>
            <button
              type="submit"
              disabled={submitting || loading || !detail}
              className="rounded-lg bg-slate-900 px-4 py-2 text-xs font-semibold text-white hover:bg-slate-800 disabled:opacity-50"
            >
              {submitting ? "Registrando..." : "Confirmar devolución / cambio"}
            </button>
          </div>
        </div>
      </form>
    </div>
  );
}
