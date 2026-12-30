import { useEffect } from "react";
import {
  PencilSquareIcon,
  PhotoIcon,
  PlusIcon,
  XMarkIcon,
} from "@heroicons/react/24/outline";
import { formatCents, formatQty } from "../../../api/tauri";
import {
  toLocalAssetUrl,
  type DraftPurchaseItemDto,
} from "../api/purchasesApi";
import { isoDateToDisplay } from "../utils/expiryDate";

interface DraftMatchPickerModalProps {
  open: boolean;
  scannedBarcode: string;
  items: DraftPurchaseItemDto[];
  onSelectEdit: (item: DraftPurchaseItemDto) => void;
  onCreateNewLine: () => void;
  onClose: () => void;
}

export function DraftMatchPickerModal({
  open,
  scannedBarcode,
  items,
  onSelectEdit,
  onCreateNewLine,
  onClose,
}: DraftMatchPickerModalProps) {
  useEffect(() => {
    if (!open) return;
    function handleKeyDown(e: KeyboardEvent) {
      if (e.key === "Escape") {
        e.preventDefault();
        onClose();
      }
    }
    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, [open, onClose]);

  if (!open || items.length === 0) return null;

  const first = items[0];
  const imgUrl = toLocalAssetUrl(first.imagePreviewPath);

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-slate-900/50 p-4">
      <div className="flex max-h-[85vh] w-full max-w-xl flex-col rounded-xl bg-white shadow-xl">
        <div className="flex items-start justify-between gap-3 border-b border-slate-200 px-5 py-4">
          <div className="flex items-center gap-3">
            <div className="flex h-12 w-12 shrink-0 items-center justify-center overflow-hidden rounded-lg border border-slate-200 bg-slate-50">
              {imgUrl ? (
                <img
                  src={imgUrl}
                  alt={first.productName}
                  className="h-full w-full object-contain"
                />
              ) : (
                <PhotoIcon className="h-6 w-6 text-slate-400" />
              )}
            </div>
            <div>
              <div className="flex flex-wrap items-center gap-2">
                <h3 className="text-base font-semibold text-slate-900">
                  {first.productName}
                </h3>
                <span
                  className={`rounded-full px-2 py-0.5 text-[11px] font-semibold ${
                    first.isNewProduct
                      ? "bg-amber-100 text-amber-900"
                      : "bg-emerald-100 text-emerald-800"
                  }`}
                >
                  {first.isNewProduct ? "Producto nuevo" : "Producto existente"}
                </span>
              </div>
              <p className="mt-0.5 font-mono text-xs text-slate-500">
                Código escaneado: {scannedBarcode}
              </p>
              <p className="mt-1 text-xs text-slate-600">
                Este producto ya tiene {items.length} líneas en el borrador.
                Elegí cuál editar o agregá una nueva línea.
              </p>
            </div>
          </div>

          <button
            type="button"
            onClick={onClose}
            className="rounded-lg p-1.5 text-slate-500 hover:bg-slate-100 hover:text-slate-900"
          >
            <XMarkIcon className="h-5 w-5" />
          </button>
        </div>

        <div className="flex-1 space-y-2 overflow-y-auto px-5 py-4">
          {items.map((item) => (
            <button
              key={item.id}
              type="button"
              onClick={() => onSelectEdit(item)}
              className="flex w-full items-center justify-between gap-3 rounded-lg border border-slate-200 bg-white px-3.5 py-2.5 text-left transition hover:border-slate-400 hover:bg-slate-50"
            >
              <div className="min-w-0 space-y-0.5">
                <div className="flex flex-wrap items-center gap-2 text-xs font-semibold text-slate-900">
                  <span>
                    {item.presentationName}
                    {item.unitsPerPack > 1
                      ? ` (${item.unitsPerPack} ${item.unitSymbol})`
                      : ""}
                  </span>
                  <span className="text-slate-300">·</span>
                  <span>
                    {item.unitScale > 1
                      ? formatQty(
                          item.quantityBase,
                          item.unitScale,
                          item.unitSymbol,
                        )
                      : item.unitsPerPack > 1
                        ? `${item.packCount} × ${item.presentationName} (${item.quantityBase} ${item.unitSymbol})`
                        : `${item.packCount} ${item.unitSymbol}`}
                  </span>
                </div>
                <div className="flex flex-wrap items-center gap-2 text-[11px] text-slate-500">
                  <span>
                    Costo: {formatCents(item.packCostCents)}/
                    {item.unitScale > 1
                      ? item.unitSymbol
                      : item.unitsPerPack > 1
                        ? item.presentationName
                        : item.unitSymbol}
                  </span>
                  <span>·</span>
                  <span>
                    Vencimiento:{" "}
                    {item.expiryDate
                      ? isoDateToDisplay(item.expiryDate)
                      : "Sin vencimiento"}
                  </span>
                </div>
              </div>

              <div className="flex shrink-0 items-center gap-3">
                <span className="text-sm font-semibold text-slate-900">
                  {formatCents(item.lineTotalCents)}
                </span>
                <span className="inline-flex items-center gap-1 rounded-md border border-slate-300 bg-white px-2.5 py-1 text-xs font-medium text-slate-700">
                  <PencilSquareIcon className="h-3.5 w-3.5" />
                  Editar
                </span>
              </div>
            </button>
          ))}
        </div>

        <div className="flex items-center justify-end gap-2 border-t border-slate-200 bg-slate-50 px-5 py-3.5">
          <button
            type="button"
            onClick={onClose}
            className="rounded-lg border border-slate-300 bg-white px-3.5 py-2 text-xs font-medium text-slate-700 hover:bg-slate-100"
          >
            Cancelar
          </button>
          <button
            type="button"
            onClick={onCreateNewLine}
            className="inline-flex items-center gap-1.5 rounded-lg bg-slate-900 px-4 py-2 text-xs font-semibold text-white hover:bg-slate-800"
          >
            <PlusIcon className="h-4 w-4" />
            Nueva línea
          </button>
        </div>
      </div>
    </div>
  );
}
