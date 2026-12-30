import { useEffect, useMemo, useRef, useState } from "react";
import {
  ExclamationTriangleIcon,
  MagnifyingGlassIcon,
  PhotoIcon,
  PlusIcon,
  TrashIcon,
  XMarkIcon,
} from "@heroicons/react/24/outline";
import { productsApi, type PriceCheckResultDto } from "../../products/api/productsApi";
import { ConfirmDialog } from "../../../shared/components/ConfirmDialog";
import { formatCents } from "../../../api/tauri";
import {
  defaultBoxPresentationName,
  evaluateBoxPricing,
  isAutoBoxPresentationName,
  shouldSearchExistingProducts,
} from "../utils/boxPricing";
import { evaluateCostAlert } from "../utils/costAlert";
import {
  formatBackendError,
  purchasesApi,
  toLocalAssetUrl,
  type AddDraftItemInput,
  type CostAlertPreviewDto,
  type DraftPriceChangeDto,
  type DraftPurchaseItemDto,
  type NewPresentationInput,
  type NewProductInput,
  type NewProductPresentationInput,
  type PresentationDto,
  type ProductForPresentationSearchDto,
  type UnitDto,
  type UpdateDraftItemInput,
} from "../api/purchasesApi";
import { newPresentationSchema, newProductSchema } from "../schemas";
import {
  getProductLinesInDraft,
  matchesBarcodeClient,
  type DraftAddModalMode,
  type ReusedExistingBoxMatch,
} from "../utils/draftMatch";
import {
  addBoxRowToTable,
  buildRowsForSelectedExistingProduct,
  canAddBoxRow,
  canAssignScannedBarcodeToRow,
  createInitialNewProductRows,
  removeBoxRowFromTable,
  selectScannedRow,
  shouldShowScannedRadioColumn,
  validateTableBarcodes,
  type UnifiedPresRow,
} from "../utils/unifiedPresentationForm";
import {
  centsToPesosInput,
  formatExpiryDateInput,
  formatMoneyCents,
  formatStockWithPacks,
  fromBaseQuantity,
  isoDateToDisplay,
  parseFastExpiryDate,
  pesosInputToCents,
  toBaseQuantity,
  unitCostMcentsToSaleUnitCents,
  validateExpiryFieldOnBlurWithCode,
} from "../utils/expiryDate";
import {
  bpsToPercentInput,
  computePurchaseLineCost,
  formatBpsPercent,
  IVA_OPTIONS,
  netInputForTargetFinalCents,
  percentInputToBps,
  type CostInputMode,
  type IvaBps,
} from "../utils/purchaseLineCost";

export type { DraftAddModalMode, ReusedExistingBoxMatch };

export interface DraftEditModalMode {
  type: "edit";
  item: DraftPurchaseItemDto;
  addAnotherMode?: DraftAddModalMode | null;
}

export type DraftModalMode = DraftAddModalMode | DraftEditModalMode;

export interface PendingDraftPriceChange {
  presentationId: string;
  priceCents: number | null;
}

interface DraftItemModalProps {
  mode: DraftModalMode | null;
  units: UnitDto[];
  draftId: string | null;
  defaultIvaBps?: IvaBps;
  draftItems: DraftPurchaseItemDto[];
  draftPriceChanges: DraftPriceChangeDto[];
  onClose: () => void;
  onAdd: (
    input: AddDraftItemInput,
    pendingPriceChanges?: PendingDraftPriceChange[],
  ) => Promise<void>;
  onUpdate: (
    itemId: string,
    input: UpdateDraftItemInput,
    pendingPriceChanges?: PendingDraftPriceChange[],
  ) => Promise<void>;
  onAddAnother?: () => void;
}

interface SelectablePresentationOption {
  id: string;
  name: string;
  unitsPerPack: number;
  barcode: string | null;
  isBase: boolean;
  salePriceCents: number | null;
  isNewInline?: boolean;
}

function makeUuid(): string {
  if (typeof crypto !== "undefined" && typeof crypto.randomUUID === "function") {
    return crypto.randomUUID();
  }
  return `pres-${Date.now()}-${Math.floor(Math.random() * 100000)}`;
}

function buildModalSnapshot(fields: {
  name: string;
  brand: string;
  unitId: string;
  isPerishable: boolean;
  tableRows: UnifiedPresRow[];
  scannedRowId: string | null;
  arrivedPresId: string | null;
  selectedPresId: string | null;
  inlineNewBoxEnabled: boolean;
  selectedBoxProductId: string | null;
  newPresName: string;
  newPresUnits: string;
  newPresBarcode: string;
  newPresSalePesos: string;
  qtyInput: string;
  costPesos: string;
  costInputMode: CostInputMode;
  discountInput: string;
  ivaBps: IvaBps;
  expiryInput: string;
  panelPriceInputs: Record<string, string>;
}): string {
  const sortedPrices = Object.entries(fields.panelPriceInputs)
    .filter(([, v]) => v.trim() !== "")
    .sort(([a], [b]) => a.localeCompare(b));
  return JSON.stringify({ ...fields, panelPriceInputs: sortedPrices });
}

export function DraftItemModal({
  mode,
  units,
  draftId,
  defaultIvaBps = 0,
  draftItems,
  draftPriceChanges,
  onClose,
  onAdd,
  onUpdate,
  onAddAnother,
}: DraftItemModalProps) {
  const quantityRef = useRef<HTMLInputElement>(null);
  const costRef = useRef<HTMLInputElement>(null);
  const expiryRef = useRef<HTMLInputElement>(null);

  // Unified alta form state (unknown / catalog / new product / search-existing)
  const [tableRows, setTableRows] = useState<UnifiedPresRow[]>([]);
  const [scannedRowId, setScannedRowId] = useState<string | null>(null);
  const [arrivedPresId, setArrivedPresId] = useState<string | null>(null);
  const [showExistingSearch, setShowExistingSearch] = useState(false);

  // New product fields
  const [name, setName] = useState("");
  const [brand, setBrand] = useState("");
  const [brandHint, setBrandHint] = useState<string | null>(null);
  const [catalogQtyHint, setCatalogQtyHint] = useState<string | null>(null);
  const [categoriesHint, setCategoriesHint] = useState<string | null>(null);
  const [unitId, setUnitId] = useState("");
  const [isPerishable, setIsPerishable] = useState(true);
  const [imageSourcePath, setImageSourcePath] = useState<string | null>(null);

  // Existing product presentation selection / inline new box
  const [selectedPresId, setSelectedPresId] = useState<string | null>(null);
  const [showPresSelectorManual, setShowPresSelectorManual] = useState(false);
  const [inlineNewBoxEnabled, setInlineNewBoxEnabled] = useState(false);

  // Existing product search + inline box form state
  const [boxSearchQuery, setBoxSearchQuery] = useState("");
  const [boxSearchResults, setBoxSearchResults] = useState<
    ProductForPresentationSearchDto[]
  >([]);
  const [boxSearchLoading, setBoxSearchLoading] = useState(false);
  const [selectedBoxProduct, setSelectedBoxProduct] =
    useState<ProductForPresentationSearchDto | null>(null);
  const [newPresId, setNewPresId] = useState<string>(() => makeUuid());
  const [newPresName, setNewPresName] = useState("Caja x 12");
  const [newPresUnits, setNewPresUnits] = useState("12");
  const [newPresBarcode, setNewPresBarcode] = useState("");
  const [newPresSalePesos, setNewPresSalePesos] = useState("");

  // Line quantity, cost & expiry
  const [qtyInput, setQtyInput] = useState("1");
  const [costPesos, setCostPesos] = useState("");
  const [costInputMode, setCostInputMode] = useState<CostInputMode>("PACK");
  const [discountInput, setDiscountInput] = useState("");
  const [ivaBps, setIvaBps] = useState<IvaBps>(0);
  const [expiryInput, setExpiryInput] = useState("");
  const [panelPriceInputs, setPanelPriceInputs] = useState<
    Record<string, string>
  >({});
  const [costPreview, setCostPreview] = useState<CostAlertPreviewDto | null>(
    null,
  );
  const [boxPriceCheckResult, setBoxPriceCheckResult] =
    useState<PriceCheckResultDto | null>(null);
  const [expiryError, setExpiryError] = useState<string | null>(null);
  const [expiryErrorCode, setExpiryErrorCode] = useState<
    "EXPIRY_INVALID" | "EXPIRY_IN_PAST" | "EXPIRY_REQUIRED" | null
  >(null);
  const [confirmDiscardChanges, setConfirmDiscardChanges] = useState(false);
  const [submitting, setSubmitting] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [imgBroken, setImgBroken] = useState(false);
  const initialSnapshotRef = useRef<string>("");

  const defaultUnitId =
    units.find((u) => u.code === "UNIT")?.id ?? units[0]?.id ?? "";

  // Initialize form whenever mode changes
  useEffect(() => {
    if (!mode) return;
    setError(null);
    setExpiryError(null);
    setExpiryErrorCode(null);
    setConfirmDiscardChanges(false);
    setImgBroken(false);
    setShowPresSelectorManual(false);
    setShowExistingSearch(false);

    let initName = "";
    let initBrand = "";
    let initUnitId = defaultUnitId;
    let initIsPerishable = true;
    let initTableRows: UnifiedPresRow[] = [];
    let initScannedRowId: string | null = null;
    let initArrivedPresId: string | null = null;
    let initSelectedPresId: string | null = null;
    let initInlineNewBoxEnabled = false;
    let initSelectedBoxProductId: string | null = null;
    let initNewPresName = "Caja x 12";
    let initNewPresUnits = "12";
    let initNewPresBarcode = "";
    let initNewPresSalePesos = "";
    let initQtyInput =
      mode.type === "add" && mode.initialEmptyQuantity ? "" : "1";
    let initCostPesos = "";
    let initCostInputMode: CostInputMode = "PACK";
    let initDiscountInput = "";
    let initIvaBps: IvaBps = defaultIvaBps;
    let initExpiryInput = "";
    let initExistingProdId: string | null = null;

    if (mode.type === "edit") {
      const it = mode.item;
      initName = it.productName;
      initUnitId = it.unitId;
      initIsPerishable = it.isPerishable;
      setBrandHint(null);
      setCatalogQtyHint(null);
      setCategoriesHint(null);
      setImageSourcePath(
        it.newProduct?.imageSourcePath ?? it.imagePreviewPath ?? null,
      );

      if (it.newProduct) {
        initBrand = it.newProduct.brand ?? "";
        const basePres =
          it.newProduct.presentations.find((p) => p.isBase) ??
          it.newProduct.presentations[0];
        const bid = basePres?.id ?? makeUuid();

        if (it.newProduct.unitBarcodeIsNull) {
          const matchedBox =
            it.newProduct.presentations.find(
              (p) =>
                !p.isBase &&
                (matchesBarcodeClient(p.barcode, it.barcode) ||
                  p.id === it.presentationId),
            ) ?? it.newProduct.presentations.find((p) => !p.isBase);
          initScannedRowId = matchedBox?.id ?? bid;
        } else {
          initScannedRowId = bid;
        }

        initTableRows = it.newProduct.presentations.map((p) => {
          const pid = p.id ?? (p.isBase ? bid : makeUuid());
          const holdsScanned = pid === initScannedRowId;
          const explicitBarcode = p.isBase
            ? (it.newProduct?.barcode ?? "")
            : (p.barcode ?? "");
          return {
            id: pid,
            name: p.name,
            unitsPerPack: String(p.unitsPerPack),
            salePricePesos: centsToPesosInput(p.salePriceCents),
            barcode: holdsScanned ? "" : explicitBarcode,
            isBase: p.isBase,
            isExisting: false,
            existingSalePriceCents: null,
          };
        });
        initArrivedPresId = it.presentationId ?? initScannedRowId;
        initSelectedPresId = it.presentationId ?? bid;
      } else {
        initSelectedPresId = it.presentationId;
      }

      if (it.newPresentation) {
        initInlineNewBoxEnabled = !it.isNewProduct;
        setNewPresId(it.newPresentation.id ?? makeUuid());
        initNewPresName = it.newPresentation.name;
        initNewPresUnits = String(it.newPresentation.unitsPerPack);
        initNewPresBarcode = it.newPresentation.barcode ?? "";
        initNewPresSalePesos = centsToPesosInput(
          it.newPresentation.salePriceCents,
        );
      } else {
        setNewPresId(makeUuid());
      }

      setSelectedBoxProduct(null);
      setBoxSearchQuery("");
      initQtyInput =
        it.unitScale > 1
          ? String(fromBaseQuantity(it.packCount, it.unitScale))
          : String(it.packCount);
      initCostPesos = centsToPesosInput(it.costInputCents);
      initCostInputMode = it.costInputMode ?? "PACK";
      initDiscountInput = bpsToPercentInput(it.discountBps ?? 0);
      initIvaBps = (it.ivaBps ?? 0) as IvaBps;
      initExpiryInput = isoDateToDisplay(it.expiryDate);
      if (!it.isNewProduct && it.productId) {
        initExistingProdId = it.productId;
      }
    } else if (mode.lookup.kind === "existing") {
      const p = mode.lookup;
      initName = p.name;
      initUnitId = p.unitId;
      initIsPerishable = p.isPerishable;
      setBrandHint(null);
      setCatalogQtyHint(null);
      setCategoriesHint(null);
      setImageSourcePath(p.imagePath);
      setSelectedBoxProduct(null);
      setBoxSearchQuery("");

      const basePres =
        p.presentations.find((pr) => pr.isBase) ?? p.presentations[0];
      const preferredPres =
        (p.matchedPresentationId
          ? p.presentations.find((pr) => pr.id === p.matchedPresentationId)
          : null) ??
        (mode.lastUsedPresentationId
          ? p.presentations.find((pr) => pr.id === mode.lastUsedPresentationId)
          : null) ??
        basePres;

      initSelectedPresId = preferredPres?.id ?? null;
      if (p.unitCostMcents != null && preferredPres) {
        const estimatedPackCost = unitCostMcentsToSaleUnitCents(
          p.unitCostMcents,
          p.unitScale,
          preferredPres.unitsPerPack,
        );
        initCostPesos = centsToPesosInput(
          netInputForTargetFinalCents(estimatedPackCost, defaultIvaBps),
        );
      }
      initExistingProdId = p.productId;
    } else if (mode.reusedExistingBox) {
      const rb = mode.reusedExistingBox;
      initExistingProdId = rb.productId;
      initName = rb.productName;
      initUnitId = rb.unitId;
      initIsPerishable = rb.isPerishable;
      initSelectedBoxProductId = rb.productId;
      setBrandHint(null);
      setCatalogQtyHint(null);
      setCategoriesHint(null);
      setImageSourcePath(null);
      setSelectedBoxProduct({
        id: rb.productId,
        name: rb.productName,
        barcode: rb.newPresentation.productBarcode ?? null,
        unitCode: rb.unitCode,
        unitSymbol: rb.unitSymbol,
        unitScale: rb.unitScale,
        isPerishable: rb.isPerishable,
        stockQuantity: 0,
        hasUnitBarcode: Boolean(rb.newPresentation.productBarcode),
        presentations: [],
      });
      const reusedId = rb.newPresentation.id ?? makeUuid();
      setNewPresId(reusedId);
      initNewPresName = rb.newPresentation.name;
      initNewPresUnits = String(rb.newPresentation.unitsPerPack);
      initNewPresBarcode = rb.newPresentation.barcode ?? mode.lookup.barcode;
      initNewPresSalePesos = centsToPesosInput(
        rb.newPresentation.salePriceCents,
      );
      initTableRows = [
        {
          id: reusedId,
          name: rb.newPresentation.name,
          unitsPerPack: String(rb.newPresentation.unitsPerPack),
          salePricePesos: centsToPesosInput(rb.newPresentation.salePriceCents),
          barcode: "",
          isBase: false,
          isExisting: false,
          existingSalePriceCents: rb.newPresentation.salePriceCents,
        },
      ];
      initScannedRowId = reusedId;
      initArrivedPresId = reusedId;
    } else if (mode.reusedNewProduct) {
      const np = mode.reusedNewProduct;
      initName = np.name;
      initBrand = np.brand ?? "";
      initUnitId = np.unitId;
      initIsPerishable = np.isPerishable;
      setBrandHint(null);
      setCatalogQtyHint(null);
      setCategoriesHint(null);
      const basePres =
        np.presentations.find((pr) => pr.isBase) ?? np.presentations[0];
      const bid = basePres?.id ?? makeUuid();
      if (np.unitBarcodeIsNull) {
        const matchedBox =
          np.presentations.find(
            (pr) =>
              !pr.isBase &&
              (matchesBarcodeClient(pr.barcode, mode.lookup.barcode) ||
                pr.id === mode.reusedNewPresentationId),
          ) ?? np.presentations.find((pr) => !pr.isBase);
        initScannedRowId = matchedBox?.id ?? bid;
      } else {
        initScannedRowId = bid;
      }
      initTableRows = np.presentations.map((pr) => {
        const pid = pr.id ?? (pr.isBase ? bid : makeUuid());
        const explicitBarcode = pr.isBase
          ? (np.barcode ?? "")
          : (pr.barcode ?? "");
        return {
          id: pid,
          name: pr.name,
          unitsPerPack: String(pr.unitsPerPack),
          salePricePesos: centsToPesosInput(pr.salePriceCents),
          barcode: pid === initScannedRowId ? "" : explicitBarcode,
          isBase: pr.isBase,
          isExisting: true,
          existingSalePriceCents: pr.salePriceCents,
        };
      });
      initArrivedPresId =
        mode.reusedNewPresentationId ?? initScannedRowId ?? bid;
      setImageSourcePath(np.imageSourcePath);
      setSelectedBoxProduct(null);
    } else if (mode.lookup.kind === "catalog") {
      const c = mode.lookup;
      initName = c.name;
      initBrand = c.brand ?? "";
      setBrandHint(c.brand);
      setCatalogQtyHint(c.quantity);
      setCategoriesHint(c.categories);
      const bid = makeUuid();
      const defaultUName =
        units.find((u) => u.id === defaultUnitId)?.name ?? "Unidad";
      initTableRows = createInitialNewProductRows(bid, defaultUName);
      initScannedRowId = bid;
      initArrivedPresId = bid;
      setImageSourcePath(c.imagePath);
      setSelectedBoxProduct(null);
      setBoxSearchQuery("");
      setBoxSearchResults([]);
      setNewPresId(makeUuid());
      initNewPresBarcode = c.barcode;
    } else {
      setBrandHint(null);
      setCatalogQtyHint(null);
      setCategoriesHint(null);
      const bid = makeUuid();
      const defaultUName =
        units.find((u) => u.id === defaultUnitId)?.name ?? "Unidad";
      initTableRows = createInitialNewProductRows(bid, defaultUName);
      initScannedRowId = bid;
      initArrivedPresId = bid;
      setImageSourcePath(mode.lookup.imagePath);
      setSelectedBoxProduct(null);
      setBoxSearchQuery("");
      setBoxSearchResults([]);
      setNewPresId(makeUuid());
      initNewPresBarcode = mode.lookup.barcode;
    }

    setName(initName);
    setBrand(initBrand);
    setUnitId(initUnitId);
    setIsPerishable(initIsPerishable);
    setTableRows(initTableRows);
    setScannedRowId(initScannedRowId);
    setArrivedPresId(initArrivedPresId);
    setSelectedPresId(initSelectedPresId);
    setInlineNewBoxEnabled(initInlineNewBoxEnabled);
    setNewPresName(initNewPresName);
    setNewPresUnits(initNewPresUnits);
    setNewPresBarcode(initNewPresBarcode);
    setNewPresSalePesos(initNewPresSalePesos);
    const initPanelPriceInputs: Record<string, string> = {};
    if (initExistingProdId) {
      for (const dc of draftPriceChanges) {
        if (dc.productId === initExistingProdId) {
          initPanelPriceInputs[dc.presentationId] = centsToPesosInput(
            dc.newPriceCents,
          );
        }
      }
    }

    setQtyInput(initQtyInput);
    setCostPesos(initCostPesos);
    setCostInputMode(initCostInputMode);
    setDiscountInput(initDiscountInput);
    setIvaBps(initIvaBps);
    setExpiryInput(initExpiryInput);
    setPanelPriceInputs(initPanelPriceInputs);
    setBoxPriceCheckResult(null);

    initialSnapshotRef.current = buildModalSnapshot({
      name: initName,
      brand: initBrand,
      unitId: initUnitId,
      isPerishable: initIsPerishable,
      tableRows: initTableRows,
      scannedRowId: initScannedRowId,
      arrivedPresId: initArrivedPresId,
      selectedPresId: initSelectedPresId,
      inlineNewBoxEnabled: initInlineNewBoxEnabled,
      selectedBoxProductId: initSelectedBoxProductId,
      newPresName: initNewPresName,
      newPresUnits: initNewPresUnits,
      newPresBarcode: initNewPresBarcode,
      newPresSalePesos: initNewPresSalePesos,
      qtyInput: initQtyInput,
      costPesos: initCostPesos,
      costInputMode: initCostInputMode,
      discountInput: initDiscountInput,
      ivaBps: initIvaBps,
      expiryInput: initExpiryInput,
      panelPriceInputs: initPanelPriceInputs,
    });

    const timer = window.setTimeout(() => {
      quantityRef.current?.focus();
      quantityRef.current?.select();
    }, 30);
    return () => window.clearTimeout(timer);
  }, [mode, defaultUnitId, defaultIvaBps]);

  const rawModeBarcode =
    mode?.type === "edit" ? mode.item.barcode : (mode?.lookup.barcode ?? "");
  const isInternalBarcode = rawModeBarcode
    .trim()
    .toUpperCase()
    .startsWith("INT-");
  const isExistingProduct =
    (mode?.type === "add" && mode.lookup.kind === "existing") ||
    (mode?.type === "edit" && !mode.item.isNewProduct);
  const isReusedNewProduct =
    mode?.type === "add" &&
    mode.lookup.kind !== "existing" &&
    mode.reusedNewProduct !== null;
  const isReusedExistingBox =
    mode?.type === "add" && mode.reusedExistingBox !== null;
  const isUnknownAddFlow =
    mode?.type === "add" &&
    mode.lookup.kind !== "existing" &&
    !isReusedNewProduct &&
    !isReusedExistingBox;
  const isBoxExistingFlow = selectedBoxProduct !== null;

  // Search existing UNIT products only when user opens search and types >= 2 chars
  useEffect(() => {
    if (!showExistingSearch || isExistingProduct || isReusedExistingBox) return;
    if (!shouldSearchExistingProducts(boxSearchQuery)) {
      setBoxSearchResults([]);
      setBoxSearchLoading(false);
      return;
    }
    let cancelled = false;
    setBoxSearchLoading(true);
    const timer = window.setTimeout(() => {
      purchasesApi
        .productSearchForBox(boxSearchQuery)
        .then((res) => {
          if (!cancelled) {
            setBoxSearchResults(res);
          }
        })
        .catch(() => {
          if (!cancelled) {
            setBoxSearchResults([]);
          }
        })
        .finally(() => {
          if (!cancelled) setBoxSearchLoading(false);
        });
    }, 150);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [showExistingSearch, isExistingProduct, isReusedExistingBox, boxSearchQuery]);

  // Populate presentations when reusing a pending box of an existing product
  useEffect(() => {
    if (!isReusedExistingBox || mode?.type !== "add" || !mode.reusedExistingBox) {
      return;
    }
    const prodId = mode.reusedExistingBox.productId;
    let cancelled = false;
    purchasesApi
      .presentationList(prodId)
      .then((list) => {
        if (cancelled) return;
        setSelectedBoxProduct((prev) =>
          prev && prev.id === prodId ? { ...prev, presentations: list } : prev,
        );
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [isReusedExistingBox, mode]);

  // Load existing product presentations if editing an existing-product line
  const [editExistingPresentations, setEditExistingPresentations] = useState<
    PresentationDto[]
  >([]);
  useEffect(() => {
    if (mode?.type !== "edit" || mode.item.isNewProduct || !mode.item.productId) {
      setEditExistingPresentations([]);
      return;
    }
    let cancelled = false;
    purchasesApi
      .presentationList(mode.item.productId)
      .then((list) => {
        if (!cancelled) setEditExistingPresentations(list);
      })
      .catch(() => {
        if (!cancelled) setEditExistingPresentations([]);
      });
    return () => {
      cancelled = true;
    };
  }, [mode]);

  const activeUnit =
    units.find((u) => u.id === unitId) ??
    units.find((u) => u.code === "UNIT") ??
    units[0];
  const unitScale = isBoxExistingFlow
    ? (selectedBoxProduct?.unitScale ?? 1)
    : (activeUnit?.scale ?? 1);
  const unitSymbol = isBoxExistingFlow
    ? (selectedBoxProduct?.unitSymbol ?? "un")
    : (activeUnit?.symbol ?? "un");
  const effectiveIsPerishable = isBoxExistingFlow
    ? (selectedBoxProduct?.isPerishable ?? true)
    : isPerishable;

  const canEditProductDefinition =
    !isExistingProduct && !isReusedNewProduct && !isBoxExistingFlow;

  // Build available presentation options for the selector
  const presentationOptions = useMemo<SelectablePresentationOption[]>(() => {
    if (!mode) return [];
    if (mode.type === "add" && mode.lookup.kind === "existing") {
      const fromDb: SelectablePresentationOption[] =
        mode.lookup.presentations.map((pr) => ({
          id: pr.id,
          name: pr.name,
          unitsPerPack: pr.unitsPerPack,
          barcode: pr.barcode,
          isBase: pr.isBase,
          salePriceCents: pr.salePriceCents,
        }));
      // Include any newPresentation already defined in current draft for same productId
      const existingIds = new Set(fromDb.map((x) => x.id));
      for (const di of draftItems) {
        if (
          di.productId === mode.lookup.productId &&
          di.newPresentation &&
          di.newPresentation.id &&
          !existingIds.has(di.newPresentation.id)
        ) {
          existingIds.add(di.newPresentation.id);
          fromDb.push({
            id: di.newPresentation.id,
            name: di.newPresentation.name,
            unitsPerPack: di.newPresentation.unitsPerPack,
            barcode: di.newPresentation.barcode,
            isBase: false,
            salePriceCents: di.newPresentation.salePriceCents,
            isNewInline: true,
          });
        }
      }
      return fromDb;
    }

    if (mode.type === "edit" && !mode.item.isNewProduct) {
      const fromDb: SelectablePresentationOption[] =
        editExistingPresentations.map((pr) => ({
          id: pr.id,
          name: pr.name,
          unitsPerPack: pr.unitsPerPack,
          barcode: pr.barcode,
          isBase: pr.isBase,
          salePriceCents: pr.salePriceCents,
        }));
      const existingIds = new Set(fromDb.map((x) => x.id));
      for (const di of draftItems) {
        if (
          di.productId === mode.item.productId &&
          di.newPresentation &&
          di.newPresentation.id &&
          !existingIds.has(di.newPresentation.id)
        ) {
          existingIds.add(di.newPresentation.id);
          fromDb.push({
            id: di.newPresentation.id,
            name: di.newPresentation.name,
            unitsPerPack: di.newPresentation.unitsPerPack,
            barcode: di.newPresentation.barcode,
            isBase: false,
            salePriceCents: di.newPresentation.salePriceCents,
            isNewInline: true,
          });
        }
      }
      if (mode.item.newPresentation && mode.item.newPresentation.id) {
        const npId = mode.item.newPresentation.id;
        if (!fromDb.some((x) => x.id === npId)) {
          fromDb.push({
            id: npId,
            name: mode.item.newPresentation.name,
            unitsPerPack: mode.item.newPresentation.unitsPerPack,
            barcode: mode.item.newPresentation.barcode,
            isBase: false,
            salePriceCents: mode.item.newPresentation.salePriceCents,
            isNewInline: true,
          });
        }
      }
      return fromDb;
    }

    return [];
  }, [mode, draftItems, editExistingPresentations]);

  const activePresentation = useMemo<SelectablePresentationOption | null>(() => {
    if (inlineNewBoxEnabled && isExistingProduct) {
      const unitsNum = Number.parseInt(newPresUnits, 10);
      return {
        id: newPresId,
        name: newPresName.trim() || "Caja",
        unitsPerPack: Number.isFinite(unitsNum) && unitsNum >= 2 ? unitsNum : 1,
        barcode: newPresBarcode.trim() || null,
        isBase: false,
        salePriceCents: pesosInputToCents(newPresSalePesos),
      };
    }
    if (presentationOptions.length === 0) return null;
    return (
      presentationOptions.find((p) => p.id === selectedPresId) ??
      presentationOptions[0]
    );
  }, [
    inlineNewBoxEnabled,
    isExistingProduct,
    newPresId,
    newPresName,
    newPresUnits,
    newPresBarcode,
    newPresSalePesos,
    presentationOptions,
    selectedPresId,
  ]);

  // Rule 3.1: show selector automatically if matchedPresentationId is null (e.g. unit barcode with codeless boxes)
  const shouldShowPresentationSelector =
    isExistingProduct &&
    !inlineNewBoxEnabled &&
    presentationOptions.length > 1 &&
    (showPresSelectorManual ||
      (mode?.type === "add" &&
        mode.lookup.kind === "existing" &&
        mode.lookup.matchedPresentationId === null) ||
      mode?.type === "edit");

  function handleSelectPresentation(option: SelectablePresentationOption) {
    setInlineNewBoxEnabled(false);
    setSelectedPresId(option.id);
    if (option.unitsPerPack <= 1 && costInputMode === "UNIT") {
      setCostInputMode("PACK");
    }
    if (
      mode?.type === "add" &&
      mode.lookup.kind === "existing" &&
      mode.lookup.unitCostMcents != null &&
      costInputMode !== "SUBTOTAL"
    ) {
      const targetUnits =
        costInputMode === "UNIT" && option.unitsPerPack > 1
          ? 1
          : option.unitsPerPack;
      const est = unitCostMcentsToSaleUnitCents(
        mode.lookup.unitCostMcents,
        mode.lookup.unitScale,
        targetUnits,
      );
      setCostPesos(centsToPesosInput(netInputForTargetFinalCents(est, ivaBps)));
    }
  }

  // Keyboard shortcuts (1..9 outside inputs or Alt+1..9 anywhere, plus ArrowUp/ArrowDown when selector is open)
  useEffect(() => {
    if (!mode || !shouldShowPresentationSelector) return;
    function onKeyDown(e: KeyboardEvent) {
      if (presentationOptions.length <= 1) return;
      const target = e.target as HTMLElement | null;
      const isInputFocused =
        target?.tagName === "INPUT" ||
        target?.tagName === "TEXTAREA" ||
        target?.tagName === "SELECT";

      if (
        (e.altKey || !isInputFocused) &&
        e.key >= "1" &&
        e.key <= "9"
      ) {
        const idx = Number.parseInt(e.key, 10) - 1;
        const opt = presentationOptions[idx];
        if (opt) {
          e.preventDefault();
          handleSelectPresentation(opt);
        }
      }
    }
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  });

  const currentSnapshot = buildModalSnapshot({
    name,
    brand,
    unitId,
    isPerishable,
    tableRows,
    scannedRowId,
    arrivedPresId,
    selectedPresId,
    inlineNewBoxEnabled,
    selectedBoxProductId: selectedBoxProduct?.id ?? null,
    newPresName,
    newPresUnits,
    newPresBarcode,
    newPresSalePesos,
    qtyInput,
    costPesos,
    costInputMode,
    discountInput,
    ivaBps,
    expiryInput,
    panelPriceInputs,
  });
  const isDirty = mode !== null && currentSnapshot !== initialSnapshotRef.current;

  function requestClose() {
    if (submitting) return;
    if (isDirty) {
      setConfirmDiscardChanges(true);
    } else {
      onClose();
    }
  }

  function buildPanelPricesMap(
    inputs: Record<string, string>,
  ): Record<string, number> {
    const map: Record<string, number> = {};
    for (const [presId, raw] of Object.entries(inputs)) {
      const trimmed = raw.trim();
      if (trimmed === "") continue;
      const parsed = pesosInputToCents(trimmed);
      if (parsed !== null && parsed >= 0) {
        map[presId] = parsed;
      }
    }
    return map;
  }

  const existingPreviewProductId =
    mode?.type === "edit" && !mode.item.isNewProduct
      ? mode.item.productId
      : mode?.type === "add" && mode.lookup.kind === "existing"
        ? mode.lookup.productId
        : null;
  const existingPreviewPresId =
    isExistingProduct &&
    !inlineNewBoxEnabled &&
    activePresentation &&
    !activePresentation.isNewInline
      ? activePresentation.id
      : null;

  const previewArrivedUnifiedRow = !isExistingProduct
    ? (tableRows.find((r) => r.id === arrivedPresId) ??
      tableRows.find((r) => r.id === scannedRowId) ??
      tableRows[0] ??
      null)
    : null;
  const previewArrivedUnitsPerPack = (() => {
    const parsed = Number.parseInt(
      previewArrivedUnifiedRow?.unitsPerPack ?? "1",
      10,
    );
    return Number.isFinite(parsed) && parsed >= 1 ? parsed : 1;
  })();
  const previewActiveUnitsPerPack =
    unitScale > 1
      ? 1
      : isExistingProduct
        ? (activePresentation?.unitsPerPack ?? 1)
        : previewArrivedUnitsPerPack;
  const effectiveCostInputModeForPreview: CostInputMode =
    (unitScale > 1 || previewActiveUnitsPerPack <= 1) &&
    costInputMode === "UNIT"
      ? "PACK"
      : costInputMode;

  useEffect(() => {
    if (!mode || !existingPreviewProductId || !existingPreviewPresId) {
      setCostPreview(null);
      return;
    }
    const parsedRawCost = pesosInputToCents(costPesos);
    const parsedDiscBps = percentInputToBps(discountInput);
    const parsedQtyPreview = Number.parseFloat(qtyInput.replace(",", "."));
    const previewPackCnt =
      unitScale > 1
        ? Number.isFinite(parsedQtyPreview) && parsedQtyPreview > 0
          ? toBaseQuantity(parsedQtyPreview, unitScale)
          : 1
        : Number.isFinite(parsedQtyPreview) && parsedQtyPreview > 0
          ? Math.round(parsedQtyPreview)
          : 1;
    const effectivePackCost =
      parsedRawCost !== null && parsedRawCost >= 0
        ? computePurchaseLineCost({
            packCount: previewPackCnt,
            unitsPerPack: previewActiveUnitsPerPack,
            unitScale,
            costInputMode: effectiveCostInputModeForPreview,
            costInputCents: parsedRawCost,
            discountBps: parsedDiscBps ?? 0,
            ivaBps,
          }).effectivePackCostCents
        : 0;
    const draftPricesMap = buildPanelPricesMap(panelPriceInputs);

    let cancelled = false;
    const timer = window.setTimeout(() => {
      purchasesApi
        .costAlertPreview(
          existingPreviewProductId,
          existingPreviewPresId,
          effectivePackCost,
          draftId,
          Object.keys(draftPricesMap).length > 0 ? draftPricesMap : undefined,
        )
        .then((res) => {
          if (!cancelled) {
            setCostPreview(res);
          }
        })
        .catch(() => {
          if (!cancelled) {
            setCostPreview(null);
          }
        });
    }, 150);

    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [
    mode,
    existingPreviewProductId,
    existingPreviewPresId,
    costPesos,
    qtyInput,
    effectiveCostInputModeForPreview,
    discountInput,
    ivaBps,
    unitScale,
    previewActiveUnitsPerPack,
    draftId,
    panelPriceInputs,
  ]);

  useEffect(() => {
    if (!mode || !isBoxExistingFlow || !selectedBoxProduct) {
      setBoxPriceCheckResult(null);
      return;
    }
    const draftPricesMap = buildPanelPricesMap(panelPriceInputs);
    let cancelled = false;
    const timer = window.setTimeout(() => {
      productsApi
        .priceCheck(selectedBoxProduct.id, draftPricesMap, "INGRESO")
        .then((res) => {
          if (!cancelled) {
            setBoxPriceCheckResult(res);
          }
        })
        .catch(() => {
          if (!cancelled) {
            setBoxPriceCheckResult(null);
          }
        });
    }, 150);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [mode, isBoxExistingFlow, selectedBoxProduct, panelPriceInputs]);

  // Close modal on Escape (confirm if unsaved changes exist)
  useEffect(() => {
    if (!mode) return;
    function handleEsc(e: KeyboardEvent) {
      if (e.key !== "Escape" || e.defaultPrevented || submitting) return;
      e.preventDefault();
      if (confirmDiscardChanges) {
        setConfirmDiscardChanges(false);
      } else if (isDirty) {
        setConfirmDiscardChanges(true);
      } else {
        onClose();
      }
    }
    window.addEventListener("keydown", handleEsc);
    return () => window.removeEventListener("keydown", handleEsc);
  }, [mode, submitting, confirmDiscardChanges, isDirty, onClose]);

  if (!mode) return null;

  const barcode = mode.type === "edit" ? mode.item.barcode : mode.lookup.barcode;
  const selectedBoxBasePres =
    selectedBoxProduct?.presentations.find((pr) => pr.isBase) ??
    selectedBoxProduct?.presentations.find((pr) => pr.unitsPerPack === 1) ??
    null;
  const selectedBoxUnitPriceCents = selectedBoxProduct
    ? (selectedBoxBasePres?.salePriceCents ??
        selectedBoxProduct.unitPriceCents ??
        null)
    : null;
  const selectedBoxPanelBaseRaw = selectedBoxBasePres
    ? (panelPriceInputs[selectedBoxBasePres.id] ?? "")
    : "";
  const selectedBoxPanelBaseCents =
    selectedBoxPanelBaseRaw.trim() !== ""
      ? pesosInputToCents(selectedBoxPanelBaseRaw)
      : null;
  const effectiveSelectedBoxUnitPriceCents =
    selectedBoxPanelBaseCents !== null && selectedBoxPanelBaseCents >= 0
      ? selectedBoxPanelBaseCents
      : selectedBoxUnitPriceCents;
  const selectedBoxHasUnitBarcode = selectedBoxProduct
    ? (selectedBoxProduct.hasUnitBarcode ?? Boolean(selectedBoxProduct.barcode))
    : false;
  const sameProductLines =
    mode.type === "edit" ? getProductLinesInDraft(draftItems, mode.item) : [];
  const sameProductCount = sameProductLines.length;
  const hasAffectedExpiryDates =
    mode.type === "edit" &&
    mode.item.isNewProduct &&
    !isPerishable &&
    sameProductLines.some((l) => Boolean(l.expiryDate));
  const previewImageUrl = !imgBroken ? toLocalAssetUrl(imageSourcePath) : null;

  const arrivedUnifiedRow = previewArrivedUnifiedRow;
  const activeUnitsPerPack = previewActiveUnitsPerPack;
  const effectiveCostInputMode = effectiveCostInputModeForPreview;
  const canUseUnitMode = unitScale === 1 && activeUnitsPerPack > 1;
  const parsedQtyFloat = Number.parseFloat(qtyInput.replace(",", "."));
  const parsedPackCount =
    unitScale > 1
      ? Number.isFinite(parsedQtyFloat) && parsedQtyFloat > 0
        ? toBaseQuantity(parsedQtyFloat, unitScale)
        : 0
      : Number.isFinite(parsedQtyFloat) && parsedQtyFloat > 0
        ? Math.round(parsedQtyFloat)
        : 0;
  const parsedCostCents = pesosInputToCents(costPesos);
  const parsedDiscountBps = percentInputToBps(discountInput);
  const computedCostBreakdown =
    parsedPackCount > 0 && parsedCostCents !== null && parsedDiscountBps !== null
      ? computePurchaseLineCost({
          packCount: parsedPackCount,
          unitsPerPack: activeUnitsPerPack,
          unitScale,
          costInputMode: effectiveCostInputMode,
          costInputCents: parsedCostCents,
          discountBps: parsedDiscountBps,
          ivaBps,
        })
      : null;
  const computedLineTotalPreview = computedCostBreakdown?.lineTotalCents ?? null;
  const previewBaseUnits =
    unitScale > 1 ? parsedPackCount : parsedPackCount * activeUnitsPerPack;
  const previewUnitCostMcents = computedCostBreakdown?.unitCostMcents ?? null;
  const previewUnitDisplayCents =
    previewUnitCostMcents !== null
      ? unitCostMcentsToSaleUnitCents(previewUnitCostMcents, 1, 1)
      : null;

  const costAlertInfo = (() => {
    if (!isExistingProduct) return null;
    let prevMcents: number | null = null;
    let fromSystem = false;
    let thresholdPct = 5;

    if (mode.type === "add" && mode.lookup.kind === "existing") {
      prevMcents = mode.lookup.unitCostMcents;
      fromSystem = mode.lookup.unitCostFromSystemSupplier;
      thresholdPct = mode.lookup.costAlertPct;
    } else if (mode.type === "edit" && !mode.item.isNewProduct) {
      prevMcents = mode.item.currentUnitCostMcents;
      fromSystem = mode.item.currentCostFromSystem;
      thresholdPct = mode.item.costAlertPct;
    }

    return evaluateCostAlert({
      prevUnitCostMcents: prevMcents,
      newUnitCostMcents: previewUnitCostMcents,
      fromSystemSupplier: fromSystem,
      thresholdPct,
      unitScale,
      unitsPerPack: activeUnitsPerPack,
    });
  })();

  function renderBoxPricingComparison(
    unitsRaw: string | number,
    unitPriceCents: number | null,
    boxPriceCents: number | null,
    labelPrefix?: string,
  ) {
    const unitsNum =
      typeof unitsRaw === "number"
        ? unitsRaw
        : Number.parseInt(String(unitsRaw).trim(), 10);
    const comp = evaluateBoxPricing({
      unitsPerPack: Number.isInteger(unitsNum) ? unitsNum : 0,
      unitPriceCents,
      boxPriceCents,
    });
    if (!comp) return null;

    return (
      <div
        className={`mt-2 rounded-md border px-2.5 py-2 text-[11px] ${
          comp.isBoxPricier
            ? "border-amber-300 bg-amber-50 text-amber-950"
            : "border-slate-200 bg-slate-50 text-slate-700"
        }`}
      >
        <p className="font-medium">
          {labelPrefix ? (
            <span className="mr-1 font-semibold">{labelPrefix}:</span>
          ) : null}
          {comp.referenceText}
        </p>
        {comp.isBoxPricier && (
          <p
            data-warning-code={comp.warningCode ?? undefined}
            className="mt-1 flex items-center gap-1.5 font-semibold text-amber-900"
          >
            <ExclamationTriangleIcon className="h-3.5 w-3.5 shrink-0 text-amber-600" />
            <span>
              La caja sale más cara que comprar las unidades sueltas
            </span>
          </p>
        )}
      </div>
    );
  }

  async function handleSubmit(e?: React.FormEvent) {
    e?.preventDefault();
    if (!mode) return;
    setError(null);
    setExpiryError(null);
    setExpiryErrorCode(null);

    const qtyFloat = Number.parseFloat(qtyInput.replace(",", "."));
    if (!Number.isFinite(qtyFloat) || qtyFloat <= 0) {
      setError("Ingresá una cantidad válida mayor a cero.");
      quantityRef.current?.focus();
      return;
    }

    let packCount = 0;
    if (unitScale > 1) {
      packCount = toBaseQuantity(qtyFloat, unitScale);
      if (packCount <= 0) {
        setError("La cantidad ingresada es demasiado pequeña.");
        quantityRef.current?.focus();
        return;
      }
    } else {
      if (!Number.isInteger(qtyFloat)) {
        setError("Para productos por unidad, la cantidad debe ser entera.");
        quantityRef.current?.focus();
        return;
      }
      packCount = Math.round(qtyFloat);
    }

    const rawCostCents = pesosInputToCents(costPesos);
    if (rawCostCents === null || rawCostCents < 0) {
      setError("Ingresá un costo válido en pesos.");
      costRef.current?.focus();
      return;
    }

    const discountBps = percentInputToBps(discountInput);
    if (discountBps === null) {
      setError("Ingresá un descuento válido entre 0% y 100%.");
      return;
    }

    let expiryIso: string | null = null;
    if (effectiveIsPerishable) {
      const expRes = parseFastExpiryDate(expiryInput, {
        mustBeAfterToday: true,
      });
      if (!expRes.ok) {
        setError(expRes.error);
        setExpiryError(expRes.error);
        setExpiryErrorCode(expRes.code ?? "EXPIRY_INVALID");
        expiryRef.current?.focus();
        return;
      }
      expiryIso = expRes.isoDate;
    }

    // Build payload depending on flow
    let targetProductId: string | null = null;
    let targetPresentationId: string | null = null;
    let newProductPayload: NewProductInput | null = null;
    let newPresentationPayload: NewPresentationInput | null = null;

    if (isBoxExistingFlow && selectedBoxProduct) {
      if (selectedBoxProduct.unitScale > 1) {
        setError(
          "Solo los productos por unidad pueden tener presentaciones en caja.",
        );
        return;
      }
      const newBoxRow = tableRows.find((r) => !r.isExisting);
      const bcValidation = validateTableBarcodes({
        rows: tableRows,
        scannedBarcode: barcode,
        scannedRowId,
      });
      if (!bcValidation.ok) {
        setError(
          `El código de barras (${bcValidation.duplicateBarcode}) no puede repetirse entre presentaciones.`,
        );
        return;
      }

      if (newBoxRow) {
        const presSaleCents = pesosInputToCents(newBoxRow.salePricePesos);
        if (presSaleCents === null || presSaleCents < 0) {
          setError(
            `Ingresá el precio de venta para "${newBoxRow.name || "la caja"}".`,
          );
          return;
        }
        const parsedUnits = Number.parseInt(newBoxRow.unitsPerPack, 10);
        const boxBarcodeVal = isReusedExistingBox
          ? newPresBarcode.trim() || barcode.trim() || null
          : (bcValidation.barcodesByRowId[newBoxRow.id] ?? null);
        const baseRow = tableRows.find((r) => r.isBase);
        const optUnitBc =
          !selectedBoxHasUnitBarcode && !isReusedExistingBox && baseRow
            ? (bcValidation.barcodesByRowId[baseRow.id] ?? null)
            : null;
        const parsedPres = newPresentationSchema.safeParse({
          id: newBoxRow.id,
          name:
            newBoxRow.name.trim() ||
            defaultBoxPresentationName(newBoxRow.unitsPerPack),
          unitsPerPack: Number.isFinite(parsedUnits) ? parsedUnits : 0,
          barcode: boxBarcodeVal,
          salePriceCents: presSaleCents,
          productBarcode: optUnitBc,
        });
        if (!parsedPres.success) {
          setError(
            parsedPres.error.issues[0]?.message ??
              "Revisá los datos de la presentación.",
          );
          return;
        }
        targetProductId = selectedBoxProduct.id;
        newPresentationPayload = {
          id: parsedPres.data.id ?? newBoxRow.id,
          name: parsedPres.data.name,
          unitsPerPack: parsedPres.data.unitsPerPack,
          barcode: parsedPres.data.barcode?.trim() || null,
          salePriceCents: parsedPres.data.salePriceCents,
          productBarcode: parsedPres.data.productBarcode?.trim() || null,
        };
        targetPresentationId = null;
      } else {
        targetProductId = selectedBoxProduct.id;
        targetPresentationId =
          arrivedUnifiedRow?.id ?? tableRows[0]?.id ?? null;
        newPresentationPayload = null;
      }
    } else if (isExistingProduct) {
      targetProductId =
        mode.type === "edit"
          ? mode.item.productId
          : mode.lookup.kind === "existing"
            ? mode.lookup.productId
            : null;

      if (inlineNewBoxEnabled) {
        if (unitScale > 1) {
          setError("Solo los productos por unidad pueden tener cajas.");
          return;
        }
        const presSaleCents = pesosInputToCents(newPresSalePesos);
        if (presSaleCents === null || presSaleCents < 0) {
          setError("Ingresá el precio de venta de la nueva presentación.");
          return;
        }
        const parsedUnits = Number.parseInt(newPresUnits, 10);
        const parsedPres = newPresentationSchema.safeParse({
          id: newPresId,
          name: newPresName,
          unitsPerPack: Number.isFinite(parsedUnits) ? parsedUnits : 0,
          barcode: newPresBarcode.trim() || null,
          salePriceCents: presSaleCents,
        });
        if (!parsedPres.success) {
          setError(
            parsedPres.error.issues[0]?.message ??
              "Revisá los datos de la nueva presentación.",
          );
          return;
        }
        newPresentationPayload = {
          id: parsedPres.data.id ?? newPresId,
          name: parsedPres.data.name,
          unitsPerPack: parsedPres.data.unitsPerPack,
          barcode: parsedPres.data.barcode?.trim() || null,
          salePriceCents: parsedPres.data.salePriceCents,
        };
        targetPresentationId = null;
      } else {
        targetPresentationId = activePresentation?.id ?? null;
        if (activePresentation?.isNewInline && targetProductId) {
          const matchedDraftNewPres = draftItems.find(
            (di) =>
              di.productId === targetProductId &&
              di.newPresentation?.id === activePresentation.id,
          )?.newPresentation;
          if (matchedDraftNewPres) {
            newPresentationPayload = matchedDraftNewPres;
            targetPresentationId = null;
          }
        }
      }
    } else if (
      isReusedNewProduct &&
      mode.type === "add" &&
      mode.reusedNewProduct
    ) {
      newProductPayload = mode.reusedNewProduct;
      targetPresentationId =
        arrivedUnifiedRow?.id ??
        mode.reusedNewProduct.presentations[0]?.id ??
        null;
    } else {
      const baseRow = tableRows.find((r) => r.isBase);
      if (!baseRow) {
        setError("Falta la presentación base del producto.");
        return;
      }
      const baseSaleCents = pesosInputToCents(baseRow.salePricePesos);
      if (baseSaleCents === null || baseSaleCents < 0) {
        setError("Ingresá un precio de venta válido para la presentación base.");
        return;
      }
      const parsedNp = newProductSchema.safeParse({
        name,
        unitId: activeUnit?.id ?? "",
        isPerishable,
        baseSalePriceCents: baseSaleCents,
        imageSourcePath,
      });
      if (!parsedNp.success) {
        setError(
          parsedNp.error.issues[0]?.message ??
            "Revisá los datos del producto nuevo.",
        );
        return;
      }

      const bcValidation = validateTableBarcodes({
        rows: tableRows,
        scannedBarcode: barcode,
        scannedRowId,
      });
      if (!bcValidation.ok) {
        setError(
          `El código de barras (${bcValidation.duplicateBarcode}) no puede repetirse entre presentaciones.`,
        );
        return;
      }

      const presentationsList: NewProductPresentationInput[] = [
        {
          id: baseRow.id,
          name: baseRow.name.trim() || (activeUnit?.name ?? "Unidad"),
          unitsPerPack: 1,
          barcode: null,
          isBase: true,
          salePriceCents: parsedNp.data.baseSalePriceCents,
        },
      ];

      if (unitScale === 1) {
        for (const row of tableRows) {
          if (row.isBase) continue;
          const rowSaleCents = pesosInputToCents(row.salePricePesos);
          if (rowSaleCents === null || rowSaleCents < 0) {
            setError(
              `Ingresá el precio de venta para "${row.name || "la caja"}".`,
            );
            return;
          }
          const parsedUnits = Number.parseInt(row.unitsPerPack, 10);
          const presBarcode = bcValidation.barcodesByRowId[row.id] ?? null;
          const parsedRow = newPresentationSchema.safeParse({
            id: row.id,
            name: row.name,
            unitsPerPack: Number.isFinite(parsedUnits) ? parsedUnits : 0,
            barcode: presBarcode,
            salePriceCents: rowSaleCents,
          });
          if (!parsedRow.success) {
            setError(
              parsedRow.error.issues[0]?.message ??
                "Revisá los datos de la caja.",
            );
            return;
          }
          presentationsList.push({
            id: row.id,
            name: parsedRow.data.name,
            unitsPerPack: parsedRow.data.unitsPerPack,
            barcode: presBarcode,
            isBase: false,
            salePriceCents: parsedRow.data.salePriceCents,
          });
        }
      }

      const scannedIsOnBase = scannedRowId === baseRow.id;
      newProductPayload = {
        name: parsedNp.data.name,
        brand: brand.trim() || null,
        barcode: bcValidation.barcodesByRowId[baseRow.id] ?? null,
        unitId: parsedNp.data.unitId,
        isPerishable: parsedNp.data.isPerishable,
        imageSourcePath: parsedNp.data.imageSourcePath ?? null,
        unitBarcodeIsNull: !scannedIsOnBase,
        presentations: presentationsList,
      };
      targetPresentationId =
        presentationsList.find((p) => p.id === arrivedUnifiedRow?.id)?.id ??
        presentationsList.find((p) => p.id === scannedRowId)?.id ??
        baseRow.id;
    }

    const pendingPriceChanges: PendingDraftPriceChange[] = [];
    const panelTargetProductId =
      isBoxExistingFlow && selectedBoxProduct
        ? selectedBoxProduct.id
        : existingPreviewProductId;

    if (panelTargetProductId) {
      const knownCurrentPrices = new Map<string, number | null>();
      if (mode.type === "add" && mode.lookup.kind === "existing") {
        for (const pr of mode.lookup.presentations) {
          knownCurrentPrices.set(pr.id, pr.salePriceCents);
        }
      }
      for (const pr of editExistingPresentations) {
        knownCurrentPrices.set(pr.id, pr.salePriceCents);
      }
      if (selectedBoxProduct?.id === panelTargetProductId) {
        for (const pr of selectedBoxProduct.presentations) {
          knownCurrentPrices.set(pr.id, pr.salePriceCents);
        }
      }
      if (costPreview) {
        for (const pr of costPreview.presentations) {
          knownCurrentPrices.set(pr.presentationId, pr.currentSalePriceCents);
        }
      }

      const existingDraftChangeIds = new Set(
        draftPriceChanges
          .filter((dc) => dc.productId === panelTargetProductId)
          .map((dc) => dc.presentationId),
      );
      const allPresIds = new Set<string>([
        ...Object.keys(panelPriceInputs),
        ...existingDraftChangeIds,
      ]);

      for (const presId of allPresIds) {
        const raw = (panelPriceInputs[presId] ?? "").trim();
        const hadExisting = existingDraftChangeIds.has(presId);
        if (raw === "") {
          if (hadExisting) {
            pendingPriceChanges.push({
              presentationId: presId,
              priceCents: null,
            });
          }
          continue;
        }
        const parsed = pesosInputToCents(raw);
        if (parsed === null || parsed < 0) {
          setError("Ingresá un precio de venta válido en pesos.");
          return;
        }
        const currentCents = knownCurrentPrices.get(presId) ?? null;
        if (currentCents !== null && parsed === currentCents) {
          if (hadExisting) {
            pendingPriceChanges.push({
              presentationId: presId,
              priceCents: null,
            });
          }
        } else {
          pendingPriceChanges.push({
            presentationId: presId,
            priceCents: parsed,
          });
        }
      }
    }

    const submittedUnitsPerPack =
      unitScale > 1
        ? 1
        : isExistingProduct
          ? (activePresentation?.unitsPerPack ?? 1)
          : (() => {
              const target =
                newProductPayload?.presentations.find(
                  (p) => p.id === targetPresentationId,
                ) ?? newProductPayload?.presentations[0];
              if (newPresentationPayload) {
                return newPresentationPayload.unitsPerPack;
              }
              return target?.unitsPerPack ?? activeUnitsPerPack;
            })();
    const submittedMode: CostInputMode =
      (unitScale > 1 || submittedUnitsPerPack <= 1) && costInputMode === "UNIT"
        ? "PACK"
        : costInputMode;
    const submittedBreakdown = computePurchaseLineCost({
      packCount,
      unitsPerPack: submittedUnitsPerPack,
      unitScale,
      costInputMode: submittedMode,
      costInputCents: rawCostCents,
      discountBps,
      ivaBps,
    });
    const packCostCents = submittedBreakdown.effectivePackCostCents;

    setSubmitting(true);
    try {
      if (mode.type === "edit") {
        await onUpdate(
          mode.item.id,
          {
            presentationId: targetPresentationId,
            newProduct: newProductPayload,
            newPresentation: newPresentationPayload,
            packCount,
            packCostCents,
            costInputMode: submittedMode,
            costInputCents: rawCostCents,
            discountBps,
            ivaBps,
            expiryDate: expiryIso,
          },
          pendingPriceChanges,
        );
      } else {
        await onAdd(
          {
            barcode,
            productId: targetProductId,
            presentationId: targetPresentationId,
            newProduct: newProductPayload,
            newPresentation: newPresentationPayload,
            packCount,
            packCostCents,
            costInputMode: submittedMode,
            costInputCents: rawCostCents,
            discountBps,
            ivaBps,
            expiryDate: expiryIso,
          },
          pendingPriceChanges,
        );
      }
      onClose();
    } catch (err) {
      setError(formatBackendError(err));
    } finally {
      setSubmitting(false);
    }
  }

  function handleKeyStep(
    e: React.KeyboardEvent<HTMLInputElement>,
    nextRef?: React.RefObject<HTMLInputElement | null>,
  ) {
    if (e.key !== "Enter") return;
    e.preventDefault();
    if (nextRef?.current) {
      nextRef.current.focus();
      nextRef.current.select();
    } else {
      void handleSubmit();
    }
  }

  const arrivedLabelName = isExistingProduct
    ? activePresentation?.name
    : arrivedUnifiedRow?.name;

  const quantityFieldLabel =
    unitScale > 1
      ? `Cantidad (${unitSymbol}) *`
      : activeUnitsPerPack > 1
        ? `Cantidad (${arrivedLabelName ?? "cajas"}) *`
        : `Cantidad (${unitSymbol}) *`;

  const costFieldLabel =
    effectiveCostInputMode === "SUBTOTAL"
      ? "Total de la línea ($) *"
      : effectiveCostInputMode === "UNIT"
        ? `Costo por ${unitSymbol} ($) *`
        : unitScale > 1
          ? `Costo por ${unitSymbol} ($) *`
          : activeUnitsPerPack > 1
            ? `Costo por ${arrivedLabelName ?? "caja"} ($) *`
            : `Costo por ${unitSymbol} ($) *`;

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-slate-900/50 p-4">
      <form
        onSubmit={handleSubmit}
        className="flex max-h-[92vh] w-full max-w-3xl flex-col rounded-xl bg-white shadow-xl"
      >
        <div className="flex items-start justify-between gap-3 border-b border-slate-200 px-5 py-4">
          <div className="flex items-center gap-3">
            <div className="flex h-14 w-14 shrink-0 items-center justify-center overflow-hidden rounded-lg border border-slate-200 bg-slate-50">
              {previewImageUrl ? (
                <img
                  src={previewImageUrl}
                  alt={name || "Producto"}
                  onError={() => setImgBroken(true)}
                  className="h-full w-full object-contain"
                />
              ) : (
                <PhotoIcon className="h-7 w-7 text-slate-400" />
              )}
            </div>
            <div>
              <div className="flex flex-wrap items-center gap-2">
                <h3 className="text-base font-semibold text-slate-900">
                  {mode.type === "edit"
                    ? "Editar línea de ingreso"
                    : "Cargar producto al ingreso"}
                </h3>
                <span
                  className={`rounded-full px-2 py-0.5 text-[11px] font-semibold ${
                    isExistingProduct || isBoxExistingFlow
                      ? "bg-emerald-100 text-emerald-800"
                      : mode.type === "add" && mode.lookup.kind === "catalog"
                        ? "bg-sky-100 text-sky-800"
                        : "bg-amber-100 text-amber-900"
                  }`}
                >
                  {isExistingProduct
                    ? "Producto existente"
                    : isBoxExistingFlow
                      ? "Producto existente"
                      : isReusedNewProduct
                        ? "Nuevo (ya definido en borrador)"
                        : mode.type === "add" && mode.lookup.kind === "catalog"
                          ? "Sugerencia Open Food Facts"
                          : "Producto nuevo"}
                </span>
              </div>
              <p className="mt-0.5 font-mono text-xs text-slate-500">
                Código: {barcode}
              </p>
              {mode.type === "add" && mode.lookup.kind === "existing" && (
                <p className="mt-0.5 text-xs font-medium text-slate-600">
                  Stock actual:{" "}
                  {formatStockWithPacks(
                    mode.lookup.stockQuantity,
                    mode.lookup.unitScale,
                    mode.lookup.unitSymbol,
                    mode.lookup.presentations,
                  )}
                </p>
              )}
            </div>
          </div>

          <button
            type="button"
            onClick={requestClose}
            className="rounded-lg p-1.5 text-slate-500 hover:bg-slate-100 hover:text-slate-900"
          >
            <XMarkIcon className="h-5 w-5" />
          </button>
        </div>

        <div className="flex-1 space-y-4 overflow-y-auto px-5 py-4">
          {error && (
            <div className="rounded-lg border border-red-200 bg-red-50 px-3 py-2 text-xs font-medium text-red-700">
              {error}
            </div>
          )}

          {!isBoxExistingFlow &&
            (brandHint || catalogQtyHint || categoriesHint) && (
              <div className="rounded-lg border border-sky-200 bg-sky-50/70 px-3 py-2 text-xs text-sky-900">
                <p className="font-semibold">
                  Datos sugeridos del catálogo offline (editables):
                </p>
                <p className="mt-0.5 text-sky-800">
                  {brandHint ? `Marca: ${brandHint}` : ""}
                  {brandHint && catalogQtyHint ? " · " : ""}
                  {catalogQtyHint ? `Contenido: ${catalogQtyHint}` : ""}
                  {categoriesHint ? ` · Categorías: ${categoriesHint}` : ""}
                </p>
              </div>
            )}

          {!isExistingProduct ? (
            <>
              {/* Bloque 1: Producto */}
              <div className="space-y-3 rounded-lg border border-slate-200 bg-slate-50/60 p-3">
                <div className="flex flex-wrap items-start justify-between gap-2">
                  <div>
                    <p className="text-xs font-semibold text-slate-800">
                      1. Producto
                    </p>
                    <p className="mt-0.5 text-[11px] text-slate-500">
                      {selectedBoxProduct
                        ? "Producto existente seleccionado de tu catálogo."
                        : "Datos fijos del producto en tu catálogo."}
                    </p>
                  </div>
                  {isUnknownAddFlow &&
                    !isInternalBarcode &&
                    !selectedBoxProduct && (
                      <button
                        type="button"
                        onClick={() => {
                          setShowExistingSearch((prev) => !prev);
                          setBoxSearchQuery("");
                          setBoxSearchResults([]);
                        }}
                        className="text-xs font-medium text-sky-700 underline hover:text-sky-900"
                      >
                        {showExistingSearch
                          ? "Cerrar buscador"
                          : "¿Es de un producto que ya cargaste? Buscar"}
                      </button>
                    )}
                  {selectedBoxProduct && !isReusedExistingBox && (
                    <button
                      type="button"
                      onClick={() => {
                        const bid = makeUuid();
                        setSelectedBoxProduct(null);
                        setShowExistingSearch(false);
                        setBoxSearchQuery("");
                        setBoxSearchResults([]);
                        setPanelPriceInputs({});
                        setBoxPriceCheckResult(null);
                        setIsPerishable(true);
                        const uName = activeUnit?.name ?? "Unidad";
                        setTableRows(createInitialNewProductRows(bid, uName));
                        setScannedRowId(bid);
                        setArrivedPresId(bid);
                      }}
                      className="text-xs font-medium text-slate-600 underline hover:text-slate-900"
                    >
                      Quitar selección (crear producto nuevo)
                    </button>
                  )}
                </div>

                {showExistingSearch && !selectedBoxProduct && (
                  <div className="rounded-lg border border-sky-200 bg-white p-3">
                    <label className="block text-xs font-medium text-slate-700">
                      Buscar producto cargado (solo productos por unidad)
                    </label>
                    <div className="relative mt-1">
                      <MagnifyingGlassIcon className="pointer-events-none absolute top-2.5 left-3 h-4 w-4 text-slate-400" />
                      <input
                        type="text"
                        value={boxSearchQuery}
                        onChange={(e) => setBoxSearchQuery(e.target.value)}
                        onKeyDown={(e) => {
                          if (e.key === "Enter") {
                            e.preventDefault();
                          }
                        }}
                        placeholder="Escribí al menos 2 letras o escaneá la unidad suelta..."
                        className="w-full rounded-lg border border-slate-300 py-2 pr-3 pl-9 text-sm text-slate-900 focus:border-slate-500 focus:outline-none"
                      />
                    </div>
                    {!shouldSearchExistingProducts(boxSearchQuery) ? (
                      <p className="mt-1.5 text-[11px] text-slate-500">
                        Escribí al menos 2 letras o escaneá el código de la
                        unidad suelta para ver resultados.
                      </p>
                    ) : (
                      <div className="mt-2 max-h-40 divide-y divide-slate-200 overflow-y-auto rounded-lg border border-slate-200 bg-slate-50">
                        {boxSearchLoading ? (
                          <div className="px-3 py-2 text-xs text-slate-500">
                            Buscando productos...
                          </div>
                        ) : boxSearchResults.length === 0 ? (
                          <div className="px-3 py-2 text-xs text-slate-500">
                            No hay productos por unidad que coincidan.
                          </div>
                        ) : (
                          boxSearchResults.map((prod) => (
                            <button
                              key={prod.id}
                              type="button"
                              onClick={() => {
                                const next = buildRowsForSelectedExistingProduct(
                                  prod,
                                  makeUuid(),
                                );
                                setSelectedBoxProduct(prod);
                                setIsPerishable(prod.isPerishable);
                                setShowExistingSearch(false);
                                setTableRows(next.rows);
                                setScannedRowId(next.scannedRowId);
                                setArrivedPresId(next.arrivedPresId);
                                const nextInputs: Record<string, string> = {};
                                for (const dc of draftPriceChanges) {
                                  if (dc.productId === prod.id) {
                                    nextInputs[dc.presentationId] =
                                      centsToPesosInput(dc.newPriceCents);
                                  }
                                }
                                setPanelPriceInputs(nextInputs);
                              }}
                              className="flex w-full items-center justify-between px-3 py-2 text-left text-xs text-slate-800 transition hover:bg-white"
                            >
                              <div>
                                <p className="font-semibold">{prod.name}</p>
                                <p className="text-[11px] text-slate-500">
                                  {prod.barcode
                                    ? `Cód: ${prod.barcode} · `
                                    : "Sin código de unidad · "}
                                  Stock:{" "}
                                  {formatStockWithPacks(
                                    prod.stockQuantity,
                                    prod.unitScale,
                                    prod.unitSymbol,
                                    prod.presentations,
                                  )}
                                </p>
                              </div>
                              <span className="text-[11px] font-semibold">
                                Elegir
                              </span>
                            </button>
                          ))
                        )}
                      </div>
                    )}
                  </div>
                )}

                {selectedBoxProduct ? (
                  <div className="grid grid-cols-1 gap-2 rounded-lg border border-emerald-200 bg-emerald-50/70 px-3 py-2.5 text-xs text-emerald-950 sm:grid-cols-2">
                    <div>
                      <span className="text-emerald-800">Producto: </span>
                      <strong>{selectedBoxProduct.name}</strong>
                      {selectedBoxProduct.brand ? (
                        <span className="text-emerald-800">
                          {" "}
                          · {selectedBoxProduct.brand}
                        </span>
                      ) : null}
                    </div>
                    <div className="sm:text-right">
                      <span className="text-emerald-800">
                        {selectedBoxProduct.isPerishable
                          ? "Perecedero"
                          : "No perecedero"}{" "}
                        · Stock:{" "}
                      </span>
                      <strong>
                        {formatStockWithPacks(
                          selectedBoxProduct.stockQuantity,
                          selectedBoxProduct.unitScale,
                          selectedBoxProduct.unitSymbol,
                          selectedBoxProduct.presentations,
                        )}
                      </strong>
                    </div>
                  </div>
                ) : (
                  <>
                    {mode.type === "edit" &&
                      mode.item.isNewProduct &&
                      sameProductCount > 1 && (
                        <div className="rounded-lg border border-sky-200 bg-sky-50 px-3 py-2 text-xs text-sky-900">
                          Este producto nuevo tiene {sameProductCount} líneas en
                          el borrador. Los cambios en nombre, unidad,
                          perecedero, precios o presentaciones se aplicarán a
                          todas.
                        </div>
                      )}
                    <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                      <div>
                        <label className="block text-xs font-medium text-slate-700">
                          Nombre del producto *
                        </label>
                        <input
                          type="text"
                          required
                          disabled={!canEditProductDefinition}
                          value={name}
                          onChange={(e) => setName(e.target.value)}
                          placeholder="Ej: Galletitas Vainilla 250g"
                          className="mt-1 w-full rounded-lg border border-slate-300 bg-white px-3 py-2 text-sm text-slate-900 focus:border-slate-500 focus:outline-none disabled:bg-slate-100 disabled:text-slate-600"
                        />
                      </div>

                      <div>
                        <label className="block text-xs font-medium text-slate-700">
                          Marca (opcional)
                        </label>
                        <input
                          type="text"
                          disabled={!canEditProductDefinition}
                          value={brand}
                          onChange={(e) => setBrand(e.target.value)}
                          placeholder="Ej: Terrabusi"
                          className="mt-1 w-full rounded-lg border border-slate-300 bg-white px-3 py-2 text-sm text-slate-900 focus:border-slate-500 focus:outline-none disabled:bg-slate-100 disabled:text-slate-600"
                        />
                      </div>

                      <div>
                        <label className="block text-xs font-medium text-slate-700">
                          Unidad de medida *
                        </label>
                        <select
                          value={unitId}
                          disabled={!canEditProductDefinition}
                          onChange={(e) => {
                            const nextId = e.target.value;
                            setUnitId(nextId);
                            const nextUnit = units.find((u) => u.id === nextId);
                            const nextUName = nextUnit?.name ?? "Unidad";
                            setTableRows((prev) => {
                              const renamed = prev.map((r) =>
                                r.isBase && !r.isExisting
                                  ? { ...r, name: nextUName }
                                  : r,
                              );
                              if (nextUnit && nextUnit.scale > 1) {
                                const onlyBase = renamed.filter(
                                  (r) => r.isBase,
                                );
                                const bId = onlyBase[0]?.id ?? null;
                                setScannedRowId(bId);
                                setArrivedPresId(bId);
                                return onlyBase;
                              }
                              return renamed;
                            });
                          }}
                          className="mt-1 w-full rounded-lg border border-slate-300 bg-white px-3 py-2 text-xs text-slate-900 focus:border-slate-500 focus:outline-none disabled:bg-slate-100 disabled:text-slate-600"
                        >
                          {units.map((u) => (
                            <option key={u.id} value={u.id}>
                              {u.name} ({u.symbol})
                            </option>
                          ))}
                        </select>
                      </div>

                      <div className="flex items-end">
                        <label className="flex flex-1 cursor-pointer items-center justify-between rounded-lg border border-slate-200 bg-white px-3 py-2 text-xs font-medium text-slate-700">
                          <span>¿Es perecedero?</span>
                          <input
                            type="checkbox"
                            disabled={!canEditProductDefinition}
                            checked={isPerishable}
                            onChange={(e) => {
                              const checked = e.target.checked;
                              setIsPerishable(checked);
                              setExpiryError(null);
                              if (!checked) {
                                setExpiryInput("");
                              }
                            }}
                            className="h-4 w-4 rounded border-slate-300 text-slate-900"
                          />
                        </label>
                      </div>
                    </div>
                  </>
                )}
              </div>

              {/* Bloque 2: Presentaciones y precios */}
              {(() => {
                const showRadioCol = shouldShowScannedRadioColumn(tableRows);
                const allowAddBox =
                  !isReusedNewProduct &&
                  !isReusedExistingBox &&
                  canAddBoxRow({
                    unitScale,
                    hasSelectedExistingProduct: isBoxExistingFlow,
                    rows: tableRows,
                  });
                const hasNewBoxInTable = tableRows.some((r) => !r.isExisting);
                const baseTableRow = tableRows.find((r) => r.isBase) ?? null;
                const unitPriceForComp = isBoxExistingFlow
                  ? effectiveSelectedBoxUnitPriceCents
                  : pesosInputToCents(baseTableRow?.salePricePesos ?? "");
                const editableBoxes = tableRows.filter(
                  (r) => !r.isBase && !r.isExisting,
                );

                return (
                  <div className="space-y-2.5 rounded-lg border border-slate-200 bg-slate-50/60 p-3">
                    <div className="flex flex-wrap items-start justify-between gap-2">
                      <div>
                        <p className="text-xs font-semibold text-slate-800">
                          2. Presentaciones y precios de venta
                        </p>
                        <p className="mt-0.5 text-[11px] text-slate-500">
                          Cómo lo vendés (unidad o cajas) y su precio al público.
                        </p>
                      </div>
                      {!isReusedNewProduct && !isReusedExistingBox && (
                        <div className="flex items-center gap-2">
                          {unitScale > 1 ? (
                            <span className="text-[11px] text-slate-500">
                              Solo los productos por unidad pueden tener cajas.
                            </span>
                          ) : !allowAddBox && isBoxExistingFlow ? (
                            <span className="text-[11px] text-slate-500">
                              Máximo 1 presentación nueva por línea.
                            </span>
                          ) : null}
                          <button
                            type="button"
                            disabled={!allowAddBox}
                            onClick={() =>
                              setTableRows((prev) =>
                                addBoxRowToTable({
                                  rows: prev,
                                  unitScale,
                                  hasSelectedExistingProduct: isBoxExistingFlow,
                                  newRowId: makeUuid(),
                                }),
                              )
                            }
                            className="inline-flex items-center gap-1 rounded-md border border-slate-300 bg-white px-2.5 py-1 text-[11px] font-semibold text-slate-800 hover:bg-slate-100 disabled:cursor-not-allowed disabled:opacity-40"
                          >
                            <PlusIcon className="h-3.5 w-3.5" />
                            Agregar caja
                          </button>
                        </div>
                      )}
                    </div>

                    <div className="overflow-x-auto rounded-lg border border-slate-200 bg-white">
                      <table className="w-full text-left text-xs">
                        <thead className="bg-slate-50 text-[11px] text-slate-600">
                          <tr>
                            {showRadioCol && (
                              <th
                                className="px-2.5 py-2 font-semibold"
                                title="Código escaneado"
                              >
                                Cód. escaneado
                              </th>
                            )}
                            <th className="px-2.5 py-2 font-semibold">
                              Presentación
                            </th>
                            <th className="px-2.5 py-2 font-semibold">
                              Unidades
                            </th>
                            <th className="px-2.5 py-2 font-semibold">
                              Precio venta ($) *
                            </th>
                            <th className="px-2.5 py-2 font-semibold">
                              Código de barras
                            </th>
                            {!isReusedNewProduct &&
                              !isReusedExistingBox &&
                              tableRows.some(
                                (r) => !r.isBase && !r.isExisting,
                              ) && <th className="w-8 px-2 py-2" />}
                          </tr>
                        </thead>
                        <tbody className="divide-y divide-slate-100">
                          {tableRows.map((row) => {
                            const isScanned = scannedRowId === row.id;
                            const canRadio =
                              !isReusedNewProduct &&
                              !isReusedExistingBox &&
                              canAssignScannedBarcodeToRow(
                                row,
                                selectedBoxHasUnitBarcode,
                              );
                            const canEditRowFields =
                              !row.isExisting &&
                              !isReusedNewProduct &&
                              !isReusedExistingBox;
                            const canEditBarcode =
                              !isScanned &&
                              (canEditRowFields ||
                                (row.isBase &&
                                  isBoxExistingFlow &&
                                  !selectedBoxHasUnitBarcode &&
                                  !isReusedExistingBox &&
                                  hasNewBoxInTable));

                            return (
                              <tr key={row.id}>
                                {showRadioCol && (
                                  <td className="px-2.5 py-2 text-center">
                                    {canRadio ? (
                                      <input
                                        type="radio"
                                        name="scannedBarcodeRow"
                                        checked={isScanned}
                                        onChange={() => {
                                          const next = selectScannedRow({
                                            targetRowId: row.id,
                                            rows: tableRows,
                                            existingProductHasUnitBarcode:
                                              selectedBoxHasUnitBarcode,
                                            currentScannedRowId: scannedRowId,
                                          });
                                          setScannedRowId(next.scannedRowId);
                                          setArrivedPresId(next.arrivedPresId);
                                        }}
                                        aria-label={`Asignar código escaneado a ${row.name}`}
                                        className="h-4 w-4 accent-slate-900"
                                      />
                                    ) : (
                                      <span
                                        className="text-slate-300"
                                        title="No editable en el ingreso"
                                      >
                                        —
                                      </span>
                                    )}
                                  </td>
                                )}

                                <td className="px-2.5 py-2">
                                  {row.isBase || !canEditRowFields ? (
                                    <div className="flex items-center gap-1.5 font-medium text-slate-900">
                                      <span>{row.name}</span>
                                      {row.isBase && (
                                        <span className="rounded bg-slate-100 px-1.5 py-0.5 text-[10px] font-semibold text-slate-600">
                                          Base
                                        </span>
                                      )}
                                    </div>
                                  ) : (
                                    <input
                                      type="text"
                                      required
                                      value={row.name}
                                      onChange={(e) =>
                                        setTableRows((prev) =>
                                          prev.map((r) =>
                                            r.id === row.id
                                              ? { ...r, name: e.target.value }
                                              : r,
                                          ),
                                        )
                                      }
                                      placeholder="Caja x 12"
                                      className="w-full min-w-[110px] rounded border border-slate-300 px-2 py-1 text-xs text-slate-900"
                                    />
                                  )}
                                </td>

                                <td className="px-2.5 py-2">
                                  {row.isBase || !canEditRowFields ? (
                                    <span className="font-medium text-slate-700">
                                      {row.unitsPerPack}
                                    </span>
                                  ) : (
                                    <input
                                      type="number"
                                      min="2"
                                      step="1"
                                      required
                                      value={row.unitsPerPack}
                                      onChange={(e) => {
                                        const nextUnits = e.target.value;
                                        setTableRows((prev) =>
                                          prev.map((r) => {
                                            if (r.id !== row.id) return r;
                                            const nextName =
                                              isAutoBoxPresentationName(r.name)
                                                ? defaultBoxPresentationName(
                                                    nextUnits,
                                                  )
                                                : r.name;
                                            return {
                                              ...r,
                                              unitsPerPack: nextUnits,
                                              name: nextName,
                                            };
                                          }),
                                        );
                                      }}
                                      className="w-20 rounded border border-slate-300 px-2 py-1 text-xs text-slate-900"
                                    />
                                  )}
                                </td>

                                <td className="px-2.5 py-2">
                                  {row.isExisting ? (
                                    <span className="font-semibold text-slate-700">
                                      {row.existingSalePriceCents !== null
                                        ? formatMoneyCents(
                                            row.existingSalePriceCents,
                                          )
                                        : "Sin precio"}
                                    </span>
                                  ) : (
                                    <input
                                      type="number"
                                      min="0"
                                      step="0.01"
                                      required
                                      disabled={
                                        isReusedNewProduct || isReusedExistingBox
                                      }
                                      value={row.salePricePesos}
                                      onChange={(e) =>
                                        setTableRows((prev) =>
                                          prev.map((r) =>
                                            r.id === row.id
                                              ? {
                                                  ...r,
                                                  salePricePesos:
                                                    e.target.value,
                                                }
                                              : r,
                                          ),
                                        )
                                      }
                                      placeholder="Ej: 1500.00"
                                      className="w-28 rounded border border-slate-300 px-2 py-1 text-xs font-semibold text-slate-900 disabled:bg-slate-100"
                                    />
                                  )}
                                </td>

                                <td className="px-2.5 py-2">
                                  {isScanned ? (
                                    <input
                                      type="text"
                                      readOnly
                                      value={barcode}
                                      className="w-36 rounded border border-slate-200 bg-slate-100 px-2 py-1 font-mono text-[11px] text-slate-700 focus:outline-none"
                                    />
                                  ) : canEditBarcode ? (
                                    <input
                                      type="text"
                                      value={row.barcode}
                                      onChange={(e) =>
                                        setTableRows((prev) =>
                                          prev.map((r) =>
                                            r.id === row.id
                                              ? {
                                                  ...r,
                                                  barcode: e.target.value,
                                                }
                                              : r,
                                          ),
                                        )
                                      }
                                      onKeyDown={(e) => {
                                        if (e.key === "Enter") {
                                          e.preventDefault();
                                        }
                                      }}
                                      placeholder="Opcional"
                                      className="w-36 rounded border border-slate-300 px-2 py-1 font-mono text-[11px] text-slate-900"
                                    />
                                  ) : (
                                    <span className="font-mono text-[11px] text-slate-500">
                                      {row.barcode || "Sin código"}
                                    </span>
                                  )}
                                </td>

                                {!isReusedNewProduct &&
                                  !isReusedExistingBox &&
                                  tableRows.some(
                                    (r) => !r.isBase && !r.isExisting,
                                  ) && (
                                    <td className="px-2 py-2 text-right">
                                      {!row.isBase && !row.isExisting ? (
                                        <button
                                          type="button"
                                          onClick={() => {
                                            const next = removeBoxRowFromTable({
                                              rows: tableRows,
                                              removeId: row.id,
                                              scannedRowId,
                                              arrivedPresId,
                                              existingProductHasUnitBarcode:
                                                selectedBoxHasUnitBarcode,
                                            });
                                            setTableRows(next.rows);
                                            setScannedRowId(next.scannedRowId);
                                            setArrivedPresId(
                                              next.arrivedPresId,
                                            );
                                          }}
                                          title="Quitar presentación"
                                          className="rounded p-1 text-slate-400 hover:bg-red-50 hover:text-red-600"
                                        >
                                          <TrashIcon className="h-4 w-4" />
                                        </button>
                                      ) : null}
                                    </td>
                                  )}
                              </tr>
                            );
                          })}
                        </tbody>
                      </table>
                    </div>

                    {editableBoxes.map((boxRow) =>
                      renderBoxPricingComparison(
                        boxRow.unitsPerPack,
                        unitPriceForComp,
                        pesosInputToCents(boxRow.salePricePesos),
                        editableBoxes.length > 1 ? boxRow.name : undefined,
                      ),
                    )}

                    {selectedBoxProduct &&
                      selectedBoxProduct.presentations.length > 0 && (
                        <div className="space-y-2 rounded-lg border border-slate-200 bg-white p-3">
                          <div>
                            <p className="text-xs font-semibold text-slate-800">
                              Precios de venta de este producto
                            </p>
                            <p className="mt-0.5 text-[11px] text-slate-500">
                              Opcional: actualizá precios de las presentaciones
                              existentes (incluyendo la unidad suelta). Se
                              guardan al agregar la línea y se aplican al cerrar
                              el ingreso.
                            </p>
                          </div>
                          <div className="overflow-hidden rounded-md border border-slate-200">
                            <table className="w-full text-left text-xs">
                              <thead className="bg-slate-50 text-[11px] text-slate-600">
                                <tr>
                                  <th className="px-2.5 py-1.5 font-semibold">
                                    Presentación
                                  </th>
                                  <th className="px-2.5 py-1.5 font-semibold">
                                    Precio actual
                                  </th>
                                  <th className="px-2.5 py-1.5 font-semibold">
                                    Nuevo precio (opcional)
                                  </th>
                                </tr>
                              </thead>
                              <tbody className="divide-y divide-slate-100">
                                {selectedBoxProduct.presentations.map((pr) => {
                                  const val = panelPriceInputs[pr.id] ?? "";
                                  return (
                                    <tr key={pr.id}>
                                      <td className="px-2.5 py-1.5 font-medium text-slate-800">
                                        {pr.name}
                                        {pr.unitsPerPack > 1
                                          ? ` (${pr.unitsPerPack} un)`
                                          : ""}
                                      </td>
                                      <td className="px-2.5 py-1.5 text-slate-600">
                                        {pr.salePriceCents != null
                                          ? formatMoneyCents(pr.salePriceCents)
                                          : "Sin precio"}
                                      </td>
                                      <td className="px-2.5 py-1.5">
                                        <div className="flex items-center gap-1.5">
                                          <input
                                            type="number"
                                            min="0"
                                            step="0.01"
                                            value={val}
                                            onChange={(e) =>
                                              setPanelPriceInputs((prev) => ({
                                                ...prev,
                                                [pr.id]: e.target.value,
                                              }))
                                            }
                                            placeholder="Mantener actual"
                                            className="w-28 rounded-md border border-slate-300 bg-white px-2 py-1 text-xs font-semibold text-slate-900 focus:border-slate-900 focus:outline-none"
                                          />
                                          {val.trim() !== "" && (
                                            <button
                                              type="button"
                                              onClick={() =>
                                                setPanelPriceInputs((prev) => ({
                                                  ...prev,
                                                  [pr.id]: "",
                                                }))
                                              }
                                              className="rounded border border-slate-300 bg-white px-1.5 py-0.5 text-[10px] font-medium text-slate-600 hover:bg-slate-100"
                                            >
                                              Limpiar
                                            </button>
                                          )}
                                        </div>
                                      </td>
                                    </tr>
                                  );
                                })}
                              </tbody>
                            </table>
                          </div>
                          {boxPriceCheckResult &&
                            boxPriceCheckResult.warnings.length > 0 && (
                              <div className="space-y-1">
                                {boxPriceCheckResult.warnings.map((w, idx) => (
                                  <div
                                    key={`${w.code}-${idx}`}
                                    data-warning-code={w.code}
                                    className={`flex items-center gap-1.5 rounded-md border px-2.5 py-1.5 text-[11px] font-medium ${
                                      w.code === "BELOW_COST"
                                        ? "border-red-200 bg-red-50 text-red-800"
                                        : "border-amber-200 bg-amber-50 text-amber-900"
                                    }`}
                                  >
                                    <ExclamationTriangleIcon
                                      className={`h-3.5 w-3.5 shrink-0 ${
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
                        </div>
                      )}
                  </div>
                );
              })()}
            </>
          ) : (
            /* Existing product already matched by scan */
            <>
              <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                <div>
                  <label className="block text-xs font-medium text-slate-700">
                    Nombre del producto *
                  </label>
                  <input
                    type="text"
                    required
                    disabled
                    value={name}
                    className="mt-1 w-full rounded-lg border border-slate-300 px-3 py-2 text-sm text-slate-900 disabled:bg-slate-100 disabled:text-slate-600"
                  />
                </div>

                <div>
                  <label className="block text-xs font-medium text-slate-700">
                    Marca (opcional)
                  </label>
                  <input
                    type="text"
                    disabled
                    value={brand}
                    className="mt-1 w-full rounded-lg border border-slate-300 px-3 py-2 text-sm text-slate-900 disabled:bg-slate-100 disabled:text-slate-600"
                  />
                </div>

                <div>
                  <label className="block text-xs font-medium text-slate-700">
                    Unidad de medida *
                  </label>
                  <select
                    value={unitId}
                    disabled
                    className="mt-1 w-full rounded-lg border border-slate-300 bg-white px-3 py-2 text-xs text-slate-900 disabled:bg-slate-100 disabled:text-slate-600"
                  >
                    {units.map((u) => (
                      <option key={u.id} value={u.id}>
                        {u.name} ({u.symbol})
                      </option>
                    ))}
                  </select>
                </div>

                <div className="flex items-end gap-3">
                  <label className="flex flex-1 items-center justify-between rounded-lg border border-slate-200 bg-slate-50 px-3 py-2 text-xs font-medium text-slate-700">
                    <span>¿Es perecedero?</span>
                    <input
                      type="checkbox"
                      disabled
                      checked={isPerishable}
                      className="h-4 w-4 rounded border-slate-300 text-slate-900"
                    />
                  </label>
                </div>
              </div>

              {/* Presentation selector / matched badge (Rule 3.1) */}
              {unitScale === 1 &&
                (presentationOptions.length > 1 || isExistingProduct) && (
                <div className="space-y-2 border-t border-slate-200 pt-3">
                  {shouldShowPresentationSelector ? (
                    <div>
                      <div className="flex items-center justify-between">
                        <span className="text-xs font-semibold text-slate-800">
                          Presentación ingresada (atajos 1..{presentationOptions.length} o Alt+número)
                        </span>
                        <button
                          type="button"
                          onClick={() => {
                            setInlineNewBoxEnabled(true);
                            setNewPresId(makeUuid());
                            setNewPresBarcode("");
                          }}
                          className="text-[11px] font-semibold text-slate-600 underline hover:text-slate-900"
                        >
                          + Nueva presentación
                        </button>
                      </div>
                      <div className="mt-2 flex flex-wrap gap-2">
                        {presentationOptions.map((opt, idx) => {
                          const isSelected =
                            !inlineNewBoxEnabled &&
                            activePresentation?.id === opt.id;
                          return (
                            <button
                              key={opt.id}
                              type="button"
                              onClick={() => handleSelectPresentation(opt)}
                              className={`rounded-lg border px-3 py-1.5 text-xs font-semibold transition ${
                                isSelected
                                  ? "border-slate-900 bg-slate-900 text-white"
                                  : "border-slate-300 bg-white text-slate-800 hover:bg-slate-50"
                              }`}
                            >
                              <span className="mr-1.5 opacity-70">
                                {idx + 1} ·
                              </span>
                              {opt.name}
                              {opt.unitsPerPack > 1
                                ? ` (${opt.unitsPerPack} un)`
                                : ""}
                            </button>
                          );
                        })}
                      </div>
                    </div>
                  ) : !inlineNewBoxEnabled ? (
                    <div className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-slate-200 bg-slate-50 px-3 py-2 text-xs">
                      <div>
                        <span className="text-slate-500">Presentación: </span>
                        <strong className="text-slate-900">
                          {activePresentation?.name ?? "Unidad"}
                        </strong>
                        {activePresentation &&
                          activePresentation.unitsPerPack > 1 && (
                            <span className="ml-1.5 rounded bg-slate-200 px-1.5 py-0.5 text-[11px] font-semibold text-slate-800">
                              × {activePresentation.unitsPerPack} un
                            </span>
                          )}
                      </div>
                      <div className="flex items-center gap-3">
                        {presentationOptions.length > 1 && (
                          <button
                            type="button"
                            onClick={() => setShowPresSelectorManual(true)}
                            className="text-[11px] font-semibold text-slate-600 underline hover:text-slate-900"
                          >
                            Cambiar presentación
                          </button>
                        )}
                        <button
                          type="button"
                          onClick={() => {
                            setInlineNewBoxEnabled(true);
                            setNewPresId(makeUuid());
                            setNewPresBarcode("");
                          }}
                          className="text-[11px] font-semibold text-slate-600 underline hover:text-slate-900"
                        >
                          + Nueva presentación
                        </button>
                      </div>
                    </div>
                  ) : null}

                  {inlineNewBoxEnabled && (
                    <div className="space-y-2 rounded-lg border border-amber-200 bg-amber-50/70 p-3">
                      <div className="flex items-center justify-between">
                        <span className="text-xs font-semibold text-amber-950">
                          Nueva presentación para {name}
                        </span>
                        <button
                          type="button"
                          onClick={() => setInlineNewBoxEnabled(false)}
                          className="text-[11px] font-semibold text-amber-900 underline"
                        >
                          Usar existente
                        </button>
                      </div>
                      <div className="grid grid-cols-1 gap-2 sm:grid-cols-4">
                        <div>
                          <label className="block text-[11px] font-medium text-slate-700">
                            Nombre *
                          </label>
                          <input
                            type="text"
                            value={newPresName}
                            onChange={(e) => setNewPresName(e.target.value)}
                            placeholder="Caja x12"
                            className="mt-0.5 w-full rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-900"
                          />
                        </div>
                        <div>
                          <label className="block text-[11px] font-medium text-slate-700">
                            Unidades *
                          </label>
                          <input
                            type="number"
                            min="2"
                            step="1"
                            value={newPresUnits}
                            onChange={(e) => setNewPresUnits(e.target.value)}
                            className="mt-0.5 w-full rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-900"
                          />
                        </div>
                        <div>
                          <label className="block text-[11px] font-medium text-slate-700">
                            Precio venta ($) *
                          </label>
                          <input
                            type="number"
                            min="0"
                            step="0.01"
                            value={newPresSalePesos}
                            onChange={(e) =>
                              setNewPresSalePesos(e.target.value)
                            }
                            placeholder="Ej: 15000.00"
                            className="mt-0.5 w-full rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-900"
                          />
                        </div>
                        <div>
                          <label className="block text-[11px] font-medium text-slate-700">
                            Código (opcional)
                          </label>
                          <input
                            type="text"
                            value={newPresBarcode}
                            onChange={(e) => setNewPresBarcode(e.target.value)}
                            placeholder="Sin código"
                            className="mt-0.5 w-full rounded border border-slate-300 bg-white px-2 py-1 text-xs font-mono text-slate-900"
                          />
                        </div>
                      </div>
                    </div>
                  )}
                </div>
              )}
            </>
          )}

          {/* Section 3: Datos de esta compra (merged presentation, quantity, cost, expiry, mode/discount/IVA) */}
          <div className="space-y-3 rounded-lg border border-slate-200 bg-slate-50/60 p-3">
            <div className="flex flex-wrap items-start justify-between gap-2">
              <div>
                <p className="text-xs font-semibold text-slate-800">
                  {!isExistingProduct
                    ? "3. Datos de esta compra"
                    : "Datos de esta compra"}
                </p>
                <p className="mt-0.5 text-[11px] text-slate-500">
                  Cantidad, costo del proveedor y vencimiento de este lote.
                </p>
              </div>
              {!isExistingProduct &&
                (() => {
                  const newBoxRow = tableRows.find((r) => !r.isExisting);
                  const lockToNewBox = Boolean(selectedBoxProduct && newBoxRow);
                  if (lockToNewBox && newBoxRow) {
                    return (
                      <div className="rounded-md border border-slate-200 bg-white px-2.5 py-1 text-xs">
                        <span className="text-slate-500">Ingresás: </span>
                        <strong className="text-slate-900">
                          {newBoxRow.name || "Caja"}
                          {Number.parseInt(newBoxRow.unitsPerPack, 10) > 1
                            ? ` (× ${newBoxRow.unitsPerPack} ${unitSymbol})`
                            : ""}
                        </strong>
                      </div>
                    );
                  }
                  if (tableRows.length >= 2) {
                    return (
                      <div className="flex items-center gap-2">
                        <label
                          htmlFor="arrived-pres-select"
                          className="text-xs text-slate-600"
                        >
                          Ingresás:
                        </label>
                        <select
                          id="arrived-pres-select"
                          value={arrivedUnifiedRow?.id ?? ""}
                          onChange={(e) => {
                            const nextId = e.target.value;
                            setArrivedPresId(nextId);
                            const nextRow = tableRows.find(
                              (r) => r.id === nextId,
                            );
                            const nextUpp = Number.parseInt(
                              nextRow?.unitsPerPack ?? "1",
                              10,
                            );
                            if (
                              (!Number.isFinite(nextUpp) || nextUpp <= 1) &&
                              costInputMode === "UNIT"
                            ) {
                              setCostInputMode("PACK");
                            }
                          }}
                          className="rounded-md border border-slate-300 bg-white px-2.5 py-1 text-xs font-semibold text-slate-900 focus:border-slate-500 focus:outline-none"
                        >
                          {tableRows.map((r) => {
                            const u = Number.parseInt(r.unitsPerPack, 10);
                            return (
                              <option key={r.id} value={r.id}>
                                {r.name}
                                {Number.isFinite(u) && u > 1
                                  ? ` (× ${u} ${unitSymbol})`
                                  : ""}
                              </option>
                            );
                          })}
                        </select>
                      </div>
                    );
                  }
                  return (
                    <div className="rounded-md border border-slate-200 bg-white px-2.5 py-1 text-xs">
                      <span className="text-slate-500">Ingresás: </span>
                      <strong className="text-slate-900">
                        {tableRows[0]?.name ?? activeUnit?.name ?? "Unidad"}
                      </strong>
                    </div>
                  );
                })()}
            </div>

            {/* Quantity, Pack Cost & Expiry */}
            <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
              <div>
                <label className="block text-xs font-semibold text-slate-800">
                  {quantityFieldLabel}
                </label>
                <input
                  ref={quantityRef}
                  type="number"
                  min={unitScale > 1 ? "0.001" : "1"}
                  step={unitScale > 1 ? "0.01" : "1"}
                  required
                  value={qtyInput}
                  onChange={(e) => setQtyInput(e.target.value)}
                  onKeyDown={(e) => handleKeyStep(e, costRef)}
                  className="mt-1 w-full rounded-lg border border-slate-300 bg-white px-3 py-2 text-sm font-semibold text-slate-900 focus:border-slate-900 focus:outline-none"
                />
              </div>

              <div>
                <label className="block text-xs font-semibold text-slate-800">
                  {costFieldLabel}
                </label>
                <input
                  ref={costRef}
                  type="number"
                  min="0"
                  step="0.01"
                  required
                  value={costPesos}
                  onChange={(e) => setCostPesos(e.target.value)}
                  onKeyDown={(e) =>
                    handleKeyStep(
                      e,
                      effectiveIsPerishable ? expiryRef : undefined,
                    )
                  }
                  placeholder={
                    effectiveCostInputMode === "SUBTOTAL"
                      ? "Ej: 9500.00"
                      : "Ej: 950.00"
                  }
                  className="mt-1 w-full rounded-lg border border-slate-300 bg-white px-3 py-2 text-sm font-semibold text-slate-900 focus:border-slate-900 focus:outline-none"
                />
              </div>

              {effectiveIsPerishable ? (
                <div>
                  <label className="block text-xs font-semibold text-slate-800">
                    Vencimiento *
                  </label>
                  <input
                    ref={expiryRef}
                    type="text"
                    inputMode="numeric"
                    maxLength={10}
                    required
                    value={expiryInput}
                    onChange={(e) => {
                      setExpiryInput((prev) =>
                        formatExpiryDateInput(e.target.value, prev),
                      );
                      setExpiryError(null);
                      setExpiryErrorCode(null);
                    }}
                    onBlur={() => {
                      if (!effectiveIsPerishable) return;
                      const err = validateExpiryFieldOnBlurWithCode(expiryInput);
                      setExpiryError(err?.error ?? null);
                      setExpiryErrorCode(err?.code ?? null);
                    }}
                    onKeyDown={(e) => handleKeyStep(e)}
                    placeholder="dd/mm/aaaa"
                    className={`mt-1 w-full rounded-lg border bg-white px-3 py-2 text-sm font-semibold text-slate-900 focus:outline-none ${
                      expiryError
                        ? "border-red-400 focus:border-red-600"
                        : "border-slate-300 focus:border-slate-900"
                    }`}
                  />
                  {expiryError && (
                    <p
                      data-error-code={expiryErrorCode ?? undefined}
                      className="mt-1 text-[11px] font-medium text-red-600"
                    >
                      {expiryError}
                    </p>
                  )}
                </div>
              ) : (
                <div className="mt-1 flex items-center self-end rounded-lg border border-dashed border-slate-200 bg-white/70 px-3 py-2 text-xs text-slate-500">
                  No perecedero (sin vencimiento)
                </div>
              )}
            </div>

            {/* Cost input mode, Discount %, IVA toolbar */}
            <div className="space-y-2 rounded-lg border border-slate-200 bg-white p-2.5">
              <div className="flex flex-wrap items-end justify-between gap-3">
                <div>
                  <span className="mb-1 block text-[11px] font-medium text-slate-600">
                    ¿Cómo cargás el costo?
                  </span>
                  <div className="inline-flex rounded-lg border border-slate-300 bg-white p-0.5 text-[11px] font-semibold">
                    <button
                      type="button"
                      onClick={() => setCostInputMode("PACK")}
                      className={`rounded-md px-2.5 py-1 transition ${
                        effectiveCostInputMode === "PACK"
                          ? "bg-slate-900 text-white"
                          : "text-slate-600 hover:text-slate-900"
                      }`}
                    >
                      {canUseUnitMode
                        ? `Por ${arrivedLabelName ?? "caja"}`
                        : `Por ${unitSymbol}`}
                    </button>
                    {canUseUnitMode && (
                      <button
                        type="button"
                        onClick={() => setCostInputMode("UNIT")}
                        className={`rounded-md px-2.5 py-1 transition ${
                          effectiveCostInputMode === "UNIT"
                            ? "bg-slate-900 text-white"
                            : "text-slate-600 hover:text-slate-900"
                        }`}
                      >
                        Por {unitSymbol}
                      </button>
                    )}
                    <button
                      type="button"
                      onClick={() => setCostInputMode("SUBTOTAL")}
                      className={`rounded-md px-2.5 py-1 transition ${
                        effectiveCostInputMode === "SUBTOTAL"
                          ? "bg-slate-900 text-white"
                          : "text-slate-600 hover:text-slate-900"
                      }`}
                    >
                      Total de la línea
                    </button>
                  </div>
                </div>

                <div>
                  <label
                    htmlFor="draft-item-discount"
                    className="mb-1 block text-[11px] font-medium text-slate-600"
                  >
                    Descuento (%)
                  </label>
                  <input
                    id="draft-item-discount"
                    type="number"
                    min="0"
                    max="100"
                    step="0.01"
                    value={discountInput}
                    onChange={(e) => setDiscountInput(e.target.value)}
                    onKeyDown={(e) => {
                      if (e.key === "Enter") {
                        e.preventDefault();
                      }
                    }}
                    placeholder="0"
                    className={`w-20 rounded-lg border bg-white px-2.5 py-1 text-right text-xs font-semibold text-slate-900 focus:outline-none ${
                      parsedDiscountBps === null
                        ? "border-red-400 focus:border-red-600"
                        : "border-slate-300 focus:border-slate-900"
                    }`}
                  />
                </div>

                <div>
                  <span className="mb-1 block text-[11px] font-medium text-slate-600">
                    IVA
                  </span>
                  <div className="inline-flex rounded-lg border border-slate-300 bg-white p-0.5 text-[11px] font-semibold">
                    {IVA_OPTIONS.map((opt) => (
                      <button
                        key={opt.value}
                        type="button"
                        onClick={() => setIvaBps(opt.value)}
                        className={`rounded-md px-2.5 py-1 transition ${
                          ivaBps === opt.value
                            ? opt.value > 0
                              ? "bg-amber-600 text-white"
                              : "bg-slate-900 text-white"
                            : "text-slate-600 hover:text-slate-900"
                        }`}
                      >
                        {opt.shortLabel}
                      </button>
                    ))}
                  </div>
                </div>
              </div>

              <p className="text-[11px] text-slate-500">
                {effectiveCostInputMode === "SUBTOTAL"
                  ? `Ingresá el monto total del renglón en la factura; el costo por ${activeUnitsPerPack > 1 ? (arrivedLabelName ?? "caja") : unitSymbol} se calcula solo.`
                  : effectiveCostInputMode === "UNIT"
                    ? `Ingresá el costo de 1 ${unitSymbol}; se calcula el costo de ${arrivedLabelName ?? "la caja"}.`
                    : activeUnitsPerPack > 1
                      ? `Ingresá el costo de 1 ${arrivedLabelName ?? "caja"}.`
                      : `Ingresá el costo de 1 ${unitSymbol}.`}
              </p>

              {parsedDiscountBps === null && (
                <p className="text-[11px] font-medium text-red-600">
                  Ingresá un descuento entre 0% y 100%.
                </p>
              )}

              {computedCostBreakdown &&
                ((parsedDiscountBps ?? 0) > 0 ||
                  ivaBps > 0 ||
                  effectiveCostInputMode !== "PACK") && (
                  <div className="flex flex-wrap items-center gap-x-2 gap-y-1 border-t border-slate-200 pt-2 text-[11px] text-slate-600">
                    <span>
                      Bruto:{" "}
                      <strong className="text-slate-800">
                        {formatMoneyCents(computedCostBreakdown.grossLineCents)}
                      </strong>
                    </span>
                    {(parsedDiscountBps ?? 0) > 0 && (
                      <span>
                        · Desc. {formatBpsPercent(parsedDiscountBps ?? 0)}:{" "}
                        <strong className="text-emerald-700">
                          -{formatMoneyCents(computedCostBreakdown.discountCents)}
                        </strong>
                      </span>
                    )}
                    {ivaBps > 0 && (
                      <span>
                        · IVA {formatBpsPercent(ivaBps)}:{" "}
                        <strong className="text-amber-800">
                          +{formatMoneyCents(computedCostBreakdown.ivaCents)}
                        </strong>
                      </span>
                    )}
                    <span>
                      · Final:{" "}
                      <strong className="text-slate-900">
                        {formatMoneyCents(computedCostBreakdown.lineTotalCents)}
                      </strong>
                    </span>
                    {previewUnitDisplayCents !== null && (
                      <span className="text-slate-500">
                        ({formatMoneyCents(previewUnitDisplayCents)} c/u)
                      </span>
                    )}
                  </div>
                )}

              {effectiveCostInputMode === "SUBTOTAL" &&
                (parsedDiscountBps ?? 0) > 0 && (
                  <p className="text-[10px] font-medium text-amber-800">
                    El descuento se está aplicando sobre el subtotal ingresado.
                  </p>
                )}
            </div>
          </div>
          {hasAffectedExpiryDates && (
            <div className="rounded-lg border border-amber-200 bg-amber-50 px-3 py-2 text-xs text-amber-900">
              Al guardar como no perecedero se limpiará la fecha de vencimiento
              de las líneas de este producto en el borrador.
            </div>
          )}

          {existingPreviewProductId && existingPreviewPresId && (
            <div className="space-y-2.5 border-t border-slate-200 pt-4 text-xs text-slate-800">
              {(costPreview?.hasAlert || costAlertInfo) && (
                <div className="flex items-start gap-2 rounded-lg border border-amber-300 bg-amber-50 px-3 py-2 text-xs text-amber-950">
                  <ExclamationTriangleIcon className="mt-0.5 h-4 w-4 shrink-0 text-amber-600" />
                  <div className="space-y-0.5">
                    {costPreview?.prevUnitCostCents != null ? (
                      <div className="font-semibold">
                        El costo subió{" "}
                        {costPreview.increasePct != null
                          ? `+${costPreview.increasePct}%`
                          : ""}{" "}
                        ({formatMoneyCents(costPreview.prevUnitCostCents)} →{" "}
                        {formatMoneyCents(costPreview.newUnitCostCents)} por{" "}
                        {costPreview.unitSymbol}). Revisá los precios de venta.
                      </div>
                    ) : costAlertInfo ? (
                      <div className="font-semibold">
                        {costAlertInfo.message}. Revisá los precios de venta.
                      </div>
                    ) : null}
                  </div>
                </div>
              )}

              <div className="flex items-center justify-between gap-2">
                <span className="text-xs font-semibold text-slate-800">
                  Precios de venta de este producto
                </span>
                {Object.values(panelPriceInputs).some(
                  (v) => v.trim() !== "",
                ) && (
                  <span className="rounded-full bg-emerald-100 px-2 py-0.5 text-[10px] font-semibold text-emerald-800">
                    Editados
                  </span>
                )}
              </div>

              {(() => {
                const previewPresentations =
                  costPreview && costPreview.presentations.length > 0
                    ? costPreview.presentations
                    : presentationOptions
                        .filter((p) => !p.isNewInline)
                        .map((p) => ({
                          presentationId: p.id,
                          name: p.name,
                          unitsPerPack: p.unitsPerPack,
                          currentSalePriceCents: p.salePriceCents,
                          currentSalePriceSince: null,
                          suggestedSalePriceCents: null,
                        }));

                return (
                  <div className="space-y-2.5">
                    <div className="space-y-1.5">
                      <div className="hidden grid-cols-3 gap-3 text-xs font-semibold text-slate-800 sm:grid">
                        <span>Presentación</span>
                        <span>Precio actual</span>
                        <span>Nuevo precio (opcional)</span>
                      </div>
                      <div className="divide-y divide-slate-100">
                        {previewPresentations.map((pres) => {
                          const inputVal =
                            panelPriceInputs[pres.presentationId] ?? "";
                          const showSuggested =
                            (costPreview?.hasAlert || costAlertInfo) &&
                            pres.suggestedSalePriceCents != null;
                          return (
                            <div
                              key={pres.presentationId}
                              className="grid grid-cols-1 items-start gap-3 py-2 first:pt-0 sm:grid-cols-3"
                            >
                              <div className="sm:pt-2">
                                <span className="mb-0.5 block text-xs font-semibold text-slate-800 sm:hidden">
                                  Presentación
                                </span>
                                <div className="text-sm font-semibold text-slate-900">
                                  {pres.name}
                                  {pres.unitsPerPack > 1
                                    ? ` (${pres.unitsPerPack} un)`
                                    : ""}
                                </div>
                              </div>

                              <div className="sm:pt-0.5">
                                <span className="mb-0.5 block text-xs font-semibold text-slate-800 sm:hidden">
                                  Precio actual
                                </span>
                                <div className="text-sm font-semibold text-slate-900">
                                  {pres.currentSalePriceCents != null
                                    ? formatMoneyCents(
                                        pres.currentSalePriceCents,
                                      )
                                    : "Sin precio"}
                                </div>
                                {pres.currentSalePriceSince && (
                                  <div className="text-[11px] text-slate-500">
                                    desde{" "}
                                    {isoDateToDisplay(
                                      pres.currentSalePriceSince.slice(0, 10),
                                    )}
                                  </div>
                                )}
                              </div>

                              <div>
                                <span className="mb-1 block text-xs font-semibold text-slate-800 sm:hidden">
                                  Nuevo precio (opcional)
                                </span>
                                <input
                                  type="number"
                                  min="0"
                                  step="0.01"
                                  value={inputVal}
                                  onChange={(e) =>
                                    setPanelPriceInputs((prev) => ({
                                      ...prev,
                                      [pres.presentationId]: e.target.value,
                                    }))
                                  }
                                  placeholder="Mantener actual"
                                  className="w-full rounded-lg border border-slate-300 bg-white px-3 py-2 text-sm font-semibold text-slate-900 focus:border-slate-900 focus:outline-none"
                                />
                                {(inputVal.trim() !== "" || showSuggested) && (
                                  <div className="mt-1.5 flex flex-wrap items-center gap-1.5">
                                    {inputVal.trim() !== "" && (
                                      <button
                                        type="button"
                                        onClick={() =>
                                          setPanelPriceInputs((prev) => ({
                                            ...prev,
                                            [pres.presentationId]: "",
                                          }))
                                        }
                                        className="rounded border border-slate-300 bg-white px-2 py-1 text-[10px] font-medium text-slate-600 hover:bg-slate-100"
                                      >
                                        Mantener actual
                                      </button>
                                    )}
                                    {showSuggested && (
                                      <button
                                        type="button"
                                        onClick={() =>
                                          setPanelPriceInputs((prev) => ({
                                            ...prev,
                                            [pres.presentationId]:
                                              centsToPesosInput(
                                                pres.suggestedSalePriceCents!,
                                              ),
                                          }))
                                        }
                                        className="rounded border border-amber-400 bg-amber-50 px-2 py-1 text-[10px] font-semibold text-amber-950 hover:bg-amber-100"
                                      >
                                        Usar sugerido:{" "}
                                        {formatMoneyCents(
                                          pres.suggestedSalePriceCents!,
                                        )}
                                      </button>
                                    )}
                                  </div>
                                )}
                              </div>
                            </div>
                          );
                        })}
                        {previewPresentations.length === 0 && (
                          <div className="py-2 text-center text-xs text-slate-500">
                            Cargando presentaciones...
                          </div>
                        )}
                      </div>
                    </div>

                    {costPreview && costPreview.warnings.length > 0 && (
                      <div className="space-y-1">
                        {costPreview.warnings.map((w, idx) => (
                          <div
                            key={`${w.code}-${idx}`}
                            data-warning-code={w.code}
                            className={`flex items-center gap-1.5 rounded-md border px-2.5 py-1.5 text-[11px] font-medium ${
                              w.code === "BELOW_COST"
                                ? "border-red-200 bg-red-50 text-red-800"
                                : "border-amber-200 bg-amber-50 text-amber-900"
                            }`}
                          >
                            <ExclamationTriangleIcon
                              className={`h-3.5 w-3.5 shrink-0 ${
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
                  </div>
                );
              })()}
            </div>
          )}

          {!existingPreviewProductId && costAlertInfo && (
            <div className="flex items-start gap-2 rounded-lg border border-amber-300 bg-amber-50 px-3 py-2 text-xs text-amber-950">
              <ExclamationTriangleIcon className="mt-0.5 h-4 w-4 shrink-0 text-amber-600" />
              <div>
                <span className="font-semibold">Suba de costo detectada: </span>
                <span>{costAlertInfo.message}</span>
              </div>
            </div>
          )}
        </div>

        <div className="flex flex-wrap items-center justify-between gap-3 border-t border-slate-200 bg-slate-50 px-5 py-3.5">
          <div className="text-xs text-slate-600">
            Subtotal línea:{" "}
            <strong className="text-sm text-slate-900">
              {computedLineTotalPreview !== null
                ? formatCents(computedLineTotalPreview)
                : "$0,00"}
            </strong>
            {activeUnitsPerPack > 1 &&
              previewBaseUnits > 0 &&
              previewUnitDisplayCents !== null && (
                <span className="ml-2 text-[11px] font-medium text-slate-500">
                  = {previewBaseUnits} {unitSymbol} ·{" "}
                  {formatMoneyCents(previewUnitDisplayCents)} c/u
                </span>
              )}
          </div>
          <div className="flex flex-wrap items-center gap-2">
            <button
              type="button"
              onClick={requestClose}
              className="rounded-lg border border-slate-300 bg-white px-3.5 py-2 text-xs font-medium text-slate-700 hover:bg-slate-100"
            >
              Cancelar
            </button>
            {mode.type === "edit" && onAddAnother && (
              <button
                type="button"
                disabled={submitting}
                onClick={onAddAnother}
                className="rounded-lg border border-slate-300 bg-white px-3.5 py-2 text-xs font-semibold text-slate-800 hover:bg-slate-100 disabled:opacity-50"
              >
                Agregar otra línea de este producto
              </button>
            )}
            <button
              type="submit"
              disabled={submitting}
              className="rounded-lg bg-slate-900 px-4 py-2 text-xs font-semibold text-white hover:bg-slate-800 disabled:opacity-50"
            >
              {submitting
                ? "Guardando..."
                : mode.type === "edit"
                  ? "Guardar cambios"
                  : "Agregar al ingreso"}
            </button>
          </div>
        </div>
      </form>

      <ConfirmDialog
        open={confirmDiscardChanges}
        variant="warning"
        confirmTone="danger"
        title="¿Descartar cambios?"
        description="Hay cambios sin guardar en este producto. Si salís ahora, se van a perder."
        cancelLabel="Seguir editando"
        confirmLabel="Descartar"
        onCancel={() => setConfirmDiscardChanges(false)}
        onConfirm={onClose}
      />
    </div>
  );
}
