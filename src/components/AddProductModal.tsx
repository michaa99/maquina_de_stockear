import { useEffect, useState } from "react";
import {
  MagnifyingGlassIcon,
  PlusIcon,
  XMarkIcon,
} from "@heroicons/react/24/outline";
import { api, formatCents, formatQty, toLocalAssetUrl } from "../api/tauri";
import type { ProductSearch, SalePresentation } from "../types/domain";

interface AddProductModalProps {
  open: boolean;
  scannerName: string;
  onClose: () => void;
  onSelectProduct: (
    productId: string,
    quantity: number,
    presentationId: string,
  ) => Promise<void>;
}

function normBarcode(raw: string): string {
  const trimmed = raw.trim();
  if (!trimmed) return "";
  return trimmed.replace(/^0+/, "");
}

function resolveDefaultPresentation(
  product: ProductSearch,
  query: string,
): SalePresentation | null {
  if (product.presentations.length === 0) return null;
  const qTrim = query.trim();
  const qNorm = normBarcode(qTrim);
  if (qTrim) {
    const matchedByBarcode = product.presentations.find((pr) => {
      if (!pr.barcode) return false;
      const pt = pr.barcode.trim();
      return pt === qTrim || (qNorm !== "" && normBarcode(pt) === qNorm);
    });
    if (matchedByBarcode) return matchedByBarcode;
  }
  return (
    product.presentations.find((pr) => pr.isBase) ?? product.presentations[0]
  );
}

export function AddProductModal({
  open,
  scannerName,
  onClose,
  onSelectProduct,
}: AddProductModalProps) {
  const [query, setQuery] = useState("");
  const [products, setProducts] = useState<ProductSearch[]>([]);
  const [quantities, setQuantities] = useState<Record<string, string>>({});
  const [selectedPresByProduct, setSelectedPresByProduct] = useState<
    Record<string, string>
  >({});
  const [loading, setLoading] = useState(false);
  const [submittingId, setSubmittingId] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [brokenImgIds, setBrokenImgIds] = useState<Record<string, boolean>>({});

  useEffect(() => {
    if (!open) return;
    let cancelled = false;
    setLoading(true);
    setError(null);

    api
      .searchProductsForSale(query)
      .then((rows) => {
        if (cancelled) return;
        setProducts(rows);
      })
      .catch((err) => {
        if (cancelled) return;
        setError(String(err));
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });

    return () => {
      cancelled = true;
    };
  }, [open, query]);

  if (!open) return null;

  function getQtyInput(product: ProductSearch): string {
    return quantities[product.id] ?? "1";
  }

  function getSelectedPres(product: ProductSearch): SalePresentation | null {
    const chosenId = selectedPresByProduct[product.id];
    if (chosenId) {
      const found = product.presentations.find((p) => p.id === chosenId);
      if (found) return found;
    }
    return resolveDefaultPresentation(product, query);
  }

  async function handleAdd(product: ProductSearch) {
    const pres = getSelectedPres(product);
    if (!pres) {
      setError("El producto no tiene una presentación activa.");
      return;
    }
    const raw = Number.parseFloat(getQtyInput(product).replace(",", "."));
    if (!Number.isFinite(raw) || raw <= 0) {
      setError("Ingresá una cantidad mayor a cero.");
      return;
    }

    const count =
      product.unitScale <= 1
        ? Math.round(raw)
        : Math.round(raw * product.unitScale);

    if (count <= 0) {
      setError("La cantidad ingresada es demasiado pequeña.");
      return;
    }

    setError(null);
    setSubmittingId(product.id);
    try {
      await onSelectProduct(product.id, count, pres.id);
      onClose();
    } catch (err) {
      setError(String(err));
    } finally {
      setSubmittingId(null);
    }
  }

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-slate-900/50 p-4">
      <div className="flex max-h-[85vh] w-full max-w-2xl flex-col rounded-xl bg-white shadow-xl">
        <div className="flex items-center justify-between border-b border-slate-200 px-5 py-4">
          <div>
            <h3 className="text-base font-semibold text-slate-900">
              Agregar producto a {scannerName}
            </h3>
            <p className="text-xs text-slate-500">
              Buscá por nombre, marca, código de unidad/caja o SKU
            </p>
          </div>
          <button
            type="button"
            onClick={onClose}
            className="rounded-lg p-1.5 text-slate-500 hover:bg-slate-100 hover:text-slate-900"
          >
            <XMarkIcon className="h-5 w-5" />
          </button>
        </div>

        <div className="border-b border-slate-200 px-5 py-3">
          <div className="relative">
            <MagnifyingGlassIcon className="pointer-events-none absolute top-2.5 left-3 h-4 w-4 text-slate-400" />
            <input
              type="text"
              autoFocus
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder="Ej: Leche, 7791234..., QUE-KG..."
              className="w-full rounded-lg border border-slate-300 py-2 pr-3 pl-9 text-sm text-slate-900 placeholder:text-slate-400 focus:border-slate-500 focus:outline-none"
            />
          </div>
          {error && (
            <p className="mt-2 rounded-md bg-red-50 px-3 py-1.5 text-xs font-medium text-red-700">
              {error}
            </p>
          )}
        </div>

        <div className="flex-1 divide-y divide-slate-100 overflow-y-auto px-5 py-2">
          {loading ? (
            <p className="py-8 text-center text-sm text-slate-500">
              Buscando productos...
            </p>
          ) : products.length === 0 ? (
            <p className="py-8 text-center text-sm text-slate-500">
              No se encontraron productos activos.
            </p>
          ) : (
            products.map((product) => {
              const pres = getSelectedPres(product);
              const presPrice = pres?.salePriceCents ?? null;
              const isWeight = product.unitScale > 1;
              const parsedQty = Number.parseFloat(
                getQtyInput(product).replace(",", "."),
              );
              const requiredBase =
                Number.isFinite(parsedQty) && parsedQty > 0
                  ? isWeight
                    ? Math.round(parsedQty * product.unitScale)
                    : Math.round(parsedQty) * (pres?.unitsPerPack ?? 1)
                  : isWeight
                    ? product.unitScale
                    : pres?.unitsPerPack ?? 1;
              const hasEnoughStock =
                product.stockQuantity > 0 &&
                requiredBase <= product.stockQuantity;
              const disabled =
                !pres ||
                presPrice === null ||
                !hasEnoughStock ||
                submittingId === product.id;
              const priceLabel =
                !isWeight && pres && pres.unitsPerPack > 1
                  ? pres.name
                  : product.unitSymbol;
              const imgUrl = !brokenImgIds[product.id]
                ? toLocalAssetUrl(product.imagePreviewPath)
                : null;

              return (
                <div
                  key={product.id}
                  className="flex flex-wrap items-center justify-between gap-3 py-3"
                >
                  <div className="flex min-w-0 flex-1 items-center gap-2.5">
                    {imgUrl && (
                      <div className="flex h-12 w-12 shrink-0 items-center justify-center overflow-hidden rounded-lg border border-slate-200 bg-slate-50 p-0.5">
                        <img
                          src={imgUrl}
                          alt={product.name}
                          onError={() =>
                            setBrokenImgIds((prev) => ({
                              ...prev,
                              [product.id]: true,
                            }))
                          }
                          className="h-full w-full object-contain"
                        />
                      </div>
                    )}
                    <div className="min-w-0 flex-1 space-y-1">
                    <div className="flex flex-wrap items-center gap-2">
                      <p className="truncate text-sm font-medium text-slate-900">
                        {product.name}
                      </p>
                      {product.brand && (
                        <span className="text-xs text-slate-400">
                          {product.brand}
                        </span>
                      )}
                    </div>
                    <p className="text-xs text-slate-500">
                      {product.barcode
                        ? `Cód: ${product.barcode}`
                        : "Sin cód. unidad"}
                      {product.sku ? ` · SKU: ${product.sku}` : ""}
                      {" · "}
                      Stock:{" "}
                      <span
                        className={
                          hasEnoughStock
                            ? "font-medium text-slate-700"
                            : "font-semibold text-red-600"
                        }
                      >
                        {formatQty(
                          product.stockQuantity,
                          product.unitScale,
                          product.unitSymbol,
                        )}
                      </span>
                    </p>
                    {product.presentations.length > 1 && pres && (
                      <div className="pt-0.5">
                        <select
                          value={pres.id}
                          onChange={(e) =>
                            setSelectedPresByProduct((prev) => ({
                              ...prev,
                              [product.id]: e.target.value,
                            }))
                          }
                          className="rounded-md border border-slate-300 bg-slate-50 px-2 py-1 text-[11px] font-semibold text-slate-800 focus:border-slate-600 focus:outline-none"
                        >
                          {product.presentations.map((pr) => (
                            <option key={pr.id} value={pr.id}>
                              {pr.name}
                              {pr.unitsPerPack > 1
                                ? ` (${pr.unitsPerPack} ${product.unitSymbol})`
                                : ""}
                              {pr.salePriceCents !== null
                                ? ` · ${formatCents(pr.salePriceCents)}`
                                : " · Sin precio"}
                            </option>
                          ))}
                        </select>
                      </div>
                    )}
                    </div>
                  </div>

                  <div className="flex items-center gap-2">
                    <span className="text-sm font-semibold text-slate-900">
                      {presPrice !== null
                        ? `${formatCents(presPrice)}/${priceLabel}`
                        : "Sin precio"}
                    </span>

                    <div className="flex items-center gap-1">
                      <input
                        type="number"
                        min={isWeight ? "0.001" : "1"}
                        step={isWeight ? "0.1" : "1"}
                        value={getQtyInput(product)}
                        onChange={(e) =>
                          setQuantities((prev) => ({
                            ...prev,
                            [product.id]: e.target.value,
                          }))
                        }
                        className="w-20 rounded-md border border-slate-300 px-2 py-1.5 text-right text-xs text-slate-900 focus:border-slate-500 focus:outline-none"
                      />
                      <span className="text-xs text-slate-500">
                        {isWeight
                          ? product.unitSymbol
                          : pres && pres.unitsPerPack > 1
                            ? "cj"
                            : product.unitSymbol}
                      </span>
                    </div>

                    <button
                      type="button"
                      disabled={disabled}
                      onClick={() => void handleAdd(product)}
                      className="inline-flex items-center gap-1 rounded-lg bg-slate-900 px-3 py-1.5 text-xs font-medium text-white hover:bg-slate-800 disabled:cursor-not-allowed disabled:opacity-40"
                    >
                      <PlusIcon className="h-4 w-4" />
                      Agregar
                    </button>
                  </div>
                </div>
              );
            })
          )}
        </div>
      </div>
    </div>
  );
}
