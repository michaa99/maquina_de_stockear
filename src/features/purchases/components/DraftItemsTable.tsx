import { useEffect, useRef } from "react";
import {
  PencilSquareIcon,
  PhotoIcon,
  TrashIcon,
} from "@heroicons/react/24/outline";
import { formatCents, formatQty } from "../../../api/tauri";
import {
  toLocalAssetUrl,
  type DraftPurchaseItemDto,
} from "../api/purchasesApi";
import {
  formatMoneyCents,
  isoDateToDisplay,
  unitCostMcentsToSaleUnitCents,
} from "../utils/expiryDate";
import { formatBpsPercent } from "../utils/purchaseLineCost";

interface DraftItemsTableProps {
  items: DraftPurchaseItemDto[];
  busyItemId: string | null;
  editingItemId?: string | null;
  onEdit: (item: DraftPurchaseItemDto) => void;
  onRemove: (itemId: string) => Promise<void>;
}

export function DraftItemsTable({
  items,
  busyItemId,
  editingItemId = null,
  onEdit,
  onRemove,
}: DraftItemsTableProps) {
  const rowRefs = useRef<Record<string, HTMLTableRowElement | null>>({});

  useEffect(() => {
    if (!editingItemId) return;
    const row = rowRefs.current[editingItemId];
    if (row && typeof row.scrollIntoView === "function") {
      row.scrollIntoView({ behavior: "smooth", block: "center" });
    }
  }, [editingItemId]);

  if (items.length === 0) {
    return (
      <div className="rounded-xl border border-dashed border-slate-300 bg-white px-4 py-10 text-center">
        <p className="text-sm font-medium text-slate-700">
          Todavía no cargaste productos en este ingreso
        </p>
        <p className="mt-1 text-xs text-slate-500">
          Escaneá un código de barras o usá el campo de arriba para buscar en el
          catálogo y agregar la primera línea.
        </p>
      </div>
    );
  }

  return (
    <div className="overflow-x-auto rounded-xl border border-slate-200 bg-white shadow-xs">
      <table className="min-w-full divide-y divide-slate-200 text-left text-xs">
        <thead className="bg-slate-50 text-slate-600">
          <tr>
            <th className="px-4 py-2.5 font-semibold">Producto</th>
            <th className="px-4 py-2.5 font-semibold">Cantidad</th>
            <th className="px-4 py-2.5 text-right font-semibold">Costo u.</th>
            <th className="px-4 py-2.5 font-semibold">Vencimiento</th>
            <th className="px-4 py-2.5 text-right font-semibold">Subtotal</th>
            <th className="px-4 py-2.5 text-right font-semibold">Acciones</th>
          </tr>
        </thead>
        <tbody className="divide-y divide-slate-100">
          {items.map((item) => {
            const imgUrl = toLocalAssetUrl(item.imagePreviewPath);
            const isBusy = busyItemId === item.id;
            const isEditing = editingItemId === item.id;
            const unitEquivCents =
              item.unitsPerPack > 1
                ? unitCostMcentsToSaleUnitCents(item.unitCostMcents, 1, 1)
                : null;

            return (
              <tr
                key={item.id}
                ref={(el) => {
                  rowRefs.current[item.id] = el;
                }}
                onClick={() => {
                  if (!isBusy) onEdit(item);
                }}
                className={
                  isBusy
                    ? "opacity-60"
                    : isEditing
                      ? "cursor-pointer bg-sky-50 ring-2 ring-inset ring-sky-400"
                      : "cursor-pointer hover:bg-slate-50/70"
                }
              >
                <td className="px-4 py-2.5">
                  <div className="flex items-center gap-3">
                    <div className="flex h-10 w-10 shrink-0 items-center justify-center overflow-hidden rounded-lg border border-slate-200 bg-slate-50">
                      {imgUrl ? (
                        <img
                          src={imgUrl}
                          alt={item.productName}
                          className="h-full w-full object-contain"
                        />
                      ) : (
                        <PhotoIcon className="h-5 w-5 text-slate-400" />
                      )}
                    </div>
                    <div className="min-w-0">
                      <div className="flex flex-wrap items-center gap-1.5">
                        <span className="truncate font-semibold text-slate-900">
                          {item.productName}
                        </span>
                        <span
                          className={`rounded-full px-2 py-0.5 text-[10px] font-semibold ${
                            item.isNewProduct
                              ? "bg-amber-100 text-amber-900"
                              : "bg-emerald-100 text-emerald-800"
                          }`}
                        >
                          {item.isNewProduct ? "Nuevo" : "Existente"}
                        </span>
                        {item.isNewPresentation && !item.isNewProduct && (
                          <span className="rounded-full bg-sky-100 px-2 py-0.5 text-[10px] font-semibold text-sky-800">
                            Nueva pres.
                          </span>
                        )}
                        {isEditing && (
                          <span className="rounded-full bg-sky-600 px-2 py-0.5 text-[10px] font-semibold text-white">
                            Editando
                          </span>
                        )}
                      </div>
                      <p className="font-mono text-[11px] text-slate-400">
                        {item.barcode} · {item.presentationName}
                        {item.unitsPerPack > 1
                          ? ` (${item.unitsPerPack} ${item.unitSymbol})`
                          : ""}
                      </p>
                    </div>
                  </div>
                </td>

                <td className="whitespace-nowrap px-4 py-2.5 font-medium text-slate-800">
                  {item.unitScale > 1 ? (
                    formatQty(item.quantityBase, item.unitScale, item.unitSymbol)
                  ) : item.unitsPerPack > 1 ? (
                    <div>
                      <span>
                        {item.packCount} × {item.presentationName}
                      </span>
                      <span className="ml-1 text-[11px] text-slate-500">
                        ({item.quantityBase} {item.unitSymbol})
                      </span>
                    </div>
                  ) : (
                    <span>
                      {item.packCount} × {item.presentationName}
                    </span>
                  )}
                </td>

                <td className="whitespace-nowrap px-4 py-2.5 text-right text-slate-700">
                  <div>
                    {formatCents(item.packCostCents)}/
                    {item.unitScale > 1
                      ? item.unitSymbol
                      : item.unitsPerPack > 1
                        ? item.presentationName
                        : item.unitSymbol}
                  </div>
                  {unitEquivCents !== null && (
                    <div className="text-[11px] text-slate-400">
                      {formatMoneyCents(unitEquivCents)} c/u
                    </div>
                  )}
                  {(item.discountBps > 0 || item.ivaBps > 0) && (
                    <div className="mt-0.5 flex flex-wrap justify-end gap-1">
                      {item.discountBps > 0 && (
                        <span className="rounded-full bg-emerald-100 px-1.5 py-0.5 text-[10px] font-semibold text-emerald-800">
                          -{formatBpsPercent(item.discountBps)}
                        </span>
                      )}
                      {item.ivaBps > 0 && (
                        <span className="rounded-full bg-amber-100 px-1.5 py-0.5 text-[10px] font-semibold text-amber-900">
                          +{formatBpsPercent(item.ivaBps)} IVA
                        </span>
                      )}
                    </div>
                  )}
                </td>

                <td className="whitespace-nowrap px-4 py-2.5 text-slate-700">
                  {item.expiryDate ? isoDateToDisplay(item.expiryDate) : "—"}
                </td>

                <td className="whitespace-nowrap px-4 py-2.5 text-right text-sm font-semibold text-slate-900">
                  {formatCents(item.lineTotalCents)}
                </td>

                <td className="whitespace-nowrap px-4 py-2.5 text-right">
                  <div className="inline-flex items-center gap-1">
                    <button
                      type="button"
                      disabled={isBusy}
                      onClick={(e) => {
                        e.stopPropagation();
                        onEdit(item);
                      }}
                      className="inline-flex items-center gap-1 rounded-md border border-slate-200 bg-white px-2 py-1 text-xs font-medium text-slate-700 hover:bg-slate-100 disabled:opacity-40"
                    >
                      <PencilSquareIcon className="h-3.5 w-3.5" />
                      Editar
                    </button>
                    <button
                      type="button"
                      disabled={isBusy}
                      onClick={(e) => {
                        e.stopPropagation();
                        void onRemove(item.id);
                      }}
                      className="inline-flex items-center gap-1 rounded-md border border-red-200 bg-white px-2 py-1 text-xs font-medium text-red-700 hover:bg-red-50 disabled:opacity-40"
                    >
                      <TrashIcon className="h-3.5 w-3.5" />
                      Quitar
                    </button>
                  </div>
                </td>
              </tr>
            );
          })}
        </tbody>
      </table>
    </div>
  );
}
