import { useCallback, useEffect, useState } from "react";
import { getVersion } from "@tauri-apps/api/app";
import { invoke } from "@tauri-apps/api/core";
import { check, type Update } from "@tauri-apps/plugin-updater";
import {
  AdjustmentsHorizontalIcon,
  ArrowDownTrayIcon,
  ArrowPathIcon,
  CheckCircleIcon,
  CircleStackIcon,
  DocumentTextIcon,
  LockClosedIcon,
  LockOpenIcon,
  PencilSquareIcon,
  PlusIcon,
  QrCodeIcon,
  ShieldCheckIcon,
  TrashIcon,
} from "@heroicons/react/24/outline";
import { api } from "../../../api/tauri";
import { LinkScannerModal } from "../../../components/LinkScannerModal";
import { ConfirmDialog } from "../../../shared/components/ConfirmDialog";
import { useAdmin } from "../../../shared/context/AdminContext";
import type { Scanner } from "../../../types/domain";
import { isAdminRequiredError } from "../../inventory/utils/inventoryFormat";
import { formatBackendError } from "../../purchases/api/purchasesApi";
import {
  catalogApi,
  settingsApi,
  type AppSettingsDto,
} from "../api/settingsApi";
import { AutoBackupCard } from "../components/AutoBackupCard";
import { formatFileSize } from "../utils/settingsFormat";

interface SettingsPageProps {
  onConfigUpdated: () => Promise<void>;
}

function extractError(err: unknown): string {
  if (typeof err === "string") return err;
  return formatBackendError(err);
}

export function SettingsPage({ onConfigUpdated }: SettingsPageProps) {
  const {
    status: adminStatus,
    openAdminModal,
    lock,
    refreshStatus,
  } = useAdmin();

  const [settings, setSettings] = useState<AppSettingsDto | null>(null);
  const [scanners, setScanners] = useState<Scanner[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [toast, setToast] = useState<string | null>(null);

  // Business & Alerts form
  const [businessName, setBusinessName] = useState("");
  const [expiryDays, setExpiryDays] = useState("14");
  const [costAlertPct, setCostAlertPct] = useState("5");
  const [lowMarginPct, setLowMarginPct] = useState("10");
  const [adminTimeoutMin, setAdminTimeoutMin] = useState("10");
  const [savingGeneral, setSavingGeneral] = useState(false);
  const [savingTimeout, setSavingTimeout] = useState(false);

  // App updater state
  const [appVersion, setAppVersion] = useState<string>("—");
  const [checkingUpdate, setCheckingUpdate] = useState(false);
  const [availableUpdate, setAvailableUpdate] = useState<Update | null>(null);
  const [updateStatusMsg, setUpdateStatusMsg] = useState<string | null>(null);
  const [updateErrorMsg, setUpdateErrorMsg] = useState<string | null>(null);
  const [installingUpdate, setInstallingUpdate] = useState(false);
  const [downloadPct, setDownloadPct] = useState<number | null>(null);

  // Scanners management
  const [linkModalOpen, setLinkModalOpen] = useState(false);
  const [editingScannerId, setEditingScannerId] = useState<string | null>(null);
  const [editingScannerName, setEditingScannerName] = useState("");
  const [busyScannerId, setBusyScannerId] = useState<string | null>(null);
  const [confirmUnlink, setConfirmUnlink] = useState<Scanner | null>(null);

  // Catalog images management
  const [linkingCatalogImgs, setLinkingCatalogImgs] = useState(false);
  const [copyingCatalogImgs, setCopyingCatalogImgs] = useState(false);

  const loadAll = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const [cfg, scList] = await Promise.all([
        settingsApi.settingsGet(),
        api.listScanners(),
      ]);
      setSettings(cfg);
      setScanners(scList);
      setBusinessName(cfg.businessName ?? "");
      setExpiryDays(String(cfg.expiryAlertDays));
      setCostAlertPct(String(cfg.costAlertPct));
      setLowMarginPct(String(cfg.lowMarginPct));
      setAdminTimeoutMin(String(cfg.adminTimeoutMin));
    } catch (err) {
      setError(extractError(err));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void loadAll();
    getVersion()
      .then((v) => setAppVersion(v))
      .catch(() => setAppVersion("1.0.0"));
  }, [loadAll]);

  useEffect(() => {
    if (!toast) return;
    const t = window.setTimeout(() => setToast(null), 4000);
    return () => window.clearTimeout(t);
  }, [toast]);

  async function handleSaveGeneral(e: React.FormEvent) {
    e.preventDefault();
    setError(null);
    const parsedDays = Number.parseInt(expiryDays, 10);
    const parsedCost = Number(costAlertPct.replace(",", "."));
    const parsedMargin = Number(lowMarginPct.replace(",", "."));
    if (!Number.isFinite(parsedDays) || parsedDays < 1 || parsedDays > 365) {
      setError("El plazo de vencimientos debe estar entre 1 y 365 días.");
      return;
    }
    if (!Number.isFinite(parsedCost) || parsedCost < 0 || parsedCost > 500) {
      setError("La alerta de suba de costo debe estar entre 0% y 500%.");
      return;
    }
    if (
      !Number.isFinite(parsedMargin) ||
      parsedMargin < 0 ||
      parsedMargin > 100
    ) {
      setError("La alerta de margen bajo debe estar entre 0% y 100%.");
      return;
    }

    setSavingGeneral(true);
    try {
      const next = await settingsApi.settingsUpdate({
        businessName,
        expiryAlertDays: parsedDays,
        costAlertPct: parsedCost,
        lowMarginPct: parsedMargin,
        adminTimeoutMin: null,
      });
      setSettings(next);
      setBusinessName(next.businessName ?? "");
      await onConfigUpdated();
      setToast("Datos del negocio y parámetros de alertas guardados.");
    } catch (err) {
      setError(extractError(err));
    } finally {
      setSavingGeneral(false);
    }
  }

  async function handleSaveTimeout(e: React.FormEvent) {
    e.preventDefault();
    if (!settings) return;
    setError(null);

    if (settings.hasAdminPassword && !adminStatus.unlocked) {
      openAdminModal("auto");
      return;
    }

    const parsedTimeout = Number.parseInt(adminTimeoutMin, 10);
    if (
      !Number.isFinite(parsedTimeout) ||
      parsedTimeout < 1 ||
      parsedTimeout > 1440
    ) {
      setError(
        "El tiempo de inactividad admin debe estar entre 1 y 1440 minutos.",
      );
      return;
    }

    setSavingTimeout(true);
    try {
      const next = await settingsApi.settingsUpdate({
        expiryAlertDays: settings.expiryAlertDays,
        costAlertPct: settings.costAlertPct,
        lowMarginPct: settings.lowMarginPct,
        adminTimeoutMin: parsedTimeout,
      });
      setSettings(next);
      setAdminTimeoutMin(String(next.adminTimeoutMin));
      await refreshStatus();
      setToast("Tiempo de sesión de administrador actualizado.");
    } catch (err) {
      if (isAdminRequiredError(err)) {
        await refreshStatus();
        openAdminModal("auto");
      } else {
        setError(extractError(err));
      }
    } finally {
      setSavingTimeout(false);
    }
  }

  async function handleRenameScanner(scannerId: string) {
    const clean = editingScannerName.trim();
    if (!clean) {
      setError("El nombre del scanner no puede estar vacío.");
      return;
    }
    setBusyScannerId(scannerId);
    setError(null);
    try {
      await settingsApi.settingsRenameScanner(scannerId, clean);
      setEditingScannerId(null);
      const list = await api.listScanners();
      setScanners(list);
      setToast("Scanner renombrado.");
    } catch (err) {
      setError(extractError(err));
    } finally {
      setBusyScannerId(null);
    }
  }

  async function handleConfirmUnlink() {
    if (!confirmUnlink) return;
    const target = confirmUnlink;
    setBusyScannerId(target.id);
    setError(null);
    try {
      await api.unlinkScanner(target.id);
      setConfirmUnlink(null);
      const list = await api.listScanners();
      setScanners(list);
      setToast(`Scanner "${target.name}" desvinculado.`);
    } catch (err) {
      setError(extractError(err));
      setConfirmUnlink(null);
    } finally {
      setBusyScannerId(null);
    }
  }

  async function handleLinkCatalogImages() {
    setError(null);
    setLinkingCatalogImgs(true);
    try {
      const picked = await catalogApi.pickImagesFolder();
      if (!picked) return;
      const next = await catalogApi.linkImagesFolder(picked);
      setSettings(next);
      setToast(
        `Carpeta de imágenes vinculada (${next.catalogImagesCount.toLocaleString("es-AR")} fotos).`,
      );
    } catch (err) {
      setError(extractError(err));
    } finally {
      setLinkingCatalogImgs(false);
    }
  }

  async function handleCopyCatalogImages() {
    setError(null);
    setCopyingCatalogImgs(true);
    try {
      const picked = await catalogApi.pickImagesFolder();
      if (!picked) return;
      const res = await catalogApi.copyImagesFolder(picked);
      const next = await settingsApi.settingsGet();
      setSettings(next);
      setToast(
        `Imágenes copiadas a esta PC: ${res.copiedCount.toLocaleString("es-AR")} nuevas (${res.totalCount.toLocaleString("es-AR")} en total).`,
      );
    } catch (err) {
      setError(extractError(err));
    } finally {
      setCopyingCatalogImgs(false);
    }
  }

  async function handleOpenLogs() {
    setError(null);
    try {
      await settingsApi.openLogsFolder();
    } catch (err) {
      setError(extractError(err));
    }
  }

  async function handleCheckUpdates() {
    setCheckingUpdate(true);
    setUpdateStatusMsg(null);
    setUpdateErrorMsg(null);
    setAvailableUpdate(null);
    setDownloadPct(null);
    try {
      const update = await check();
      if (update) {
        setAvailableUpdate(update);
      } else {
        setUpdateStatusMsg("Estás usando la última versión disponible.");
      }
    } catch {
      setUpdateErrorMsg(
        "No se pudo conectar con GitHub Releases. Verificá tu conexión a internet o si ya hay una versión publicada.",
      );
    } finally {
      setCheckingUpdate(false);
    }
  }

  async function handleInstallUpdate() {
    if (!availableUpdate) return;
    setInstallingUpdate(true);
    setUpdateErrorMsg(null);
    setDownloadPct(0);
    let totalBytes = 0;
    let downloadedBytes = 0;
    try {
      await availableUpdate.downloadAndInstall((event) => {
        if (event.event === "Started") {
          totalBytes = event.data.contentLength ?? 0;
        } else if (event.event === "Progress") {
          downloadedBytes += event.data.chunkLength;
          if (totalBytes > 0) {
            setDownloadPct(
              Math.min(100, Math.round((downloadedBytes / totalBytes) * 100)),
            );
          }
        } else if (event.event === "Finished") {
          setDownloadPct(100);
        }
      });
      setToast("Actualización instalada. Reiniciando MStocker...");
      await invoke("app_restart");
    } catch (err) {
      setUpdateErrorMsg(
        `No se pudo descargar o instalar la actualización: ${extractError(err)}`,
      );
      setInstallingUpdate(false);
    }
  }

  return (
    <div className="flex h-full flex-col overflow-y-auto p-6">
      <div className="mx-auto w-full max-w-6xl space-y-5">
        <div className="border-b border-slate-200 pb-3">
          <h1 className="text-xl font-bold text-slate-900">Configuración</h1>
          <p className="text-xs text-slate-500">
            Parámetros de alertas, seguridad administrador, scanners USB y
            copias de seguridad
          </p>
        </div>

        {toast && (
          <div className="flex items-center gap-2 rounded-lg border border-emerald-200 bg-emerald-50 px-4 py-2.5 text-xs font-medium text-emerald-900">
            <CheckCircleIcon className="h-4 w-4 shrink-0 text-emerald-600" />
            <span>{toast}</span>
          </div>
        )}

        {error && (
          <div className="rounded-lg border border-red-200 bg-red-50 px-4 py-3 text-xs font-medium text-red-700">
            {error}
          </div>
        )}

        {loading && !settings ? (
          <div className="rounded-xl border border-slate-200 bg-white px-4 py-12 text-center text-xs text-slate-500">
            Cargando configuración...
          </div>
        ) : (
          <>
            <div className="grid grid-cols-1 gap-5 lg:grid-cols-2">
            {/* Card 1: Alertas y parámetros */}
            <form
              onSubmit={handleSaveGeneral}
              className="flex flex-col rounded-xl border border-slate-200 bg-white shadow-xs"
            >
              <div className="flex items-center gap-2 border-b border-slate-200 bg-slate-50 px-5 py-3">
                <AdjustmentsHorizontalIcon className="h-4 w-4 text-slate-600" />
                <h2 className="text-xs font-semibold uppercase tracking-wide text-slate-700">
                  Negocio y alertas
                </h2>
              </div>

              <div className="flex-1 space-y-4 p-5 text-xs">
                <div>
                  <label
                    htmlFor="cfg-business-name"
                    className="block font-medium text-slate-700"
                  >
                    Nombre del negocio
                  </label>
                  <input
                    id="cfg-business-name"
                    type="text"
                    maxLength={80}
                    value={businessName}
                    onChange={(e) => setBusinessName(e.target.value)}
                    placeholder="Ej: Almacén Don Pepe (vacío muestra MStocker)"
                    className="mt-1 w-full rounded-lg border border-slate-300 bg-white px-3 py-2 text-sm text-slate-900 focus:border-slate-900 focus:outline-none"
                  />
                  <p className="mt-1 text-[10px] text-slate-500">
                    Se muestra en la barra lateral y en los comprobantes
                    impresos.
                  </p>
                </div>

                <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
                  <div>
                    <label
                      htmlFor="cfg-expiry-days"
                      className="block font-medium text-slate-700"
                    >
                      Vencimientos (días)
                    </label>
                    <input
                      id="cfg-expiry-days"
                      type="number"
                      min="1"
                      max="365"
                      required
                      value={expiryDays}
                      onChange={(e) => setExpiryDays(e.target.value)}
                      className="mt-1 w-full rounded-lg border border-slate-300 bg-white px-3 py-2 text-sm font-semibold text-slate-900 focus:border-slate-900 focus:outline-none"
                    />
                    <p className="mt-1 text-[10px] text-slate-500">
                      Aviso previo al vencer.
                    </p>
                  </div>

                  <div>
                    <label
                      htmlFor="cfg-cost-alert"
                      className="block font-medium text-slate-700"
                    >
                      Suba costo (%)
                    </label>
                    <input
                      id="cfg-cost-alert"
                      type="number"
                      min="0"
                      max="500"
                      step="0.5"
                      required
                      value={costAlertPct}
                      onChange={(e) => setCostAlertPct(e.target.value)}
                      className="mt-1 w-full rounded-lg border border-slate-300 bg-white px-3 py-2 text-sm font-semibold text-slate-900 focus:border-slate-900 focus:outline-none"
                    />
                    <p className="mt-1 text-[10px] text-slate-500">
                      Alerta al cargar compras.
                    </p>
                  </div>

                  <div>
                    <label
                      htmlFor="cfg-low-margin"
                      className="block font-medium text-slate-700"
                    >
                      Margen bajo (%)
                    </label>
                    <input
                      id="cfg-low-margin"
                      type="number"
                      min="0"
                      max="100"
                      step="0.5"
                      required
                      value={lowMarginPct}
                      onChange={(e) => setLowMarginPct(e.target.value)}
                      className="mt-1 w-full rounded-lg border border-slate-300 bg-white px-3 py-2 text-sm font-semibold text-slate-900 focus:border-slate-900 focus:outline-none"
                    />
                    <p className="mt-1 text-[10px] text-slate-500">
                      Umbral en Productos.
                    </p>
                  </div>
                </div>
              </div>

              <div className="flex justify-end border-t border-slate-200 bg-slate-50 px-5 py-3">
                <button
                  type="submit"
                  disabled={savingGeneral}
                  className="rounded-lg bg-slate-900 px-4 py-2 text-xs font-semibold text-white hover:bg-slate-800 disabled:opacity-50"
                >
                  {savingGeneral ? "Guardando..." : "Guardar cambios"}
                </button>
              </div>
            </form>

            {/* Card 2: Seguridad administrador */}
            <div className="flex flex-col rounded-xl border border-slate-200 bg-white shadow-xs">
              <div className="flex items-center gap-2 border-b border-slate-200 bg-slate-50 px-5 py-3">
                <ShieldCheckIcon className="h-4 w-4 text-slate-600" />
                <h2 className="text-xs font-semibold uppercase tracking-wide text-slate-700">
                  Seguridad (Modo administrador)
                </h2>
              </div>

              <div className="flex-1 space-y-4 p-5 text-xs">
                <div className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-slate-200 bg-slate-50 px-3.5 py-2.5">
                  <div className="flex items-center gap-2">
                    {adminStatus.unlocked ? (
                      <LockOpenIcon className="h-4 w-4 text-emerald-600" />
                    ) : (
                      <LockClosedIcon className="h-4 w-4 text-slate-500" />
                    )}
                    <div>
                      <p className="font-semibold text-slate-900">
                        {!adminStatus.configured
                          ? "Clave no configurada"
                          : adminStatus.unlocked
                            ? `Admin desbloqueado · ${adminStatus.remainingMinutes} min restantes`
                            : "Admin bloqueado"}
                      </p>
                      <p className="text-[11px] text-slate-500">
                        Protege Finanzas, costos, ajustes manuales y cierres de
                        conteo.
                      </p>
                    </div>
                  </div>
                </div>

                <div className="flex flex-wrap gap-2">
                  {!adminStatus.configured ? (
                    <button
                      type="button"
                      onClick={() => openAdminModal("auto")}
                      className="rounded-lg bg-slate-900 px-3.5 py-2 text-xs font-semibold text-white hover:bg-slate-800"
                    >
                      Configurar clave
                    </button>
                  ) : adminStatus.unlocked ? (
                    <>
                      <button
                        type="button"
                        onClick={() => openAdminModal("change")}
                        className="rounded-lg border border-slate-300 bg-white px-3.5 py-2 text-xs font-semibold text-slate-700 hover:bg-slate-100"
                      >
                        Cambiar clave
                      </button>
                      <button
                        type="button"
                        onClick={() => void lock()}
                        className="rounded-lg border border-slate-300 bg-white px-3.5 py-2 text-xs font-semibold text-slate-700 hover:bg-slate-100"
                      >
                        Bloquear ahora
                      </button>
                    </>
                  ) : (
                    <>
                      <button
                        type="button"
                        onClick={() => openAdminModal("auto")}
                        className="rounded-lg bg-slate-900 px-3.5 py-2 text-xs font-semibold text-white hover:bg-slate-800"
                      >
                        Activar modo administrador
                      </button>
                      <button
                        type="button"
                        onClick={() => openAdminModal("change")}
                        className="rounded-lg border border-slate-300 bg-white px-3.5 py-2 text-xs font-semibold text-slate-700 hover:bg-slate-100"
                      >
                        Cambiar clave
                      </button>
                    </>
                  )}
                </div>

                <form
                  onSubmit={handleSaveTimeout}
                  className="flex flex-wrap items-end gap-2 border-t border-slate-200 pt-3"
                >
                  <div>
                    <label
                      htmlFor="cfg-admin-timeout"
                      className="block font-medium text-slate-700"
                    >
                      Tiempo de inactividad (minutos)
                    </label>
                    <input
                      id="cfg-admin-timeout"
                      type="number"
                      min="1"
                      max="1440"
                      required
                      value={adminTimeoutMin}
                      onChange={(e) => setAdminTimeoutMin(e.target.value)}
                      className="mt-1 w-32 rounded-lg border border-slate-300 bg-white px-3 py-1.5 text-sm font-semibold text-slate-900 focus:border-slate-900 focus:outline-none"
                    />
                  </div>
                  <button
                    type="submit"
                    disabled={savingTimeout}
                    className="inline-flex items-center gap-1 rounded-lg border border-slate-300 bg-white px-3.5 py-2 text-xs font-semibold text-slate-700 hover:bg-slate-100 disabled:opacity-50"
                  >
                    {settings?.hasAdminPassword && !adminStatus.unlocked && (
                      <LockClosedIcon className="h-3.5 w-3.5 text-slate-400" />
                    )}
                    <span>{savingTimeout ? "Guardando..." : "Guardar"}</span>
                  </button>
                </form>
              </div>
            </div>

            {/* Card 3: Scanners USB */}
            <div className="flex flex-col rounded-xl border border-slate-200 bg-white shadow-xs">
              <div className="flex items-center justify-between gap-2 border-b border-slate-200 bg-slate-50 px-5 py-3">
                <div className="flex items-center gap-2">
                  <QrCodeIcon className="h-4 w-4 text-slate-600" />
                  <h2 className="text-xs font-semibold uppercase tracking-wide text-slate-700">
                    Scanners USB ({scanners.length})
                  </h2>
                </div>
                <button
                  type="button"
                  onClick={() => setLinkModalOpen(true)}
                  className="inline-flex items-center gap-1 rounded-md border border-slate-300 bg-white px-2.5 py-1 text-[11px] font-semibold text-slate-800 hover:bg-slate-100"
                >
                  <PlusIcon className="h-3.5 w-3.5" />
                  Vincular scanner
                </button>
              </div>

              <div className="flex-1 p-5 text-xs">
                {scanners.length === 0 ? (
                  <div className="rounded-lg border border-dashed border-slate-200 px-4 py-8 text-center text-slate-500">
                    No hay scanners vinculados todavía.
                  </div>
                ) : (
                  <div className="divide-y divide-slate-100 rounded-lg border border-slate-200">
                    {scanners.map((sc) => {
                      const isEditing = editingScannerId === sc.id;
                      const isBusy = busyScannerId === sc.id;
                      return (
                        <div
                          key={sc.id}
                          className="flex flex-wrap items-center justify-between gap-2 px-3.5 py-2.5"
                        >
                          {isEditing ? (
                            <div className="flex flex-1 items-center gap-2">
                              <input
                                type="text"
                                autoFocus
                                value={editingScannerName}
                                onChange={(e) =>
                                  setEditingScannerName(e.target.value)
                                }
                                onKeyDown={(e) => {
                                  if (e.key === "Enter") {
                                    e.preventDefault();
                                    void handleRenameScanner(sc.id);
                                  } else if (e.key === "Escape") {
                                    setEditingScannerId(null);
                                  }
                                }}
                                className="min-w-0 flex-1 rounded border border-slate-300 px-2 py-1 text-xs text-slate-900 focus:border-slate-900 focus:outline-none"
                              />
                              <button
                                type="button"
                                disabled={isBusy}
                                onClick={() => void handleRenameScanner(sc.id)}
                                className="rounded bg-slate-900 px-2.5 py-1 text-[11px] font-semibold text-white hover:bg-slate-800"
                              >
                                Guardar
                              </button>
                              <button
                                type="button"
                                onClick={() => setEditingScannerId(null)}
                                className="rounded border border-slate-300 px-2 py-1 text-[11px] text-slate-600 hover:bg-slate-100"
                              >
                                Cancelar
                              </button>
                            </div>
                          ) : (
                            <>
                              <div className="min-w-0">
                                <p className="font-semibold text-slate-900">
                                  {sc.name}
                                </p>
                                <p className="truncate font-mono text-[10px] text-slate-500">
                                  {sc.code}
                                </p>
                              </div>
                              <div className="flex items-center gap-1.5">
                                <button
                                  type="button"
                                  disabled={isBusy}
                                  onClick={() => {
                                    setEditingScannerId(sc.id);
                                    setEditingScannerName(sc.name);
                                  }}
                                  className="inline-flex items-center gap-1 rounded border border-slate-200 bg-white px-2 py-1 text-[11px] font-medium text-slate-700 hover:bg-slate-100"
                                >
                                  <PencilSquareIcon className="h-3.5 w-3.5" />
                                  Renombrar
                                </button>
                                <button
                                  type="button"
                                  disabled={isBusy}
                                  onClick={() => setConfirmUnlink(sc)}
                                  className="inline-flex items-center gap-1 rounded border border-red-200 bg-white px-2 py-1 text-[11px] font-medium text-red-700 hover:bg-red-50"
                                >
                                  <TrashIcon className="h-3.5 w-3.5" />
                                  Desvincular
                                </button>
                              </div>
                            </>
                          )}
                        </div>
                      );
                    })}
                  </div>
                )}
              </div>
            </div>

            {/* Card 4: Base de datos y catálogo */}
            <div className="flex flex-col rounded-xl border border-slate-200 bg-white shadow-xs">
              <div className="flex items-center gap-2 border-b border-slate-200 bg-slate-50 px-5 py-3">
                <CircleStackIcon className="h-4 w-4 text-slate-600" />
                <h2 className="text-xs font-semibold uppercase tracking-wide text-slate-700">
                  Base de datos y catálogo
                </h2>
              </div>

              {settings && (
                <div className="flex-1 space-y-4 p-5 text-xs">
                  <div className="grid grid-cols-2 gap-2 sm:grid-cols-4">
                    <div className="rounded-lg bg-slate-50 p-2.5 text-center">
                      <p className="text-[10px] text-slate-500">Productos</p>
                      <p className="text-base font-bold text-slate-900">
                        {settings.productsCount}
                      </p>
                    </div>
                    <div className="rounded-lg bg-slate-50 p-2.5 text-center">
                      <p className="text-[10px] text-slate-500">Lotes activos</p>
                      <p className="text-base font-bold text-slate-900">
                        {settings.activeBatchesCount}
                      </p>
                    </div>
                    <div className="rounded-lg bg-slate-50 p-2.5 text-center">
                      <p className="text-[10px] text-slate-500">Compras</p>
                      <p className="text-base font-bold text-slate-900">
                        {settings.purchasesCount}
                      </p>
                    </div>
                    <div className="rounded-lg bg-slate-50 p-2.5 text-center">
                      <p className="text-[10px] text-slate-500">Ventas</p>
                      <p className="text-base font-bold text-slate-900">
                        {settings.salesCount}
                      </p>
                    </div>
                  </div>

                  <div className="space-y-1.5 rounded-lg border border-slate-200 bg-slate-50/70 p-3">
                    <div className="flex flex-wrap items-center justify-between gap-2">
                      <span className="font-semibold text-slate-700">
                        stock.db
                      </span>
                      <span className="font-medium text-slate-600">
                        {formatFileSize(settings.dbSizeBytes)}
                      </span>
                    </div>
                    <p className="break-all font-mono text-[10px] text-slate-500">
                      {settings.dbPath}
                    </p>
                    <div className="pt-1">
                      <button
                        type="button"
                        onClick={() => void handleOpenLogs()}
                        className="inline-flex items-center gap-1.5 rounded-md border border-slate-300 bg-white px-2.5 py-1 text-[11px] font-medium text-slate-700 hover:bg-slate-100"
                      >
                        <DocumentTextIcon className="h-3.5 w-3.5" />
                        Abrir carpeta de logs
                      </button>
                    </div>
                    <div className="border-t border-slate-200 pt-1.5 text-[11px]">
                      <span className="text-slate-600">
                        Catálogo Open Food Facts:{" "}
                      </span>
                      {settings.catalogAvailable ? (
                        <strong className="text-emerald-700">
                          Disponible (
                          {settings.catalogProductsCount.toLocaleString("es-AR")}{" "}
                          productos)
                        </strong>
                      ) : (
                        <strong className="text-slate-500">No cargado</strong>
                      )}
                    </div>
                    <div className="space-y-1.5 border-t border-slate-200 pt-2 text-[11px]">
                      <div>
                        <span className="text-slate-600">
                          Imágenes del catálogo:{" "}
                        </span>
                        {settings.catalogImagesCount > 0 ? (
                          <strong className="text-emerald-700">
                            Disponibles (
                            {settings.catalogImagesCount.toLocaleString("es-AR")}{" "}
                            fotos)
                          </strong>
                        ) : (
                          <strong className="text-slate-500">No cargadas</strong>
                        )}
                      </div>
                      {settings.catalogImagesDir && (
                        <p className="truncate font-mono text-[10px] text-slate-500">
                          {settings.catalogImagesDir}
                        </p>
                      )}
                      <div className="flex flex-wrap gap-2 pt-1">
                        <button
                          type="button"
                          disabled={linkingCatalogImgs || copyingCatalogImgs}
                          onClick={() => void handleLinkCatalogImages()}
                          className="rounded-md border border-slate-300 bg-white px-2.5 py-1 text-[11px] font-semibold text-slate-700 hover:bg-slate-100 disabled:opacity-50"
                        >
                          {linkingCatalogImgs
                            ? "Vinculando..."
                            : "Vincular carpeta..."}
                        </button>
                        <button
                          type="button"
                          disabled={linkingCatalogImgs || copyingCatalogImgs}
                          onClick={() => void handleCopyCatalogImages()}
                          className="rounded-md bg-slate-900 px-2.5 py-1 text-[11px] font-semibold text-white hover:bg-slate-800 disabled:opacity-50"
                        >
                          {copyingCatalogImgs
                            ? "Copiando imágenes..."
                            : "Copiar a esta PC..."}
                        </button>
                      </div>
                    </div>
                  </div>
                </div>
              )}
            </div>
          </div>

          <AutoBackupCard
            onToast={(msg) => setToast(msg)}
            onError={(msg) => setError(msg)}
          />

          {/* Card 5: Actualizaciones */}
          <div className="overflow-hidden rounded-xl border border-slate-200 bg-white shadow-xs">
            <div className="flex flex-wrap items-center justify-between gap-2 border-b border-slate-200 bg-slate-50 px-5 py-3">
              <div className="flex items-center gap-2">
                <ArrowDownTrayIcon className="h-4 w-4 text-slate-700" />
                <h2 className="text-xs font-semibold uppercase tracking-wide text-slate-700">
                  Actualizaciones de MStocker
                </h2>
              </div>
              <button
                type="button"
                disabled={checkingUpdate || installingUpdate}
                onClick={() => void handleCheckUpdates()}
                className="inline-flex items-center gap-1.5 rounded-lg border border-slate-300 bg-white px-3 py-1.5 text-xs font-semibold text-slate-700 hover:bg-slate-100 disabled:opacity-50"
              >
                <ArrowPathIcon
                  className={`h-3.5 w-3.5 ${checkingUpdate ? "animate-spin" : ""}`}
                />
                {checkingUpdate ? "Buscando..." : "Buscar actualizaciones"}
              </button>
            </div>

            <div className="space-y-3 p-5 text-xs">
              <p className="text-slate-600">
                Versión instalada:{" "}
                <strong className="font-mono text-slate-900">
                  v{appVersion}
                </strong>
                . Las actualizaciones se verifican mediante firma digital desde
                GitHub Releases.
              </p>

              {updateStatusMsg && (
                <div className="flex items-center gap-2 rounded-lg border border-emerald-200 bg-emerald-50 px-3.5 py-2.5 font-medium text-emerald-900">
                  <CheckCircleIcon className="h-4 w-4 shrink-0 text-emerald-600" />
                  <span>{updateStatusMsg}</span>
                </div>
              )}

              {updateErrorMsg && (
                <div className="rounded-lg border border-amber-200 bg-amber-50 px-3.5 py-2.5 font-medium text-amber-950">
                  {updateErrorMsg}
                </div>
              )}

              {availableUpdate && (
                <div className="space-y-3 rounded-lg border border-sky-200 bg-sky-50 p-4">
                  <div className="flex flex-wrap items-center justify-between gap-2">
                    <div>
                      <p className="text-sm font-bold text-slate-900">
                        Nueva versión disponible: v{availableUpdate.version}
                      </p>
                      {availableUpdate.body && (
                        <p className="mt-1 whitespace-pre-line text-[11px] text-slate-700">
                          {availableUpdate.body}
                        </p>
                      )}
                    </div>
                    <button
                      type="button"
                      disabled={installingUpdate}
                      onClick={() => void handleInstallUpdate()}
                      className="inline-flex shrink-0 items-center gap-1.5 rounded-lg bg-slate-900 px-4 py-2 text-xs font-semibold text-white hover:bg-slate-800 disabled:opacity-50"
                    >
                      <ArrowDownTrayIcon className="h-4 w-4" />
                      {installingUpdate
                        ? "Instalando..."
                        : "Descargar e instalar"}
                    </button>
                  </div>

                  {installingUpdate && downloadPct !== null && (
                    <div className="space-y-1">
                      <div className="h-2 w-full overflow-hidden rounded-full bg-sky-200">
                        <div
                          className="h-full bg-sky-700 transition-all"
                          style={{ width: `${downloadPct}%` }}
                        />
                      </div>
                      <p className="text-right text-[11px] font-medium text-sky-900">
                        {downloadPct}%
                      </p>
                    </div>
                  )}
                </div>
              )}
            </div>
          </div>
          </>
        )}
      </div>

      <LinkScannerModal
        open={linkModalOpen}
        onClose={() => setLinkModalOpen(false)}
        onLinked={async () => {
          const list = await api.listScanners();
          setScanners(list);
          setToast("Scanner vinculado correctamente.");
        }}
      />

      <ConfirmDialog
        open={confirmUnlink !== null}
        variant="danger"
        confirmTone="danger"
        title="¿Desvincular este scanner?"
        description={
          confirmUnlink
            ? `El scanner "${confirmUnlink.name}" dejará de estar activo. Su historial de ventas y movimientos se conserva.`
            : ""
        }
        cancelLabel="Cancelar"
        confirmLabel="Desvincular"
        busy={confirmUnlink !== null && busyScannerId === confirmUnlink.id}
        onCancel={() => setConfirmUnlink(null)}
        onConfirm={() => void handleConfirmUnlink()}
      />
    </div>
  );
}
