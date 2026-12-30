import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  CheckCircleIcon,
  PlusIcon,
  QrCodeIcon,
  TrashIcon,
} from "@heroicons/react/24/outline";
import { formatCents } from "../../../api/tauri";
import { AlertDialog } from "../../../shared/components/AlertDialog";
import { ConfirmDialog } from "../../../shared/components/ConfirmDialog";
import { useBarcodeScanner } from "../../../shared/hooks/useBarcodeScanner";
import {
  type DraftPurchaseDto,
  type DraftPurchaseItemDto,
  formatBackendError,
  purchasesApi,
  type AddDraftItemInput,
  type SupplierDto,
  type UnitDto,
  type UpdateDraftHeaderInput,
  type UpdateDraftItemInput,
} from "../api/purchasesApi";
import { ConfirmPurchaseModal } from "../components/ConfirmPurchaseModal";
import { DraftHeaderForm } from "../components/DraftHeaderForm";
import {
  DraftItemModal,
  type DraftAddModalMode,
  type DraftModalMode,
} from "../components/DraftItemModal";
import { DraftItemsTable } from "../components/DraftItemsTable";
import { DraftMatchPickerModal } from "../components/DraftMatchPickerModal";
import { ALLOW_PRODUCTS_WITHOUT_BARCODE } from "../constants";
import { draftHeaderSchema } from "../schemas";
import {
  getProductLinesInDraft,
  processPurchaseScan,
} from "../utils/draftMatch";
import {
  generateInternalBarcode,
  normalizeBarcodeClient,
} from "../utils/expiryDate";
import type { IvaBps } from "../utils/purchaseLineCost";

interface PurchaseReceivingPageProps {
  onDraftStatusChanged?: () => Promise<void>;
}

export function PurchaseReceivingPage({
  onDraftStatusChanged,
}: PurchaseReceivingPageProps) {
  const scanInputRef = useRef<HTMLInputElement>(null);
  const lookingUpRef = useRef(false);

  const [draft, setDraft] = useState<DraftPurchaseDto | null>(null);
  const [units, setUnits] = useState<UnitDto[]>([]);
  const [suppliers, setSuppliers] = useState<SupplierDto[]>([]);
  const [loading, setLoading] = useState(true);

  const [manualBarcode, setManualBarcode] = useState("");
  const [lookingUp, setLookingUp] = useState(false);
  const [modalMode, setModalMode] = useState<DraftModalMode | null>(null);
  const [pickerState, setPickerState] = useState<{
    scannedBarcode: string;
    items: DraftPurchaseItemDto[];
    addMode: DraftAddModalMode;
  } | null>(null);

  const [busyItemId, setBusyItemId] = useState<string | null>(null);
  const [confirming, setConfirming] = useState(false);
  const [confirmModalOpen, setConfirmModalOpen] = useState(false);
  const [confirmDiscard, setConfirmDiscard] = useState(false);
  const [feedback, setFeedback] = useState<{
    type: "success" | "error";
    text: string;
  } | null>(null);

  const loadAll = useCallback(async () => {
    const [nextDraft, nextUnits, nextSuppliers] = await Promise.all([
      purchasesApi.draftOpen(),
      purchasesApi.unitList(),
      purchasesApi.supplierList(),
    ]);
    setDraft(nextDraft);
    setUnits(nextUnits);
    setSuppliers(nextSuppliers);
  }, []);

  useEffect(() => {
    setLoading(true);
    loadAll()
      .catch((err) =>
        setFeedback({ type: "error", text: formatBackendError(err) }),
      )
      .finally(() => setLoading(false));
  }, [loadAll]);

  const reloadDraft = useCallback(async () => {
    const refreshed = await purchasesApi.draftOpen();
    setDraft(refreshed);
    if (onDraftStatusChanged) {
      await onDraftStatusChanged();
    }
  }, [onDraftStatusChanged]);

  const lastUsedPresentationByProduct = useMemo(() => {
    const map: Record<string, string> = {};
    if (!draft) return map;
    for (const item of draft.items) {
      if (item.productId && item.presentationId) {
        map[item.productId] = item.presentationId;
      }
    }
    return map;
  }, [draft]);

  const isOverlayOpen =
    modalMode !== null ||
    pickerState !== null ||
    confirmModalOpen ||
    confirmDiscard ||
    feedback?.type === "error";

  const focusScanInput = useCallback(() => {
    window.setTimeout(() => scanInputRef.current?.focus(), 40);
  }, []);

  const handleBarcodeLookup = useCallback(
    async (rawCode: string) => {
      const code = rawCode.trim();
      if (
        !code ||
        lookingUpRef.current ||
        isOverlayOpen ||
        confirming ||
        (draft && draft.status !== "OPEN")
      ) {
        return;
      }

      lookingUpRef.current = true;
      setLookingUp(true);
      setFeedback(null);
      try {
        const action = await processPurchaseScan({
          rawCode: code,
          isBusy: false,
          isOverlayOpen,
          draftStatus: draft?.status,
          draftItems: draft?.items ?? [],
          lastUsedPresentationByProduct,
          lookupBarcode: purchasesApi.lookupBarcode,
        });

        if (action.type === "open_edit") {
          setModalMode({
            type: "edit",
            item: action.item,
            addAnotherMode: action.addAnotherMode,
          });
        } else if (action.type === "open_picker") {
          setPickerState({
            scannedBarcode: action.scannedBarcode,
            items: action.items,
            addMode: action.addMode,
          });
        } else if (action.type === "open_add") {
          setModalMode(action.addMode);
        }
        setManualBarcode("");
      } catch (err) {
        setFeedback({ type: "error", text: formatBackendError(err) });
      } finally {
        lookingUpRef.current = false;
        setLookingUp(false);
      }
    },
    [
      isOverlayOpen,
      confirming,
      draft?.status,
      draft?.items,
      lastUsedPresentationByProduct,
    ],
  );

  useBarcodeScanner({
    enabled: !loading && !lookingUp && !isOverlayOpen && !confirming,
    targetInputRef: scanInputRef,
    onScan: ({ barcode }) => {
      void handleBarcodeLookup(barcode);
    },
  });

  async function handleManualLookupSubmit(e: React.FormEvent) {
    e.preventDefault();
    await handleBarcodeLookup(manualBarcode);
  }

  function handleNoBarcodeProduct() {
    if (isOverlayOpen || lookingUpRef.current || confirming) return;
    const code = generateInternalBarcode();
    setModalMode({
      type: "add",
      lookup: {
        kind: "unknown",
        barcode: code,
        barcodeNorm: code,
        imagePath: null,
      },
      reusedNewProduct: null,
      reusedNewPresentationId: null,
      reusedExistingBox: null,
      lastUsedPresentationId: null,
    });
  }

  function handleEditFromRow(item: DraftPurchaseItemDto) {
    if (draft?.status !== "OPEN") return;
    setModalMode({
      type: "edit",
      item,
      addAnotherMode: null,
    });
  }

  async function handleAddAnotherFromEdit() {
    if (modalMode?.type !== "edit") return;
    if (modalMode.addAnotherMode) {
      setModalMode({
        ...modalMode.addAnotherMode,
        initialEmptyQuantity: true,
      });
      return;
    }

    const item = modalMode.item;
    if (item.isNewProduct && item.newProduct) {
      const canonicalNorm = normalizeBarcodeClient(item.barcode);
      setModalMode({
        type: "add",
        lookup: {
          kind: "unknown",
          barcode: item.barcode,
          barcodeNorm: canonicalNorm || item.barcode.trim(),
          imagePath: item.newProduct.imageSourcePath,
        },
        reusedNewProduct: item.newProduct,
        reusedNewPresentationId: item.presentationId,
        reusedExistingBox: null,
        lastUsedPresentationId: null,
        initialEmptyQuantity: true,
      });
      return;
    }

    if (!item.isNewProduct && item.productId) {
      if (item.newPresentation) {
        const bc = item.newPresentation.barcode ?? item.barcode;
        const canonicalNorm = normalizeBarcodeClient(bc);
        setModalMode({
          type: "add",
          lookup: {
            kind: "unknown",
            barcode: bc,
            barcodeNorm: canonicalNorm || bc.trim(),
            imagePath: null,
          },
          reusedNewProduct: null,
          reusedNewPresentationId: null,
          reusedExistingBox: {
            productId: item.productId,
            productName: item.productName,
            unitId: item.unitId,
            unitCode: item.unitCode,
            unitSymbol: item.unitSymbol,
            unitScale: item.unitScale,
            isPerishable: item.isPerishable,
            newPresentation: item.newPresentation,
          },
          lastUsedPresentationId: null,
          initialEmptyQuantity: true,
        });
        return;
      }

      try {
        const res = await purchasesApi.lookupBarcode(item.barcode);
        if (res.kind === "existing") {
          setModalMode({
            type: "add",
            lookup: res,
            reusedNewProduct: null,
            reusedNewPresentationId: null,
            reusedExistingBox: null,
            lastUsedPresentationId: item.presentationId,
            initialEmptyQuantity: true,
          });
          return;
        }
        setFeedback({
          type: "error",
          text: "No se pudo encontrar el producto en el catálogo local para agregar otra línea.",
        });
        setModalMode(null);
      } catch (err) {
        setFeedback({ type: "error", text: formatBackendError(err) });
      }
    }
  }

  async function handleUpdateHeader(input: UpdateDraftHeaderInput) {
    if (!draft) return;
    try {
      const updated = await purchasesApi.draftUpdateHeader(draft.id, input);
      setDraft(updated);
      if (onDraftStatusChanged) await onDraftStatusChanged();
    } catch (err) {
      setFeedback({ type: "error", text: formatBackendError(err) });
    }
  }

  async function applyPendingPriceChanges(
    currentDraftId: string,
    pendingPriceChanges?: Array<{
      presentationId: string;
      priceCents: number | null;
    }>,
  ) {
    if (!pendingPriceChanges || pendingPriceChanges.length === 0) return;
    for (const change of pendingPriceChanges) {
      await purchasesApi.draftSetPrice(
        currentDraftId,
        change.presentationId,
        change.priceCents,
      );
    }
  }

  async function handleAddItem(
    input: AddDraftItemInput,
    pendingPriceChanges?: Array<{
      presentationId: string;
      priceCents: number | null;
    }>,
  ) {
    if (!draft) return;
    await purchasesApi.draftAddItem(draft.id, input);
    await applyPendingPriceChanges(draft.id, pendingPriceChanges);
    await reloadDraft();
    setFeedback({
      type: "success",
      text: "Línea agregada al borrador de ingreso.",
    });
    window.setTimeout(() => scanInputRef.current?.focus(), 40);
  }

  async function handleUpdateItem(
    itemId: string,
    input: UpdateDraftItemInput,
    pendingPriceChanges?: Array<{
      presentationId: string;
      priceCents: number | null;
    }>,
  ) {
    await purchasesApi.draftUpdateItem(itemId, input);
    if (draft) {
      await applyPendingPriceChanges(draft.id, pendingPriceChanges);
    }
    await reloadDraft();
    setFeedback({ type: "success", text: "Línea actualizada." });
    focusScanInput();
  }

  async function handleRemoveItem(itemId: string) {
    setBusyItemId(itemId);
    try {
      await purchasesApi.draftRemoveItem(itemId);
      await reloadDraft();
    } catch (err) {
      setFeedback({ type: "error", text: formatBackendError(err) });
    } finally {
      setBusyItemId(null);
    }
  }

  async function handleDiscardDraft() {
    if (!draft) return;
    setConfirming(true);
    try {
      await purchasesApi.draftDiscard(draft.id);
      setConfirmDiscard(false);
      await reloadDraft();
      setFeedback({
        type: "success",
        text: "Borrador descartado. Se inició uno nuevo en blanco.",
      });
    } catch (err) {
      setFeedback({ type: "error", text: formatBackendError(err) });
    } finally {
      setConfirming(false);
    }
  }

  function handleOpenConfirmModal() {
    if (!draft) return;
    const headerValidation = draftHeaderSchema.safeParse({
      supplierId: draft.supplierId ?? "",
      purchaseDate: draft.purchaseDate ?? "",
      notes: draft.notes ?? "",
    });
    if (!headerValidation.success) {
      setFeedback({
        type: "error",
        text:
          headerValidation.error.issues[0]?.message ??
          "Completá proveedor y fecha antes de cerrar.",
      });
      return;
    }
    if (draft.items.length === 0) {
      setFeedback({
        type: "error",
        text: "Agregá al menos un producto antes de cerrar el ingreso.",
      });
      return;
    }
    setFeedback(null);
    setConfirmModalOpen(true);
  }

  async function handleConfirmPurchase(documentNumber: string | null) {
    if (!draft) return;
    setConfirming(true);
    setFeedback(null);
    try {
      const result = await purchasesApi.purchaseConfirm(
        draft.id,
        documentNumber ?? "",
      );
      setConfirmModalOpen(false);
      await reloadDraft();
      setFeedback({
        type: "success",
        text: `Ingreso cerrado por ${formatCents(result.totalCents)}. Productos nuevos creados: ${result.createdProductsCount}. Stock y lotes actualizados.`,
      });
    } finally {
      setConfirming(false);
    }
  }

  return (
    <div className="flex flex-col gap-4">
      <header className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h2 className="text-base font-semibold text-slate-900">
            Ingreso de mercadería
          </h2>
          <p className="text-xs text-slate-500">
            Escaneá los productos que llegan; los nuevos se dan de alta
            automáticamente al cerrar el ingreso.
          </p>
        </div>

        {draft && (
          <div className="rounded-lg border border-slate-200 bg-white px-3.5 py-2 text-right shadow-xs">
            <p className="text-[11px] text-slate-500">Total del ingreso</p>
            <p className="text-base font-bold text-slate-900">
              {formatCents(draft.totalCents)}
            </p>
          </div>
        )}
      </header>

      {feedback?.type === "success" && (
        <div className="flex items-center justify-between rounded-lg border border-emerald-200 bg-emerald-50 px-4 py-2.5 text-xs font-medium text-emerald-800">
          <span>{feedback.text}</span>
          <button
            type="button"
            onClick={() => setFeedback(null)}
            className="ml-4 font-semibold opacity-70 hover:opacity-100"
          >
            Cerrar
          </button>
        </div>
      )}

      {loading || !draft ? (
        <div className="rounded-xl border border-slate-200 bg-white p-10 text-center text-sm text-slate-500">
          Cargando borrador de ingreso...
        </div>
      ) : (
        <>
          <DraftHeaderForm
            draft={draft}
            suppliers={suppliers}
            disabled={confirming}
            onUpdateHeader={handleUpdateHeader}
            onSupplierCreated={(created) =>
              setSuppliers((prev) => {
                if (prev.some((s) => s.id === created.id)) {
                  return prev;
                }
                return [...prev, created].sort((a, b) =>
                  a.name.localeCompare(b.name),
                );
              })
            }
          />

          <section className="rounded-xl border border-slate-200 bg-white p-4 shadow-xs">
            <form
              onSubmit={handleManualLookupSubmit}
              className="flex flex-wrap items-center gap-2.5"
            >
              <div className="relative min-w-[240px] flex-1">
                <QrCodeIcon className="pointer-events-none absolute top-2.5 left-3 h-4 w-4 text-slate-400" />
                <input
                  ref={scanInputRef}
                  type="text"
                  autoFocus
                  value={manualBarcode}
                  disabled={lookingUp || confirming || isOverlayOpen}
                  onChange={(e) => setManualBarcode(e.target.value)}
                  placeholder="Escaneá un código de barras o escribilo y presioná Enter..."
                  className="w-full rounded-lg border border-slate-300 py-2 pr-3 pl-9 text-sm text-slate-900 placeholder:text-slate-400 focus:border-slate-900 focus:outline-none disabled:bg-slate-100"
                />
              </div>

              <button
                type="submit"
                disabled={
                  lookingUp ||
                  confirming ||
                  isOverlayOpen ||
                  !manualBarcode.trim()
                }
                className="rounded-lg bg-slate-900 px-4 py-2 text-xs font-semibold text-white hover:bg-slate-800 disabled:opacity-40"
              >
                {lookingUp ? "Buscando..." : "Buscar código"}
              </button>

              {ALLOW_PRODUCTS_WITHOUT_BARCODE && (
                <button
                  type="button"
                  disabled={lookingUp || confirming || isOverlayOpen}
                  onClick={handleNoBarcodeProduct}
                  className="inline-flex items-center gap-1.5 rounded-lg border border-slate-300 bg-white px-3.5 py-2 text-xs font-medium text-slate-700 hover:bg-slate-100 disabled:opacity-40"
                >
                  <PlusIcon className="h-4 w-4" />
                  Producto sin código
                </button>
              )}
            </form>
          </section>

          <DraftItemsTable
            items={draft.items}
            busyItemId={busyItemId}
            editingItemId={modalMode?.type === "edit" ? modalMode.item.id : null}
            onEdit={handleEditFromRow}
            onRemove={handleRemoveItem}
          />

          <footer className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-slate-200 bg-white px-4 py-3.5 shadow-xs">
            <div className="flex items-center gap-2">
              <button
                type="button"
                disabled={confirming}
                onClick={() => setConfirmDiscard(true)}
                className="inline-flex items-center gap-1.5 rounded-lg border border-red-200 bg-white px-3.5 py-2 text-xs font-medium text-red-700 hover:bg-red-50 disabled:opacity-40"
              >
                <TrashIcon className="h-4 w-4" />
                Descartar borrador
              </button>
            </div>

            <div className="flex items-center gap-4">
              <div className="text-right text-xs text-slate-500">
                <span>{draft.items.length} líneas · Total </span>
                <strong className="text-sm text-slate-900">
                  {formatCents(draft.totalCents)}
                </strong>
              </div>
              <button
                type="button"
                disabled={confirming || draft.items.length === 0}
                onClick={handleOpenConfirmModal}
                className="inline-flex items-center gap-1.5 rounded-lg bg-emerald-600 px-4 py-2 text-xs font-semibold text-white shadow-xs hover:bg-emerald-700 disabled:cursor-not-allowed disabled:opacity-40"
              >
                <CheckCircleIcon className="h-4 w-4" />
                {confirming ? "Cerrando ingreso..." : "Cerrar ingreso"}
              </button>
            </div>
          </footer>
        </>
      )}

      <DraftMatchPickerModal
        open={pickerState !== null}
        scannedBarcode={pickerState?.scannedBarcode ?? ""}
        items={pickerState?.items ?? []}
        onSelectEdit={(item) => {
          setPickerState(null);
          setModalMode({ type: "edit", item, addAnotherMode: null });
        }}
        onCreateNewLine={() => {
          if (!pickerState) return;
          const nextMode = pickerState.addMode;
          setPickerState(null);
          setModalMode(nextMode);
        }}
        onClose={() => {
          setPickerState(null);
          focusScanInput();
        }}
      />

      <DraftItemModal
        mode={modalMode}
        units={units}
        draftId={draft?.id ?? null}
        defaultIvaBps={(draft?.defaultIvaBps ?? 0) as IvaBps}
        draftItems={draft?.items ?? []}
        draftPriceChanges={draft?.priceChanges ?? []}
        onClose={() => {
          setModalMode(null);
          focusScanInput();
        }}
        onAdd={handleAddItem}
        onUpdate={handleUpdateItem}
        onAddAnother={
          modalMode?.type === "edit" &&
          draft &&
          getProductLinesInDraft(draft.items, modalMode.item).length === 1
            ? () => void handleAddAnotherFromEdit()
            : undefined
        }
      />

      <ConfirmPurchaseModal
        open={confirmModalOpen}
        draft={draft}
        onClose={() => setConfirmModalOpen(false)}
        onConfirm={handleConfirmPurchase}
      />

      <ConfirmDialog
        open={confirmDiscard}
        variant="danger"
        title="¿Descartar borrador?"
        description="Se van a eliminar todas las líneas y cambios pendientes de este ingreso."
        cancelLabel="Cancelar"
        confirmLabel={confirming ? "Descartando..." : "Descartar"}
        busy={confirming}
        onCancel={() => setConfirmDiscard(false)}
        onConfirm={() => void handleDiscardDraft()}
      />

      <AlertDialog
        open={feedback?.type === "error"}
        title="Atención"
        message={feedback?.type === "error" ? feedback.text : ""}
        variant="error"
        onClose={() => setFeedback(null)}
      />
    </div>
  );
}
