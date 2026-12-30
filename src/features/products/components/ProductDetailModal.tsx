import { useCallback, useEffect, useState } from "react";
import {
  ArchiveBoxIcon,
  CheckIcon,
  ExclamationTriangleIcon,
  LockClosedIcon,
  PencilSquareIcon,
  PhotoIcon,
  PlusIcon,
  TrashIcon,
  XMarkIcon,
} from "@heroicons/react/24/outline";
import { formatCents, formatQty } from "../../../api/tauri";
import { ConfirmDialog } from "../../../shared/components/ConfirmDialog";
import { useAdmin } from "../../../shared/context/AdminContext";
import {
  formatBackendError,
  purchasesApi,
  toLocalAssetUrl,
  type UnitDto,
} from "../../purchases/api/purchasesApi";
import { evaluateBoxPricing } from "../../purchases/utils/boxPricing";
import {
  centsToPesosInput,
  formatMoneyCents,
  formatStockWithPacks,
  fromBaseQuantity,
  isoDateToDisplay,
  pesosInputToCents,
  toBaseQuantity,
  unitCostMcentsToSaleUnitCents,
} from "../../purchases/utils/expiryDate";
import {
  productsApi,
  type PriceCheckResultDto,
  type ProductDetailDto,
  type ProductPresentationDetailDto,
} from "../api/productsApi";
import { InlinePriceCell } from "./InlinePriceCell";

interface ProductDetailModalProps {
  productId: string | null;
  onClose: () => void;
  onChanged: () => Promise<void>;
}

export function ProductDetailModal({
  productId,
  onClose,
  onChanged,
}: ProductDetailModalProps) {
  const { status: adminStatus, openAdminModal, refreshStatus } = useAdmin();
  const [detail, setDetail] = useState<ProductDetailDto | null>(null);
  const [units, setUnits] = useState<UnitDto[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [successMsg, setSuccessMsg] = useState<string | null>(null);
  const [priceCheckResult, setPriceCheckResult] =
    useState<PriceCheckResultDto | null>(null);

  // Basic product form state
  const [name, setName] = useState("");
  const [brand, setBrand] = useState("");
  const [description, setDescription] = useState("");
  const [barcode, setBarcode] = useState("");
  const [minStockInput, setMinStockInput] = useState("0");
  const [unitId, setUnitId] = useState("");
  const [isPerishable, setIsPerishable] = useState(false);
  const [savingProduct, setSavingProduct] = useState(false);

  // Presentation edit inline state
  const [editingPresId, setEditingPresId] = useState<string | null>(null);
  const [editPresName, setEditPresName] = useState("");
  const [editPresUnits, setEditPresUnits] = useState("1");
  const [editPresBarcode, setEditPresBarcode] = useState("");
  const [editPresPricePesos, setEditPresPricePesos] = useState("");
  const [savingPres, setSavingPres] = useState(false);

  // Add new presentation state
  const [showAddPres, setShowAddPres] = useState(false);
  const [newPresName, setNewPresName] = useState("Caja x12");
  const [newPresUnits, setNewPresUnits] = useState("12");
  const [newPresBarcode, setNewPresBarcode] = useState("");
  const [newPresPricePesos, setNewPresPricePesos] = useState("");

  // Archive product confirm
  const [confirmArchiveProd, setConfirmArchiveProd] = useState(false);
  const [archivingProd, setArchivingProd] = useState(false);

  const loadDetail = useCallback(async () => {
    if (!productId) return;
    setLoading(true);
    setError(null);
    try {
      const [det, uList, checkRes] = await Promise.all([
        productsApi.productGet(productId),
        purchasesApi.unitList(),
        productsApi.priceCheck(productId, {}, "PRODUCTOS").catch(() => null),
      ]);
      setDetail(det);
      setUnits(uList);
      setPriceCheckResult(checkRes);
      setName(det.name);
      setBrand(det.brand ?? "");
      setDescription(det.description ?? "");
      setBarcode(det.barcode ?? "");
      setMinStockInput(String(fromBaseQuantity(det.minStock, det.unitScale)));
      setUnitId(det.unitId);
      setIsPerishable(det.isPerishable);
    } catch (err) {
      setError(formatBackendError(err));
    } finally {
      setLoading(false);
    }
  }, [productId]);

  useEffect(() => {
    if (!productId) return;
    setEditingPresId(null);
    setShowAddPres(false);
    setConfirmArchiveProd(false);
    setSuccessMsg(null);
    void loadDetail();
  }, [productId, adminStatus.unlocked, loadDetail]);

  if (!productId) return null;

  async function handleSaveProduct(e: React.FormEvent) {
    e.preventDefault();
    if (!detail) return;
    setError(null);
    setSuccessMsg(null);

    const minFloat = Number.parseFloat(minStockInput.replace(",", "."));
    if (!Number.isFinite(minFloat) || minFloat < 0) {
      setError("El stock mínimo debe ser un número mayor o igual a cero.");
      return;
    }
    const targetUnit = units.find((u) => u.id === unitId);
    const scale = targetUnit?.scale ?? detail.unitScale;
    const minStockBase = toBaseQuantity(minFloat, scale);

    setSavingProduct(true);
    try {
      const updated = await productsApi.productUpdate(detail.id, {
        name,
        brand: brand.trim() || null,
        description: description.trim() || null,
        minStock: minStockBase,
        barcode: barcode.trim() || null,
        unitId,
        isPerishable,
      });
      setDetail(updated);
      setSuccessMsg("Datos del producto guardados.");
      await onChanged();
    } catch (err) {
      setError(formatBackendError(err));
    } finally {
      setSavingProduct(false);
    }
  }

  function startEditPres(pres: ProductPresentationDetailDto) {
    setError(null);
    setSuccessMsg(null);
    setEditingPresId(pres.id);
    setEditPresName(pres.name);
    setEditPresUnits(String(pres.unitsPerPack));
    setEditPresBarcode(pres.barcode ?? "");
    setEditPresPricePesos(
      pres.salePriceCents !== null ? centsToPesosInput(pres.salePriceCents) : "",
    );
  }

  async function handleSavePres(pres: ProductPresentationDetailDto) {
    setError(null);
    setSuccessMsg(null);

    const saleCents = pesosInputToCents(editPresPricePesos);
    if (saleCents === null || saleCents < 0) {
      setError("Ingresá un precio de venta válido en pesos.");
      return;
    }
    const unitsNum = pres.isBase ? 1 : Number.parseInt(editPresUnits, 10);
    if (!Number.isFinite(unitsNum) || unitsNum < (pres.isBase ? 1 : 2)) {
      setError(
        pres.isBase
          ? "La presentación base siempre equivale a 1."
          : "Una presentación adicional debe tener al menos 2 unidades.",
      );
      return;
    }

    setSavingPres(true);
    try {
      await productsApi.presentationUpdate(pres.id, {
        name: editPresName,
        unitsPerPack: unitsNum,
        barcode: pres.isBase ? null : editPresBarcode.trim() || null,
        salePriceCents: saleCents,
      });
      setEditingPresId(null);
      setSuccessMsg("Presentación actualizada.");
      await loadDetail();
      await onChanged();
    } catch (err) {
      setError(formatBackendError(err));
    } finally {
      setSavingPres(false);
    }
  }

  async function handleCreatePres(e: React.FormEvent) {
    e.preventDefault();
    if (!detail) return;
    setError(null);
    setSuccessMsg(null);

    const saleCents = pesosInputToCents(newPresPricePesos);
    if (saleCents === null || saleCents < 0) {
      setError("Ingresá un precio de venta válido en pesos.");
      return;
    }
    const unitsNum = Number.parseInt(newPresUnits, 10);
    if (!Number.isFinite(unitsNum) || unitsNum < 2) {
      setError("La nueva presentación debe tener al menos 2 unidades.");
      return;
    }

    setSavingPres(true);
    try {
      await productsApi.presentationCreate({
        productId: detail.id,
        name: newPresName,
        unitsPerPack: unitsNum,
        barcode: newPresBarcode.trim() || null,
        salePriceCents: saleCents,
      });
      setShowAddPres(false);
      setNewPresName("Caja x12");
      setNewPresUnits("12");
      setNewPresBarcode("");
      setNewPresPricePesos("");
      setSuccessMsg("Presentación agregada.");
      await loadDetail();
      await onChanged();
    } catch (err) {
      setError(formatBackendError(err));
    } finally {
      setSavingPres(false);
    }
  }

  async function handleArchivePres(presId: string) {
    setError(null);
    setSuccessMsg(null);
    setSavingPres(true);
    try {
      await productsApi.presentationArchive(presId);
      setSuccessMsg("Presentación archivada (código liberado).");
      await loadDetail();
      await onChanged();
    } catch (err) {
      setError(formatBackendError(err));
    } finally {
      setSavingPres(false);
    }
  }

  async function handleArchiveProduct() {
    if (!detail) return;
    setError(null);
    setArchivingProd(true);
    try {
      await productsApi.productArchive(detail.id);
      await onChanged();
      onClose();
    } catch (err) {
      setError(formatBackendError(err));
      setConfirmArchiveProd(false);
    } finally {
      setArchivingProd(false);
    }
  }

  const previewUrl = detail ? toLocalAssetUrl(detail.imagePreviewPath) : null;

  return (
    <div className="fixed inset-0 z-40 flex items-center justify-center bg-slate-900/50 p-4">
      <div className="flex max-h-[92vh] w-full max-w-4xl flex-col rounded-xl bg-white shadow-xl">
        <div className="flex items-start justify-between gap-3 border-b border-slate-200 px-5 py-4">
          <div className="flex items-center gap-3">
            <div className="flex h-12 w-12 shrink-0 items-center justify-center overflow-hidden rounded-lg border border-slate-200 bg-slate-50">
              {previewUrl ? (
                <img
                  src={previewUrl}
                  alt={detail?.name ?? "Producto"}
                  className="h-full w-full object-contain"
                />
              ) : (
                <PhotoIcon className="h-6 w-6 text-slate-400" />
              )}
            </div>
            <div>
              <h3 className="text-base font-semibold text-slate-900">
                {detail ? detail.name : "Detalle de producto"}
              </h3>
              {detail && (
                <p className="mt-0.5 text-xs text-slate-600">
                  Stock actual:{" "}
                  <strong className="text-slate-900">
                    {formatStockWithPacks(
                      detail.stockQuantity,
                      detail.unitScale,
                      detail.unitSymbol,
                      detail.presentations,
                    )}
                  </strong>
                </p>
              )}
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

        <div className="flex-1 space-y-5 overflow-y-auto px-5 py-4 text-xs">
          {error && (
            <div className="rounded-lg border border-red-200 bg-red-50 px-3 py-2 font-medium text-red-700">
              {error}
            </div>
          )}
          {successMsg && (
            <div className="rounded-lg border border-emerald-200 bg-emerald-50 px-3 py-2 font-medium text-emerald-800">
              {successMsg}
            </div>
          )}

          {loading || !detail ? (
            <div className="py-10 text-center text-slate-500">
              Cargando ficha del producto...
            </div>
          ) : (
            <>
              {/* Product basic data */}
              <form
                onSubmit={handleSaveProduct}
                className="space-y-3 rounded-xl border border-slate-200 bg-slate-50/70 p-4"
              >
                <div className="flex items-center justify-between">
                  <h4 className="text-xs font-semibold uppercase tracking-wide text-slate-700">
                    Datos del producto
                  </h4>
                  <button
                    type="submit"
                    disabled={savingProduct}
                    className="rounded-lg bg-slate-900 px-3.5 py-1.5 text-xs font-semibold text-white hover:bg-slate-800 disabled:opacity-50"
                  >
                    {savingProduct ? "Guardando..." : "Guardar datos"}
                  </button>
                </div>

                <div className="grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-3">
                  <div>
                    <label className="block font-medium text-slate-700">
                      Nombre *
                    </label>
                    <input
                      type="text"
                      required
                      value={name}
                      onChange={(e) => setName(e.target.value)}
                      className="mt-1 w-full rounded-lg border border-slate-300 bg-white px-3 py-1.5 text-sm text-slate-900"
                    />
                  </div>

                  <div>
                    <label className="block font-medium text-slate-700">
                      Marca
                    </label>
                    <input
                      type="text"
                      value={brand}
                      onChange={(e) => setBrand(e.target.value)}
                      placeholder="Opcional"
                      className="mt-1 w-full rounded-lg border border-slate-300 bg-white px-3 py-1.5 text-sm text-slate-900"
                    />
                  </div>

                  <div>
                    <label className="block font-medium text-slate-700">
                      Código de barras (unidad)
                    </label>
                    <input
                      type="text"
                      value={barcode}
                      onChange={(e) => setBarcode(e.target.value)}
                      placeholder="Vacío si solo tiene en caja"
                      className="mt-1 w-full rounded-lg border border-slate-300 bg-white px-3 py-1.5 font-mono text-xs text-slate-900"
                    />
                  </div>

                  <div className="sm:col-span-2">
                    <label className="block font-medium text-slate-700">
                      Descripción
                    </label>
                    <input
                      type="text"
                      value={description}
                      onChange={(e) => setDescription(e.target.value)}
                      placeholder="Opcional"
                      className="mt-1 w-full rounded-lg border border-slate-300 bg-white px-3 py-1.5 text-xs text-slate-900"
                    />
                  </div>

                  <div>
                    <label className="block font-medium text-slate-700">
                      Stock mínimo ({detail.unitSymbol})
                    </label>
                    <input
                      type="number"
                      min="0"
                      step={detail.unitScale > 1 ? "0.01" : "1"}
                      value={minStockInput}
                      onChange={(e) => setMinStockInput(e.target.value)}
                      className="mt-1 w-full rounded-lg border border-slate-300 bg-white px-3 py-1.5 text-xs text-slate-900"
                    />
                  </div>

                  <div>
                    <label className="block font-medium text-slate-700">
                      Unidad de medida
                    </label>
                    <select
                      value={unitId}
                      disabled={!detail.canEditUnit}
                      onChange={(e) => setUnitId(e.target.value)}
                      className="mt-1 w-full rounded-lg border border-slate-300 bg-white px-3 py-1.5 text-xs text-slate-900 disabled:bg-slate-100 disabled:text-slate-500"
                    >
                      {units.map((u) => (
                        <option key={u.id} value={u.id}>
                          {u.name} ({u.symbol})
                        </option>
                      ))}
                    </select>
                    {!detail.canEditUnit && (
                      <p className="mt-1 text-[11px] text-slate-500">
                        Solo lectura: ya existen movimientos de stock.
                      </p>
                    )}
                  </div>

                  <div className="sm:col-span-2">
                    <label className="mt-5 flex cursor-pointer items-center justify-between rounded-lg border border-slate-200 bg-white px-3 py-1.5 font-medium text-slate-700">
                      <span>¿Es perecedero?</span>
                      <input
                        type="checkbox"
                        disabled={!detail.canEditPerishable}
                        checked={isPerishable}
                        onChange={(e) => setIsPerishable(e.target.checked)}
                        className="h-4 w-4 rounded border-slate-300 text-slate-900 disabled:opacity-50"
                      />
                    </label>
                    {!detail.canEditPerishable && (
                      <p className="mt-1 text-[11px] text-slate-500">
                        Bloqueado porque este producto ya tiene lotes
                        registrados.
                      </p>
                    )}
                  </div>
                </div>
              </form>

              {/* Presentations */}
              <section className="space-y-2.5">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div>
                    <h4 className="text-xs font-semibold uppercase tracking-wide text-slate-700">
                      Presentaciones y precios de venta
                    </h4>
                    <p className="text-[11px] text-slate-500">
                      Editá códigos de barras de cajas o sus precios. La unidad
                      base usa el código del producto.
                    </p>
                  </div>
                  {detail.unitScale === 1 && (
                    <button
                      type="button"
                      onClick={() => setShowAddPres((v) => !v)}
                      className="inline-flex items-center gap-1 rounded-lg border border-slate-300 bg-white px-3 py-1.5 font-semibold text-slate-700 hover:bg-slate-100"
                    >
                      <PlusIcon className="h-3.5 w-3.5" />
                      Agregar presentación
                    </button>
                  )}
                </div>

                {showAddPres && (
                  <form
                    onSubmit={handleCreatePres}
                    className="grid grid-cols-1 gap-2 rounded-xl border border-emerald-200 bg-emerald-50/70 p-3 sm:grid-cols-12"
                  >
                    <div className="sm:col-span-4">
                      <label className="block text-[11px] font-medium text-slate-700">
                        Nombre *
                      </label>
                      <input
                        type="text"
                        required
                        value={newPresName}
                        onChange={(e) => setNewPresName(e.target.value)}
                        className="mt-0.5 w-full rounded border border-slate-300 bg-white px-2.5 py-1 text-xs"
                      />
                    </div>
                    <div className="sm:col-span-2">
                      <label className="block text-[11px] font-medium text-slate-700">
                        Unidades *
                      </label>
                      <input
                        type="number"
                        min="2"
                        step="1"
                        required
                        value={newPresUnits}
                        onChange={(e) => setNewPresUnits(e.target.value)}
                        className="mt-0.5 w-full rounded border border-slate-300 bg-white px-2.5 py-1 text-xs"
                      />
                    </div>
                    <div className="sm:col-span-3">
                      <label className="block text-[11px] font-medium text-slate-700">
                        Código de barras (opc.)
                      </label>
                      <input
                        type="text"
                        value={newPresBarcode}
                        onChange={(e) => setNewPresBarcode(e.target.value)}
                        placeholder="Sin código"
                        className="mt-0.5 w-full rounded border border-slate-300 bg-white px-2.5 py-1 font-mono text-xs"
                      />
                    </div>
                    <div className="sm:col-span-3">
                      <label className="block text-[11px] font-medium text-slate-700">
                        Precio venta ($) *
                      </label>
                      <div className="mt-0.5 flex gap-1.5">
                        <input
                          type="number"
                          min="0"
                          step="0.01"
                          required
                          value={newPresPricePesos}
                          onChange={(e) => setNewPresPricePesos(e.target.value)}
                          className="w-full rounded border border-slate-300 bg-white px-2.5 py-1 text-xs"
                        />
                        <button
                          type="submit"
                          disabled={savingPres}
                          className="rounded bg-emerald-700 px-3 py-1 font-semibold text-white hover:bg-emerald-800 disabled:opacity-40"
                        >
                          Crear
                        </button>
                      </div>
                    </div>
                  </form>
                )}

                <div className="overflow-x-auto rounded-xl border border-slate-200">
                  <table className="min-w-full divide-y divide-slate-200 text-left text-xs">
                    <thead className="bg-slate-50 text-slate-600">
                      <tr>
                        <th className="px-3.5 py-2 font-semibold">Nombre</th>
                        <th className="px-3.5 py-2 font-semibold">Factor</th>
                        <th className="px-3.5 py-2 font-semibold">
                          Código de barras
                        </th>
                        <th className="px-3.5 py-2 text-right font-semibold">
                          Precio venta
                        </th>
                        {adminStatus.unlocked && (
                          <>
                            <th className="px-3.5 py-2 text-right font-semibold">
                              Costo
                            </th>
                            <th className="px-3.5 py-2 text-right font-semibold">
                              Margen
                            </th>
                          </>
                        )}
                        <th className="px-3.5 py-2 font-semibold">Estado</th>
                        <th className="px-3.5 py-2 text-right font-semibold">
                          Acciones
                        </th>
                      </tr>
                    </thead>
                    <tbody className="divide-y divide-slate-100">
                      {detail.presentations.map((pres, presIdx) => {
                        const isEditing = editingPresId === pres.id;
                        return (
                          <tr key={pres.id}>
                            <td className="px-3.5 py-2">
                              {isEditing ? (
                                <input
                                  type="text"
                                  value={editPresName}
                                  onChange={(e) =>
                                    setEditPresName(e.target.value)
                                  }
                                  className="w-full rounded border border-slate-300 px-2 py-1 text-xs"
                                />
                              ) : (
                                <div className="flex items-center gap-1.5 font-semibold text-slate-900">
                                  <span>{pres.name}</span>
                                  {pres.isBase && (
                                    <span className="rounded bg-slate-200 px-1.5 py-0.5 text-[10px] font-semibold text-slate-700">
                                      Base
                                    </span>
                                  )}
                                </div>
                              )}
                            </td>

                            <td className="px-3.5 py-2 text-slate-700">
                              {isEditing && !pres.isBase && !pres.isUsed ? (
                                <input
                                  type="number"
                                  min="2"
                                  step="1"
                                  value={editPresUnits}
                                  onChange={(e) =>
                                    setEditPresUnits(e.target.value)
                                  }
                                  className="w-20 rounded border border-slate-300 px-2 py-1 text-xs"
                                />
                              ) : (
                                <span className="inline-flex items-center gap-1">
                                  {pres.unitsPerPack} {detail.unitSymbol}
                                  {pres.isUsed && !pres.isBase && (
                                    <LockClosedIcon
                                      title="Factor bloqueado por uso previo"
                                      className="h-3.5 w-3.5 text-slate-400"
                                    />
                                  )}
                                </span>
                              )}
                            </td>

                            <td className="px-3.5 py-2 font-mono text-slate-600">
                              {pres.isBase ? (
                                <span className="text-[11px] font-sans text-slate-400">
                                  {detail.barcode
                                    ? `${detail.barcode} (producto)`
                                    : "Sin código"}
                                </span>
                              ) : isEditing ? (
                                <input
                                  type="text"
                                  value={editPresBarcode}
                                  onChange={(e) =>
                                    setEditPresBarcode(e.target.value)
                                  }
                                  placeholder="Sin código"
                                  className="w-full rounded border border-slate-300 px-2 py-1 font-mono text-xs"
                                />
                              ) : (
                                (pres.barcode ?? "—")
                              )}
                            </td>

                            <td className="px-3.5 py-2 text-right font-semibold text-slate-900">
                              {isEditing ? (
                                <input
                                  type="number"
                                  min="0"
                                  step="0.01"
                                  value={editPresPricePesos}
                                  onChange={(e) =>
                                    setEditPresPricePesos(e.target.value)
                                  }
                                  className="w-28 rounded border border-slate-300 px-2 py-1 text-right text-xs"
                                />
                              ) : (
                                <div className="flex flex-col items-end gap-0.5">
                                  <InlinePriceCell
                                    presentationId={pres.id}
                                    priceCents={pres.salePriceCents}
                                    cellIndex={10000 + presIdx}
                                    adminUnlocked={adminStatus.unlocked}
                                    onSaved={() => {
                                      void refreshStatus();
                                      void loadDetail();
                                      void onChanged();
                                    }}
                                  />
                                  {pres.unitsPerPack > 1 &&
                                    pres.salePriceCents !== null && (() => {
                                      const basePres =
                                        detail.presentations.find(
                                          (p) => p.isBase,
                                        ) ??
                                        detail.presentations.find(
                                          (p) => p.unitsPerPack === 1,
                                        ) ??
                                        null;
                                      const perUnitCents = Math.round(
                                        pres.salePriceCents / pres.unitsPerPack,
                                      );
                                      const comp = evaluateBoxPricing({
                                        unitsPerPack: pres.unitsPerPack,
                                        unitPriceCents:
                                          basePres?.salePriceCents ?? null,
                                        boxPriceCents: pres.salePriceCents,
                                      });
                                      return (
                                        <span
                                          className={`text-[10px] font-medium ${
                                            comp?.isBoxPricier
                                              ? "text-amber-700"
                                              : "text-slate-500"
                                          }`}
                                        >
                                          {formatMoneyCents(perUnitCents)}/un
                                          {comp?.pctLabel
                                            ? ` (${comp.pctLabel})`
                                            : ""}
                                        </span>
                                      );
                                    })()}
                                </div>
                              )}
                            </td>

                            {adminStatus.unlocked && (
                              <>
                                <td className="whitespace-nowrap px-3.5 py-2 text-right text-slate-700">
                                  {pres.costCents !== undefined ? (
                                    <div className="inline-flex items-center gap-1">
                                      <span>{formatCents(pres.costCents)}</span>
                                      {detail.costIsEstimated && (
                                        <span className="rounded bg-amber-100 px-1.5 py-0.5 text-[10px] font-semibold text-amber-900">
                                          Est.
                                        </span>
                                      )}
                                    </div>
                                  ) : (
                                    "—"
                                  )}
                                </td>
                                <td className="whitespace-nowrap px-3.5 py-2 text-right">
                                  {pres.marginPct !== undefined ? (
                                    <span
                                      className={`inline-flex items-center rounded-full px-2 py-0.5 text-[11px] font-semibold ${
                                        pres.marginStatus === "NEGATIVE"
                                          ? "bg-red-100 text-red-800"
                                          : pres.marginStatus === "LOW"
                                            ? "bg-amber-100 text-amber-900"
                                            : "bg-emerald-100 text-emerald-800"
                                      }`}
                                    >
                                      {pres.marginPct.toFixed(1)}%
                                    </span>
                                  ) : (
                                    <span className="text-slate-400">—</span>
                                  )}
                                </td>
                              </>
                            )}

                            <td className="px-3.5 py-2">
                              <span
                                className={`rounded-full px-2 py-0.5 text-[10px] font-semibold ${
                                  pres.isUsed
                                    ? "bg-sky-100 text-sky-800"
                                    : "bg-slate-100 text-slate-600"
                                }`}
                              >
                                {pres.isUsed ? "En uso" : "Sin movimientos"}
                              </span>
                            </td>

                            <td className="whitespace-nowrap px-3.5 py-2 text-right">
                              {isEditing ? (
                                <div className="inline-flex items-center gap-1">
                                  <button
                                    type="button"
                                    disabled={savingPres}
                                    onClick={() => void handleSavePres(pres)}
                                    className="inline-flex items-center gap-1 rounded bg-emerald-600 px-2 py-1 text-[11px] font-semibold text-white hover:bg-emerald-700"
                                  >
                                    <CheckIcon className="h-3.5 w-3.5" />
                                    Guardar
                                  </button>
                                  <button
                                    type="button"
                                    onClick={() => setEditingPresId(null)}
                                    className="rounded border border-slate-300 px-2 py-1 text-[11px] text-slate-700 hover:bg-slate-100"
                                  >
                                    Cancelar
                                  </button>
                                </div>
                              ) : (
                                <div className="inline-flex items-center gap-1">
                                  <button
                                    type="button"
                                    onClick={() => startEditPres(pres)}
                                    className="inline-flex items-center gap-1 rounded border border-slate-200 px-2 py-1 text-[11px] font-medium text-slate-700 hover:bg-slate-100"
                                  >
                                    <PencilSquareIcon className="h-3.5 w-3.5" />
                                    Editar
                                  </button>
                                  {!pres.isBase && (
                                    <button
                                      type="button"
                                      disabled={savingPres}
                                      onClick={() =>
                                        void handleArchivePres(pres.id)
                                      }
                                      className="inline-flex items-center gap-1 rounded border border-red-200 px-2 py-1 text-[11px] font-medium text-red-700 hover:bg-red-50"
                                    >
                                      <TrashIcon className="h-3.5 w-3.5" />
                                      Archivar
                                    </button>
                                  )}
                                </div>
                              )}
                            </td>
                          </tr>
                        );
                      })}
                    </tbody>
                  </table>
                </div>

                {priceCheckResult && priceCheckResult.warnings.length > 0 && (
                  <div className="space-y-1">
                    {priceCheckResult.warnings.map((w, idx) => (
                      <div
                        key={`${w.code}-${idx}`}
                        data-warning-code={w.code}
                        className={`flex items-center gap-1.5 rounded-lg border px-3 py-2 text-xs font-medium ${
                          w.code === "BELOW_COST"
                            ? "border-red-200 bg-red-50 text-red-800"
                            : "border-amber-200 bg-amber-50 text-amber-900"
                        }`}
                      >
                        <ExclamationTriangleIcon
                          className={`h-4 w-4 shrink-0 ${
                            w.code === "BELOW_COST"
                              ? "text-red-600"
                              : "text-amber-600"
                          }`}
                        />
                        <span>{w.message}</span>
                      </div>
                    ))}
                  </div>
                )}

                {detail.presentations.some(
                  (p) => p.salePriceHistory.length > 0,
                ) && (
                  <div className="space-y-2 pt-2">
                    <h5 className="text-[11px] font-semibold uppercase tracking-wide text-slate-500">
                      Historial de precios de venta por presentación
                    </h5>
                    <div className="grid grid-cols-1 gap-3 md:grid-cols-2">
                      {detail.presentations
                        .filter((p) => p.salePriceHistory.length > 0)
                        .map((pres) => (
                          <div
                            key={`${pres.id}-sph`}
                            className="overflow-hidden rounded-xl border border-slate-200"
                          >
                            <div className="border-b border-slate-200 bg-slate-50 px-3 py-1.5 text-[11px] font-semibold text-slate-800">
                              {pres.name}
                              {pres.unitsPerPack > 1
                                ? ` (× ${pres.unitsPerPack})`
                                : ""}
                            </div>
                            <table className="min-w-full divide-y divide-slate-100 text-left text-[11px]">
                              <tbody className="divide-y divide-slate-100">
                                {pres.salePriceHistory.map((h) => (
                                  <tr key={h.id}>
                                    <td className="px-3 py-1.5 text-slate-700">
                                      <div>
                                        {isoDateToDisplay(
                                          (h.purchaseDate ??
                                            h.startDate.slice(0, 10)),
                                        )}
                                        {!h.endDate && (
                                          <span className="ml-1.5 rounded bg-emerald-100 px-1.5 py-0.5 text-[10px] font-semibold text-emerald-800">
                                            Vigente
                                          </span>
                                        )}
                                      </div>
                                      <div className="text-[10px] text-slate-500">
                                        {h.originKind === "PURCHASE"
                                          ? `Compra del ${
                                              h.purchaseDate
                                                ? isoDateToDisplay(
                                                    h.purchaseDate,
                                                  )
                                                : isoDateToDisplay(
                                                    h.startDate.slice(0, 10),
                                                  )
                                            }${
                                              h.documentNumber
                                                ? ` (comp. ${h.documentNumber})`
                                                : ""
                                            }`
                                          : h.originKind === "INITIAL"
                                            ? "Precio inicial"
                                            : h.originKind === "BULK"
                                              ? `Ajuste masivo${
                                                  h.adjustmentDescription
                                                    ? ` (${h.adjustmentDescription})`
                                                    : ""
                                                }`
                                              : "Cambio manual"}
                                      </div>
                                    </td>
                                    <td className="px-3 py-1.5 text-right font-semibold text-slate-900">
                                      {formatMoneyCents(h.priceCents)}
                                    </td>
                                  </tr>
                                ))}
                              </tbody>
                            </table>
                          </div>
                        ))}
                    </div>
                  </div>
                )}
              </section>

              {/* Batches & Cost history (read-only) */}
              <div className="grid grid-cols-1 gap-4 lg:grid-cols-2">
                <section className="space-y-2">
                  <h4 className="text-xs font-semibold uppercase tracking-wide text-slate-700">
                    Lotes vigentes (solo lectura)
                  </h4>
                  <div className="overflow-hidden rounded-xl border border-slate-200">
                    {detail.batches.length === 0 ? (
                      <div className="px-3.5 py-6 text-center text-slate-500">
                        Sin lotes con stock disponible.
                      </div>
                    ) : (
                      <table className="min-w-full divide-y divide-slate-200 text-left text-xs">
                        <thead className="bg-slate-50 text-slate-600">
                          <tr>
                            <th className="px-3 py-2 font-semibold">
                              Vencimiento
                            </th>
                            <th className="px-3 py-2 text-right font-semibold">
                              Cantidad
                            </th>
                            {adminStatus.unlocked && (
                              <th className="px-3 py-2 text-right font-semibold">
                                Costo/{detail.unitSymbol}
                              </th>
                            )}
                          </tr>
                        </thead>
                        <tbody className="divide-y divide-slate-100">
                          {detail.batches.map((b) => (
                            <tr key={b.id}>
                              <td className="px-3 py-2 text-slate-800">
                                {b.expiryDate
                                  ? isoDateToDisplay(b.expiryDate)
                                  : "No perecedero"}
                              </td>
                              <td className="px-3 py-2 text-right font-medium text-slate-900">
                                {formatQty(
                                  b.quantity,
                                  detail.unitScale,
                                  detail.unitSymbol,
                                )}
                              </td>
                              {adminStatus.unlocked && (
                                <td className="px-3 py-2 text-right text-slate-600">
                                  {b.unitCostMcents !== undefined
                                    ? formatMoneyCents(
                                        unitCostMcentsToSaleUnitCents(
                                          b.unitCostMcents,
                                          detail.unitScale,
                                          1,
                                        ),
                                      )
                                    : "—"}
                                </td>
                              )}
                            </tr>
                          ))}
                        </tbody>
                      </table>
                    )}
                  </div>
                </section>

                <section className="space-y-2">
                  <h4 className="text-xs font-semibold uppercase tracking-wide text-slate-700">
                    Historial de costos (solo lectura)
                  </h4>
                  <div className="overflow-hidden rounded-xl border border-slate-200">
                    {!adminStatus.unlocked || detail.costHistory === undefined ? (
                      <div className="flex flex-col items-center justify-center gap-2.5 bg-slate-50 px-4 py-6 text-center text-xs text-slate-600">
                        <LockClosedIcon className="h-5 w-5 text-slate-400" />
                        <p className="font-medium text-slate-700">
                          Ingresá la clave de administrador para ver costos
                        </p>
                        <button
                          type="button"
                          onClick={() => openAdminModal("auto")}
                          className="rounded-lg bg-slate-900 px-3.5 py-1.5 text-xs font-semibold text-white hover:bg-slate-800"
                        >
                          Activar modo administrador
                        </button>
                      </div>
                    ) : detail.costHistory.length === 0 ? (
                      <div className="px-3.5 py-6 text-center text-slate-500">
                        Sin costos registrados todavía.
                      </div>
                    ) : (
                      <table className="min-w-full divide-y divide-slate-200 text-left text-xs">
                        <thead className="bg-slate-50 text-slate-600">
                          <tr>
                            <th className="px-3 py-2 font-semibold">Fecha</th>
                            <th className="px-3 py-2 font-semibold">
                              Proveedor / Comp.
                            </th>
                            <th className="px-3 py-2 text-right font-semibold">
                              Costo/{detail.unitSymbol}
                            </th>
                          </tr>
                        </thead>
                        <tbody className="divide-y divide-slate-100">
                          {detail.costHistory.map((ch) => (
                            <tr key={ch.id}>
                              <td className="px-3 py-2 text-slate-700">
                                {ch.purchaseDate
                                  ? isoDateToDisplay(ch.purchaseDate)
                                  : isoDateToDisplay(ch.startDate.slice(0, 10))}
                                {!ch.endDate && (
                                  <span className="ml-1.5 rounded bg-emerald-100 px-1.5 py-0.5 text-[10px] font-semibold text-emerald-800">
                                    Vigente
                                  </span>
                                )}
                              </td>
                              <td className="px-3 py-2 text-slate-700">
                                <span>{ch.supplierName ?? "—"}</span>
                                {ch.documentNumber && (
                                  <span className="ml-1 font-mono text-[11px] text-slate-400">
                                    ({ch.documentNumber})
                                  </span>
                                )}
                                {ch.isSystemSupplier && (
                                  <span className="ml-1 rounded bg-amber-100 px-1.5 py-0.5 text-[10px] font-semibold text-amber-900">
                                    Estimado
                                  </span>
                                )}
                              </td>
                              <td className="px-3 py-2 text-right font-semibold text-slate-900">
                                {formatMoneyCents(
                                  unitCostMcentsToSaleUnitCents(
                                    ch.unitCostMcents,
                                    detail.unitScale,
                                    1,
                                  ),
                                )}
                              </td>
                            </tr>
                          ))}
                        </tbody>
                      </table>
                    )}
                  </div>
                </section>
              </div>
            </>
          )}
        </div>

        <div className="flex flex-wrap items-center justify-between gap-3 border-t border-slate-200 bg-slate-50 px-5 py-3.5 text-xs">
          <div className="flex items-center gap-2">
            {detail && (
              <>
                <button
                  type="button"
                  disabled={!detail.canArchive}
                  onClick={() => setConfirmArchiveProd(true)}
                  className="inline-flex items-center gap-1.5 rounded-lg border border-red-200 bg-white px-3 py-1.5 font-semibold text-red-700 hover:bg-red-50 disabled:cursor-not-allowed disabled:opacity-40"
                >
                  <ArchiveBoxIcon className="h-4 w-4" />
                  Archivar producto
                </button>
                {!detail.canArchive && (
                  <span className="text-[11px] text-slate-500">
                    Solo se puede archivar cuando el stock total es 0.
                  </span>
                )}
              </>
            )}
          </div>

          <button
            type="button"
            onClick={onClose}
            className="rounded-lg bg-slate-900 px-4 py-2 font-semibold text-white hover:bg-slate-800"
          >
            Cerrar
          </button>
        </div>
      </div>

      <ConfirmDialog
        open={confirmArchiveProd}
        variant="danger"
        title="¿Archivar producto?"
        description="El producto se archivará y se liberarán sus códigos de barras para poder reutilizarlos."
        cancelLabel="Cancelar"
        confirmLabel={archivingProd ? "Archivando..." : "Sí, archivar"}
        busy={archivingProd}
        onCancel={() => setConfirmArchiveProd(false)}
        onConfirm={() => void handleArchiveProduct()}
      />
    </div>
  );
}
