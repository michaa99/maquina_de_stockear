import { useState } from "react";
import {
  CheckCircleIcon,
  LinkIcon,
  MinusIcon,
  PencilSquareIcon,
  PlusIcon,
  QrCodeIcon,
  TrashIcon,
  XMarkIcon,
} from "@heroicons/react/24/outline";
import { formatCents, formatQty, toLocalAssetUrl } from "../api/tauri";
import type { ActiveCart } from "../types/domain";
import { AddProductModal } from "./AddProductModal";

interface ScannerCartsSectionProps {
  carts: ActiveCart[];
  busyScannerId: string | null;
  onScanBarcode: (scannerId: string, barcode: string) => Promise<void>;
  onAddProduct: (
    scannerId: string,
    productId: string,
    quantity: number,
    presentationId: string,
  ) => Promise<void>;
  onUpdateItem: (
    scannerId: string,
    productId: string,
    presentationId: string,
    quantity: number,
    chargedPriceCents?: number | null,
  ) => Promise<void>;
  onChangeItemPresentation: (
    scannerId: string,
    fromPresentationId: string,
    toPresentationId: string,
  ) => Promise<void>;
  onRemoveItem: (
    scannerId: string,
    productId: string,
    presentationId: string,
  ) => Promise<void>;
  onCancelCart: (scannerId: string) => Promise<void>;
  onCheckoutCart: (scannerId: string) => Promise<void>;
  onOpenLinkScanner: () => void;
  onUnlinkScanner: (scannerId: string) => Promise<void>;
}

export function ScannerCartsSection({
  carts,
  busyScannerId,
  onScanBarcode,
  onAddProduct,
  onUpdateItem,
  onChangeItemPresentation,
  onRemoveItem,
  onCancelCart,
  onCheckoutCart,
  onOpenLinkScanner,
  onUnlinkScanner,
}: ScannerCartsSectionProps) {
  const [barcodeInputs, setBarcodeInputs] = useState<Record<string, string>>(
    {},
  );
  const [addModalScanner, setAddModalScanner] = useState<{
    id: string;
    name: string;
  } | null>(null);
  const [showDisconnected, setShowDisconnected] = useState(false);
  const [brokenImgIds, setBrokenImgIds] = useState<Record<string, boolean>>({});
  const [editingPriceKey, setEditingPriceKey] = useState<string | null>(null);
  const [priceDraft, setPriceDraft] = useState("");

  const connectedCount = carts.filter((c) => c.connected).length;
  const activeOrOpenCarts = carts.filter(
    (c) => c.connected || c.items.length > 0,
  );
  const disconnectedEmptyCarts = carts.filter(
    (c) => !c.connected && c.items.length === 0,
  );

  const shouldShowDisconnected =
    showDisconnected || activeOrOpenCarts.length === 0;
  const visibleCarts = shouldShowDisconnected ? carts : activeOrOpenCarts;

  async function handleBarcodeSubmit(
    e: React.FormEvent,
    scannerId: string,
  ) {
    e.preventDefault();
    const code = (barcodeInputs[scannerId] ?? "").trim();
    if (!code) return;
    await onScanBarcode(scannerId, code);
    setBarcodeInputs((prev) => ({ ...prev, [scannerId]: "" }));
  }

  function startEditPrice(key: string, currentCents: number) {
    setEditingPriceKey(key);
    setPriceDraft((currentCents / 100).toFixed(2));
  }

  function commitEditPrice(
    scannerId: string,
    productId: string,
    presentationId: string,
    count: number,
    currentCents: number,
  ) {
    const normalized = priceDraft.trim().replace(",", ".");
    const pesos = Number.parseFloat(normalized);
    setEditingPriceKey(null);
    if (!Number.isFinite(pesos) || pesos < 0) return;
    const nextCents = Math.round(pesos * 100);
    if (nextCents === currentCents) return;
    void onUpdateItem(scannerId, productId, presentationId, count, nextCents);
  }

  return (
    <section className="space-y-3">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div>
          <div className="flex items-center gap-2">
            <h2 className="text-base font-semibold text-slate-900">
              Scanners activos
            </h2>
            <span
              className={`rounded-full px-2 py-0.5 text-xs font-medium ${
                connectedCount > 0
                  ? "bg-emerald-100 text-emerald-800"
                  : "bg-slate-100 text-slate-600"
              }`}
            >
              {connectedCount}{" "}
              {connectedCount === 1 ? "conectado" : "conectados"}
            </span>
          </div>
          <p className="text-xs text-slate-500">
            Cada scanner USB conectado tiene su carrito en paralelo. Escaneá
            directamente o usá los botones.
          </p>
        </div>

        <div className="flex items-center gap-2">
          {disconnectedEmptyCarts.length > 0 && activeOrOpenCarts.length > 0 && (
            <button
              type="button"
              onClick={() => setShowDisconnected((v) => !v)}
              className="rounded-lg border border-slate-200 bg-white px-2.5 py-1.5 text-xs font-medium text-slate-600 hover:bg-slate-100"
            >
              {showDisconnected
                ? "Ocultar desconectados"
                : `Mostrar desconectados (${disconnectedEmptyCarts.length})`}
            </button>
          )}
          <button
            type="button"
            onClick={onOpenLinkScanner}
            className="inline-flex items-center gap-1.5 rounded-lg bg-slate-900 px-3 py-1.5 text-xs font-semibold text-white shadow-xs hover:bg-slate-800"
          >
            <LinkIcon className="h-4 w-4" />
            Vincular scanner USB
          </button>
        </div>
      </div>

      {visibleCarts.length === 0 ? (
        <div className="rounded-xl border border-dashed border-slate-300 bg-white p-6 text-center">
          <p className="text-sm font-medium text-slate-700">
            No hay scanners vinculados o conectados todavía
          </p>
          <p className="mt-1 text-xs text-slate-500">
            Conectá tu scanner USB y tocá{" "}
            <strong className="text-slate-700">Vincular scanner USB</strong>{" "}
            para registrarlo escaneando un código o eligiéndolo de la lista.
          </p>
        </div>
      ) : (
        <div className="grid grid-cols-1 gap-4 lg:grid-cols-2">
          {visibleCarts.map((cart) => {
            const isBusy = busyScannerId === cart.scannerId;
            const hasItems = cart.items.length > 0;

            return (
              <div
                key={cart.scannerId}
                className={`flex flex-col rounded-xl border bg-white shadow-xs ${
                  cart.connected
                    ? "border-slate-200"
                    : "border-amber-200 bg-amber-50/20"
                }`}
              >
                <div className="flex items-center justify-between gap-3 border-b border-slate-200 px-4 py-3">
                  <div className="flex min-w-0 flex-1 flex-wrap items-center gap-2">
                    <span
                      className={`h-2.5 w-2.5 shrink-0 rounded-full ${
                        cart.connected
                          ? hasItems
                            ? "bg-emerald-500"
                            : "bg-emerald-400"
                          : "bg-amber-400"
                      }`}
                    />
                    <h3
                      className="truncate text-sm font-semibold text-slate-900"
                      title={cart.scannerCode}
                    >
                      {cart.scannerName}
                    </h3>
                    {cart.connected ? (
                      <span className="rounded-full bg-emerald-50 px-2 py-0.5 text-[11px] font-medium text-emerald-700">
                        Conectado
                      </span>
                    ) : (
                      <span className="rounded-full bg-amber-100 px-2 py-0.5 text-[11px] font-medium text-amber-800">
                        {hasItems
                          ? "Desconectado · carrito abierto"
                          : "Desconectado"}
                      </span>
                    )}
                    {hasItems && (
                      <span className="rounded-full bg-slate-100 px-2 py-0.5 text-[11px] font-medium text-slate-600">
                        {cart.items.length}{" "}
                        {cart.items.length === 1 ? "ítem" : "ítems"}
                      </span>
                    )}
                  </div>

                  <div className="flex shrink-0 items-center gap-2.5">
                    <div className="text-right">
                      <p className="text-[10px] font-medium tracking-wide text-slate-400 uppercase">
                        Total
                      </p>
                      <p className="text-lg leading-tight font-bold tabular-nums text-slate-900">
                        {formatCents(cart.totalCents)}
                      </p>
                    </div>
                    {!hasItems && (
                      <button
                        type="button"
                        disabled={isBusy}
                        onClick={() => onUnlinkScanner(cart.scannerId)}
                        title="Desvincular scanner"
                        className="rounded-md p-1.5 text-slate-400 hover:bg-red-50 hover:text-red-600 disabled:opacity-40"
                      >
                        <TrashIcon className="h-4 w-4" />
                      </button>
                    )}
                  </div>
                </div>

                <form
                  onSubmit={(e) => handleBarcodeSubmit(e, cart.scannerId)}
                  className="flex items-center gap-2 border-b border-slate-100 bg-slate-50/70 px-4 py-2.5"
                >
                  <div className="relative flex-1">
                    <QrCodeIcon className="pointer-events-none absolute top-2 left-2.5 h-4 w-4 text-slate-400" />
                    <input
                      type="text"
                      value={barcodeInputs[cart.scannerId] ?? ""}
                      onChange={(e) =>
                        setBarcodeInputs((prev) => ({
                          ...prev,
                          [cart.scannerId]: e.target.value,
                        }))
                      }
                      placeholder="Escanear o escribir código / SKU..."
                      className="w-full rounded-lg border border-slate-300 bg-white py-1.5 pr-3 pl-8 text-xs text-slate-900 placeholder:text-slate-400 focus:border-slate-500 focus:outline-none"
                    />
                  </div>
                  <button
                    type="button"
                    onClick={() =>
                      setAddModalScanner({
                        id: cart.scannerId,
                        name: cart.scannerName,
                      })
                    }
                    className="inline-flex shrink-0 items-center gap-1 rounded-lg border border-slate-300 bg-white px-2.5 py-1.5 text-xs font-medium text-slate-700 hover:bg-slate-100"
                  >
                    <PlusIcon className="h-4 w-4" />
                    Agregar
                  </button>
                </form>

                <div className="flex-1 divide-y divide-slate-100 px-4 py-1">
                  {!hasItems ? (
                    <p className="py-6 text-center text-xs text-slate-400">
                      Carrito vacío — escaneá con este lector o tocá Agregar.
                    </p>
                  ) : (
                    cart.items.map((item) => {
                      const isWeight = item.unitScale > 1;
                      const step = isWeight ? 100 : 1;
                      const currentCount = isWeight
                        ? item.quantity
                        : item.packCount;
                      const displayQty = isWeight
                        ? String(item.quantity / item.unitScale)
                        : String(item.packCount);
                      const priceUnitLabel =
                        !isWeight && item.unitsPerPack > 1
                          ? item.presentationName
                          : item.unitSymbol;
                      const qtyUnitLabel = isWeight
                        ? item.unitSymbol
                        : item.unitsPerPack > 1
                          ? "cj"
                          : item.unitSymbol;
                      const imgUrl = !brokenImgIds[item.productId]
                        ? toLocalAssetUrl(item.imagePreviewPath)
                        : null;
                      const editKey = `${cart.scannerId}:${item.presentationId}`;
                      const isEditingPrice = editingPriceKey === editKey;
                      const priceModified =
                        item.chargedPriceCents !== item.listPriceCents;
                      const atStockLimit =
                        item.quantity >= item.availableStock;

                      return (
                        <div
                          key={item.presentationId}
                          className="flex items-start gap-3 py-3"
                        >
                          {imgUrl && (
                            <div className="flex h-14 w-14 shrink-0 items-center justify-center overflow-hidden rounded-lg border border-slate-200 bg-slate-50 p-0.5">
                              <img
                                src={imgUrl}
                                alt={item.productName}
                                onError={() =>
                                  setBrokenImgIds((prev) => ({
                                    ...prev,
                                    [item.productId]: true,
                                  }))
                                }
                                className="h-full w-full object-contain"
                              />
                            </div>
                          )}

                          <div className="min-w-0 flex-1 space-y-2">
                            {/* Nivel superior: nombre + presentación | subtotal + eliminar */}
                            <div className="flex items-start justify-between gap-2">
                              <div className="flex min-w-0 flex-wrap items-center gap-1.5">
                                <p className="truncate text-sm font-semibold text-slate-900">
                                  {item.productName}
                                </p>
                                {item.availablePresentations.length > 1 ? (
                                  <select
                                    value={item.presentationId}
                                    disabled={isBusy}
                                    onChange={(e) =>
                                      void onChangeItemPresentation(
                                        cart.scannerId,
                                        item.presentationId,
                                        e.target.value,
                                      )
                                    }
                                    aria-label={`Presentación para ${item.productName}`}
                                    className="rounded-md border border-slate-300 bg-slate-50 px-1.5 py-0.5 text-[11px] font-semibold text-slate-800 focus:border-slate-600 focus:outline-none disabled:opacity-50"
                                  >
                                    {item.availablePresentations.map((pr) => (
                                      <option
                                        key={pr.id}
                                        value={pr.id}
                                        disabled={pr.salePriceCents === null}
                                      >
                                        {pr.name}
                                        {pr.unitsPerPack > 1
                                          ? ` (${pr.unitsPerPack} ${item.unitSymbol})`
                                          : ""}
                                        {pr.salePriceCents !== null
                                          ? ` · ${formatCents(pr.salePriceCents)}`
                                          : " · Sin precio"}
                                      </option>
                                    ))}
                                  </select>
                                ) : (
                                  item.unitsPerPack > 1 && (
                                    <span className="rounded bg-slate-100 px-1.5 py-0.5 text-[10px] font-semibold text-slate-700">
                                      {item.presentationName} (
                                      {item.unitsPerPack} {item.unitSymbol})
                                    </span>
                                  )
                                )}
                              </div>

                              <div className="flex shrink-0 items-center gap-2">
                                <span className="text-sm font-bold tabular-nums text-slate-900">
                                  {formatCents(item.subtotalCents)}
                                </span>
                                <button
                                  type="button"
                                  disabled={isBusy}
                                  onClick={() =>
                                    onRemoveItem(
                                      cart.scannerId,
                                      item.productId,
                                      item.presentationId,
                                    )
                                  }
                                  title="Quitar ítem"
                                  aria-label="Quitar ítem"
                                  className="inline-flex shrink-0 items-center justify-center rounded-md p-1 text-slate-400 hover:bg-red-50 hover:text-red-600 disabled:opacity-40"
                                >
                                  <TrashIcon className="h-4 w-4" />
                                </button>
                              </div>
                            </div>

                            {/* Nivel inferior: cantidad | precio unitario editable | stock */}
                            <div className="flex flex-wrap items-center justify-between gap-x-3 gap-y-1.5">
                              <div className="flex flex-wrap items-center gap-3">
                                <div className="inline-flex items-center overflow-hidden rounded-md border border-slate-200 bg-slate-50">
                                  <button
                                    type="button"
                                    disabled={isBusy || currentCount <= step}
                                    onClick={() =>
                                      onUpdateItem(
                                        cart.scannerId,
                                        item.productId,
                                        item.presentationId,
                                        Math.max(1, currentCount - step),
                                        item.chargedPriceCents,
                                      )
                                    }
                                    aria-label="Disminuir cantidad"
                                    className="inline-flex h-4 w-4 items-center justify-center border-r border-slate-200 text-slate-600 transition-colors hover:bg-slate-200 hover:text-slate-900 disabled:opacity-40"
                                  >
                                    <MinusIcon className="h-3 w-3 stroke-[2.25]" />
                                  </button>
                                  <input
                                    type="number"
                                    min={isWeight ? "0.001" : "1"}
                                    step={isWeight ? "0.1" : "1"}
                                    value={displayQty}
                                    onChange={(e) => {
                                      const val = Number.parseFloat(
                                        e.target.value,
                                      );
                                      if (!Number.isFinite(val) || val <= 0)
                                        return;
                                      const nextCount = isWeight
                                        ? Math.round(val * item.unitScale)
                                        : Math.round(val);
                                      if (nextCount > 0) {
                                        onUpdateItem(
                                          cart.scannerId,
                                          item.productId,
                                          item.presentationId,
                                          nextCount,
                                          item.chargedPriceCents,
                                        );
                                      }
                                    }}
                                    className="h-4 w-10 bg-white text-center text-xs leading-none font-semibold tabular-nums text-slate-900 focus:outline-none"
                                  />
                                  <button
                                    type="button"
                                    disabled={isBusy}
                                    onClick={() =>
                                      onUpdateItem(
                                        cart.scannerId,
                                        item.productId,
                                        item.presentationId,
                                        currentCount + step,
                                        item.chargedPriceCents,
                                      )
                                    }
                                    aria-label="Aumentar cantidad"
                                    className="inline-flex h-4 w-4 items-center justify-center border-l border-slate-200 text-slate-600 transition-colors hover:bg-slate-200 hover:text-slate-900 disabled:opacity-40"
                                  >
                                    <PlusIcon className="h-3 w-3 stroke-[2.25]" />
                                  </button>
                                  <span className="flex h-4 items-center border-l border-slate-200 px-1.5 text-[11px] leading-none font-medium text-slate-500">
                                    {qtyUnitLabel}
                                  </span>
                                </div>

                                {isEditingPrice ? (
                                  <label className="inline-flex items-center gap-1 text-xs text-slate-500">
                                    <span>$</span>
                                    <input
                                      type="number"
                                      min="0"
                                      step="0.01"
                                      autoFocus
                                      value={priceDraft}
                                      onChange={(e) =>
                                        setPriceDraft(e.target.value)
                                      }
                                      onBlur={() =>
                                        commitEditPrice(
                                          cart.scannerId,
                                          item.productId,
                                          item.presentationId,
                                          currentCount,
                                          item.chargedPriceCents,
                                        )
                                      }
                                      onKeyDown={(e) => {
                                        if (e.key === "Enter") {
                                          e.preventDefault();
                                          e.currentTarget.blur();
                                        } else if (e.key === "Escape") {
                                          e.preventDefault();
                                          setEditingPriceKey(null);
                                        }
                                      }}
                                      aria-label={`Precio cobrado por ${priceUnitLabel}`}
                                      className="w-24 rounded-md border border-slate-400 bg-white px-1.5 py-0.5 text-right text-xs font-semibold tabular-nums text-slate-900 focus:border-slate-900 focus:outline-none"
                                    />
                                    <span className="text-[11px] text-slate-400">
                                      /{priceUnitLabel}
                                    </span>
                                  </label>
                                ) : (
                                  <button
                                    type="button"
                                    disabled={isBusy}
                                    onClick={() =>
                                      startEditPrice(
                                        editKey,
                                        item.chargedPriceCents,
                                      )
                                    }
                                    title="Clic para modificar precio cobrado"
                                    className={`inline-flex items-center gap-1 rounded px-1.5 py-0.5 text-xs transition hover:bg-slate-100 disabled:opacity-50 ${
                                      priceModified
                                        ? "bg-amber-50 font-semibold text-amber-800 hover:bg-amber-100"
                                        : "text-slate-600"
                                    }`}
                                  >
                                    <span className="tabular-nums">
                                      {formatCents(item.chargedPriceCents)}/
                                      {priceUnitLabel}
                                    </span>
                                    {priceModified && (
                                      <span className="text-[10px] font-normal text-slate-400 line-through">
                                        {formatCents(item.listPriceCents)}
                                      </span>
                                    )}
                                    <PencilSquareIcon className="h-3 w-3 opacity-60" />
                                  </button>
                                )}
                              </div>

                              <span
                                className={`text-[11px] ${
                                  atStockLimit
                                    ? "font-medium text-amber-700"
                                    : "text-slate-400"
                                }`}
                              >
                                Stock:{" "}
                                {formatQty(
                                  item.availableStock,
                                  item.unitScale,
                                  item.unitSymbol,
                                )}
                                {!isWeight && item.unitsPerPack > 1
                                  ? ` (${item.quantity} ${item.unitSymbol} en carrito)`
                                  : ""}
                              </span>
                            </div>
                          </div>
                        </div>
                      );
                    })
                  )}
                </div>

                <div className="flex items-center justify-between gap-2 border-t border-slate-200 bg-slate-50/70 px-4 py-3">
                  <button
                    type="button"
                    disabled={isBusy || !hasItems}
                    onClick={() => onCancelCart(cart.scannerId)}
                    className="inline-flex items-center gap-1.5 rounded-lg border border-slate-300 bg-white px-3 py-1.5 text-xs font-medium text-slate-700 hover:bg-slate-100 disabled:cursor-not-allowed disabled:opacity-40"
                  >
                    <XMarkIcon className="h-4 w-4" />
                    Cancelar
                  </button>

                  <button
                    type="button"
                    disabled={isBusy || !hasItems}
                    onClick={() => onCheckoutCart(cart.scannerId)}
                    className="inline-flex items-center gap-1.5 rounded-lg bg-emerald-600 px-4 py-1.5 text-xs font-semibold text-white shadow-xs hover:bg-emerald-700 disabled:cursor-not-allowed disabled:opacity-40"
                  >
                    <CheckCircleIcon className="h-4 w-4" />
                    {isBusy ? "Cerrando..." : "Cerrar venta"}
                  </button>
                </div>
              </div>
            );
          })}
        </div>
      )}

      <AddProductModal
        open={addModalScanner !== null}
        scannerName={addModalScanner?.name ?? ""}
        onClose={() => setAddModalScanner(null)}
        onSelectProduct={async (productId, quantity, presentationId) => {
          if (!addModalScanner) return;
          await onAddProduct(
            addModalScanner.id,
            productId,
            quantity,
            presentationId,
          );
        }}
      />
    </section>
  );
}
