import { useCallback, useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import {
  ArrowPathIcon,
  ArrowUturnLeftIcon,
  CheckCircleIcon,
  CloudArrowUpIcon,
  ExclamationTriangleIcon,
  FolderOpenIcon,
  LockClosedIcon,
  PauseIcon,
  PlayIcon,
  ServerStackIcon,
  ShieldCheckIcon,
  TrashIcon,
  XMarkIcon,
} from "@heroicons/react/24/outline";
import { ConfirmDialog } from "../../../shared/components/ConfirmDialog";
import { useAdmin } from "../../../shared/context/AdminContext";
import {
  formatUtcToLocalDateTime,
  isAdminRequiredError,
} from "../../inventory/utils/inventoryFormat";
import { formatBackendError } from "../../purchases/api/purchasesApi";
import {
  backupApi,
  type BackupConfigDto,
  type BackupFileEntryDto,
  type BackupInspectDto,
  type BackupTargetStatusDto,
} from "../api/settingsApi";
import { formatFileSize } from "../utils/settingsFormat";

interface AutoBackupCardProps {
  onToast: (msg: string) => void;
  onError: (msg: string) => void;
}

function extractError(err: unknown): string {
  if (typeof err === "string") return err;
  return formatBackendError(err);
}

function inferFolderLabel(path: string): string {
  const lower = path.toLowerCase();
  if (
    lower.includes("mi unidad") ||
    lower.includes("my drive") ||
    lower.includes("google drive")
  ) {
    return "Google Drive";
  }
  if (lower.includes("onedrive")) return "OneDrive";
  if (lower.includes("dropbox")) return "Dropbox";
  const parts = path.split(/[\\/]/).filter(Boolean);
  const last = parts[parts.length - 1] ?? "";
  if (
    parts.length >= 2 &&
    last.toLowerCase() === "maquinadestockear_backups"
  ) {
    return parts[parts.length - 2] || "Carpeta de respaldo";
  }
  return last || "Carpeta de respaldo";
}

export function AutoBackupCard({ onToast, onError }: AutoBackupCardProps) {
  const { status: adminStatus, openAdminModal, refreshStatus } = useAdmin();

  const [config, setConfig] = useState<BackupConfigDto | null>(null);
  const [loading, setLoading] = useState(true);
  const [autoEnabled, setAutoEnabled] = useState(true);
  const [intervalMin, setIntervalMin] = useState(10);
  const [keepCount, setKeepCount] = useState(20);
  const [syncImages, setSyncImages] = useState(true);

  const [savingPolicy, setSavingPolicy] = useState(false);
  const [runningBackup, setRunningBackup] = useState(false);
  const [pickingFolder, setPickingFolder] = useState(false);
  const [busyKey, setBusyKey] = useState<string | null>(null);

  const [confirmRemove, setConfirmRemove] =
    useState<BackupTargetStatusDto | null>(null);

  // Restore modal state
  const [restoreOpen, setRestoreOpen] = useState(false);
  const [restoreLoadingList, setRestoreLoadingList] = useState(false);
  const [restoreFiles, setRestoreFiles] = useState<BackupFileEntryDto[]>([]);
  const [restoreInspecting, setRestoreInspecting] = useState(false);
  const [restorePreview, setRestorePreview] = useState<BackupInspectDto | null>(
    null,
  );
  const [restoreImages, setRestoreImages] = useState(true);
  const [restoreError, setRestoreError] = useState<string | null>(null);
  const [restoring, setRestoring] = useState(false);

  const applyConfig = useCallback((next: BackupConfigDto) => {
    setConfig(next);
    setAutoEnabled(next.autoEnabled);
    setIntervalMin(next.intervalMin);
    setKeepCount(next.keepCount);
    setSyncImages(next.syncImages);
  }, []);

  const refreshConfig = useCallback(async () => {
    try {
      const next = await backupApi.getConfig();
      applyConfig(next);
    } catch (err) {
      onError(extractError(err));
    } finally {
      setLoading(false);
    }
  }, [applyConfig, onError]);

  useEffect(() => {
    void refreshConfig();
    const unlisten = listen("backup-status-changed", () => {
      void refreshConfig();
    });
    return () => {
      void unlisten.then((fn) => fn());
    };
  }, [refreshConfig]);

  async function savePolicyChange(patch: {
    autoEnabled?: boolean;
    intervalMin?: number;
    keepCount?: number;
    syncImages?: boolean;
  }) {
    const nextPolicy = {
      autoEnabled: patch.autoEnabled ?? autoEnabled,
      intervalMin: patch.intervalMin ?? intervalMin,
      keepCount: patch.keepCount ?? keepCount,
      syncImages: patch.syncImages ?? syncImages,
    };
    setSavingPolicy(true);
    try {
      const next = await backupApi.updatePolicy(nextPolicy);
      applyConfig(next);
      onToast("Preferencias de respaldo guardadas.");
    } catch (err) {
      onError(extractError(err));
    } finally {
      setSavingPolicy(false);
    }
  }

  async function handleRunNow(targetId?: string) {
    setRunningBackup(true);
    setBusyKey(targetId ?? "ALL");
    try {
      const res = await backupApi.runNow(targetId ?? null);
      applyConfig(res.config);
      const ok = res.outcomes.filter((o) => o.status === "OK");
      const errs = res.outcomes.filter((o) => o.status === "ERROR");
      const skipped = res.outcomes.filter((o) =>
        o.status.startsWith("SKIPPED"),
      );
      if (errs.length > 0) {
        onError(
          errs.map((e) => `${e.label}: ${e.error ?? "error"}`).join(" · "),
        );
      }
      if (ok.length > 0) {
        const imgs = ok.reduce((sum, o) => sum + o.imagesCopied, 0);
        const imgNote = imgs > 0 ? ` (+${imgs} fotos nuevas)` : "";
        onToast(
          `Copia guardada en ${ok.length} ${ok.length === 1 ? "lugar" : "lugares"}${imgNote}.`,
        );
      } else if (errs.length === 0) {
        onToast(
          skipped.length > 0
            ? "No había ningún lugar conectado para guardar la copia."
            : "Todavía no elegiste dónde guardar las copias.",
        );
      }
    } catch (err) {
      onError(extractError(err));
    } finally {
      setRunningBackup(false);
      setBusyKey(null);
    }
  }

  async function handleRegisterUsb(driveLetter: string, label: string) {
    setBusyKey(`usb-${driveLetter}`);
    try {
      const next = await backupApi.registerUsb({ driveLetter, label });
      applyConfig(next);
      onToast(`Pendrive ${label} agregado. Guardando primera copia...`);
      const created = next.targets.find(
        (t) => t.kind === "USB" && t.lastDriveLetter === driveLetter,
      );
      if (created) {
        await handleRunNow(created.id);
      }
    } catch (err) {
      onError(extractError(err));
    } finally {
      setBusyKey(null);
    }
  }

  async function handleAddFolder(path: string, label?: string) {
    const cleanPath = path.trim();
    if (!cleanPath) return;
    setBusyKey(`folder-${cleanPath}`);
    try {
      const next = await backupApi.addFolder({
        path: cleanPath,
        label: label?.trim() || inferFolderLabel(cleanPath),
      });
      applyConfig(next);
      onToast("Carpeta agregada. Guardando primera copia...");
      const created = next.targets.find(
        (t) =>
          t.kind === "FOLDER" &&
          t.folderPath?.toLowerCase() === cleanPath.toLowerCase(),
      );
      if (created) {
        await handleRunNow(created.id);
      }
    } catch (err) {
      onError(extractError(err));
    } finally {
      setBusyKey(null);
    }
  }

  async function handlePickFolder() {
    setPickingFolder(true);
    try {
      const picked = await backupApi.pickFolder();
      if (!picked) return;
      await handleAddFolder(picked, inferFolderLabel(picked));
    } catch (err) {
      onError(extractError(err));
    } finally {
      setPickingFolder(false);
    }
  }

  async function handleToggle(target: BackupTargetStatusDto) {
    setBusyKey(`toggle-${target.id}`);
    try {
      const next = await backupApi.toggleTarget(target.id, !target.enabled);
      applyConfig(next);
      onToast(
        target.enabled
          ? `Se pausaron las copias en "${target.label}".`
          : `Se reactivaron las copias en "${target.label}".`,
      );
    } catch (err) {
      onError(extractError(err));
    } finally {
      setBusyKey(null);
    }
  }

  async function handleConfirmRemove() {
    if (!confirmRemove) return;
    const target = confirmRemove;
    setBusyKey(`remove-${target.id}`);
    try {
      const next = await backupApi.removeTarget(target.id);
      applyConfig(next);
      setConfirmRemove(null);
      onToast(
        `Se quitó "${target.label}". Las copias ya guardadas siguen intactas.`,
      );
    } catch (err) {
      onError(extractError(err));
      setConfirmRemove(null);
    } finally {
      setBusyKey(null);
    }
  }

  async function handleOpenTarget(targetId: string) {
    try {
      await backupApi.openTargetFolder(targetId);
    } catch (err) {
      onError(extractError(err));
    }
  }

  async function openRestoreModal() {
    setRestoreOpen(true);
    setRestorePreview(null);
    setRestoreError(null);
    setRestoreImages(true);
    setRestoreLoadingList(true);
    try {
      const files = await backupApi.listFiles();
      setRestoreFiles(files);
    } catch (err) {
      setRestoreError(extractError(err));
      setRestoreFiles([]);
    } finally {
      setRestoreLoadingList(false);
    }
  }

  async function handleInspectBackup(filePath: string) {
    setRestoreError(null);
    setRestoreInspecting(true);
    try {
      const info = await backupApi.inspectFile(filePath);
      setRestorePreview(info);
      setRestoreImages(info.hasImagesFolder && info.imagesCount > 0);
    } catch (err) {
      setRestoreError(extractError(err));
    } finally {
      setRestoreInspecting(false);
    }
  }

  async function handlePickRestoreFile() {
    setRestoreError(null);
    try {
      const picked = await backupApi.pickFile();
      if (!picked) return;
      await handleInspectBackup(picked);
    } catch (err) {
      setRestoreError(extractError(err));
    }
  }

  async function handleConfirmRestore() {
    if (!restorePreview) return;
    setRestoreError(null);

    if (adminStatus.configured && !adminStatus.unlocked) {
      openAdminModal("auto");
      return;
    }

    setRestoring(true);
    try {
      const res = await backupApi.restoreFromFile(
        restorePreview.fullPath,
        restoreImages &&
          restorePreview.hasImagesFolder &&
          restorePreview.imagesCount > 0,
      );
      setRestoreOpen(false);
      const imgMsg =
        res.imagesRestored > 0 ? ` (+${res.imagesRestored} fotos)` : "";
      onToast(
        `Copia restaurada: ${res.productsCount} productos, ${res.salesCount} ventas${imgMsg}. Recargando...`,
      );
      window.setTimeout(() => {
        window.location.reload();
      }, 1200);
    } catch (err) {
      if (isAdminRequiredError(err)) {
        await refreshStatus();
        openAdminModal("auto");
      } else {
        setRestoreError(extractError(err));
      }
    } finally {
      setRestoring(false);
    }
  }

  const activeConnected = (config?.targets ?? []).filter(
    (t) => t.enabled && t.connected,
  );
  const hasConnectedUsb = activeConnected.some((t) => t.kind === "USB");
  const hasConnectedFolder = activeConnected.some((t) => t.kind === "FOLDER");
  const hasGoogleDriveSuggested = (config?.suggestedCloudFolders ?? []).some(
    (c) => c.label === "Google Drive",
  );

  return (
    <div className="overflow-hidden rounded-xl border border-slate-200 bg-white shadow-xs">
      <div className="flex flex-wrap items-center justify-between gap-2 border-b border-slate-200 bg-slate-50 px-5 py-3">
        <div className="flex items-center gap-2">
          <ShieldCheckIcon className="h-4 w-4 text-slate-700" />
          <h2 className="text-xs font-semibold uppercase tracking-wide text-slate-700">
            Copias de seguridad automáticas
          </h2>
        </div>
        <div className="flex flex-wrap items-center gap-2">
          <button
            type="button"
            disabled={loading || runningBackup}
            onClick={() => void openRestoreModal()}
            className="inline-flex items-center gap-1 rounded-lg border border-slate-300 bg-white px-2.5 py-1.5 text-xs font-medium text-slate-700 hover:bg-slate-100 disabled:opacity-50"
          >
            <ArrowUturnLeftIcon className="h-3.5 w-3.5" />
            Restaurar copia...
          </button>
          <button
            type="button"
            disabled={loading}
            onClick={() => void refreshConfig()}
            className="inline-flex items-center gap-1 rounded-lg border border-slate-300 bg-white px-2.5 py-1.5 text-xs font-medium text-slate-700 hover:bg-slate-100 disabled:opacity-50"
          >
            <ArrowPathIcon className="h-3.5 w-3.5" />
            Actualizar
          </button>
          <button
            type="button"
            disabled={runningBackup || loading}
            onClick={() => void handleRunNow()}
            className="inline-flex items-center gap-1.5 rounded-lg bg-slate-900 px-3 py-1.5 text-xs font-semibold text-white hover:bg-slate-800 disabled:opacity-50"
          >
            <ArrowPathIcon
              className={`h-3.5 w-3.5 ${runningBackup ? "animate-spin" : ""}`}
            />
            {runningBackup ? "Guardando..." : "Copiar ahora"}
          </button>
        </div>
      </div>

      <div className="space-y-5 p-5 text-xs">
        {/* Friendly Protection Status Banner */}
        {config && (
          <div
            className={`flex flex-wrap items-center justify-between gap-2 rounded-lg border px-4 py-3 ${
              hasConnectedUsb && hasConnectedFolder
                ? "border-emerald-200 bg-emerald-50 text-emerald-950"
                : activeConnected.length > 0
                  ? "border-sky-200 bg-sky-50 text-sky-950"
                  : "border-amber-200 bg-amber-50 text-amber-950"
            }`}
          >
            <div className="flex items-center gap-2.5">
              {hasConnectedUsb && hasConnectedFolder ? (
                <CheckCircleIcon className="h-5 w-5 shrink-0 text-emerald-600" />
              ) : activeConnected.length > 0 ? (
                <ShieldCheckIcon className="h-5 w-5 shrink-0 text-sky-600" />
              ) : (
                <ExclamationTriangleIcon className="h-5 w-5 shrink-0 text-amber-600" />
              )}
              <div>
                <p className="font-semibold">
                  {hasConnectedUsb && hasConnectedFolder
                    ? "Protección completa"
                    : activeConnected.length > 0
                      ? "Protección básica (1 copia activa)"
                      : "Sin copias de seguridad activas"}
                </p>
                <p className="text-[11px] opacity-90">
                  {hasConnectedUsb && hasConnectedFolder
                    ? "Tus datos se guardan automáticamente en pendrive y en la nube/carpeta."
                    : activeConnected.length > 0
                      ? "Para estar más seguro, sumá también Google Drive o un pendrive."
                      : "Conectá un pendrive o elegí Google Drive abajo para cuidar tu negocio."}
                </p>
              </div>
            </div>
          </div>
        )}

        {/* Active destinations */}
        {config && config.targets.length > 0 && (
          <div className="space-y-2">
            <p className="text-[11px] font-semibold uppercase tracking-wide text-slate-600">
              Dónde se están guardando tus copias ({config.targets.length})
            </p>
            <div className="divide-y divide-slate-100 rounded-lg border border-slate-200">
              {config.targets.map((t) => {
                const isUsb = t.kind === "USB";
                return (
                  <div
                    key={t.id}
                    className="flex flex-wrap items-center justify-between gap-3 px-4 py-3"
                  >
                    <div className="min-w-0 flex-1 space-y-0.5">
                      <div className="flex flex-wrap items-center gap-2">
                        {isUsb ? (
                          <ServerStackIcon className="h-4 w-4 text-slate-600" />
                        ) : (
                          <CloudArrowUpIcon className="h-4 w-4 text-sky-600" />
                        )}
                        <span className="text-sm font-semibold text-slate-900">
                          {t.label}
                        </span>
                        <span className="rounded bg-slate-100 px-1.5 py-0.5 text-[10px] font-semibold text-slate-600">
                          {isUsb ? "Pendrive" : "Nube / Carpeta"}
                        </span>
                        {!t.enabled ? (
                          <span className="rounded-full bg-amber-100 px-2 py-0.5 text-[10px] font-semibold text-amber-900">
                            Pausado
                          </span>
                        ) : t.lastError ? (
                          <span className="rounded-full bg-red-100 px-2 py-0.5 text-[10px] font-semibold text-red-700">
                            Con error
                          </span>
                        ) : t.connected ? (
                          <span className="rounded-full bg-emerald-100 px-2 py-0.5 text-[10px] font-semibold text-emerald-800">
                            Listo
                            {t.lastDriveLetter && isUsb
                              ? ` (${t.lastDriveLetter})`
                              : ""}
                          </span>
                        ) : (
                          <span className="rounded-full bg-slate-200 px-2 py-0.5 text-[10px] font-semibold text-slate-600">
                            Desconectado
                          </span>
                        )}
                      </div>
                      <p className="text-[11px] text-slate-600">
                        {t.lastBackupAt ? (
                          <>
                            Última copia:{" "}
                            <strong className="text-slate-800">
                              {formatUtcToLocalDateTime(t.lastBackupAt)}
                            </strong>
                          </>
                        ) : (
                          "Todavía no se guardó la primera copia"
                        )}
                        {t.connected && (
                          <span>
                            {" "}
                            · {t.backupCount}{" "}
                            {t.backupCount === 1 ? "copia" : "copias"}
                          </span>
                        )}
                        {t.freeBytes !== null && (
                          <span>
                            {" "}
                            · {formatFileSize(t.freeBytes)} libres
                          </span>
                        )}
                      </p>
                      {(t.resolvedPath ?? t.folderPath) && (
                        <p className="truncate text-[10px] text-slate-400">
                          {t.resolvedPath ?? t.folderPath}
                        </p>
                      )}
                      {t.lastError && (
                        <p className="text-[11px] font-medium text-red-600">
                          {t.lastError}
                        </p>
                      )}
                    </div>

                    <div className="flex flex-wrap items-center gap-1.5">
                      <button
                        type="button"
                        disabled={runningBackup || !t.connected || !t.enabled}
                        onClick={() => void handleRunNow(t.id)}
                        className="rounded-md border border-slate-200 bg-white px-2.5 py-1 text-[11px] font-semibold text-slate-700 hover:bg-slate-100 disabled:opacity-40"
                      >
                        {busyKey === t.id ? "Copiando..." : "Copiar ahora"}
                      </button>
                      <button
                        type="button"
                        disabled={!t.connected}
                        onClick={() => void handleOpenTarget(t.id)}
                        className="inline-flex items-center gap-1 rounded-md border border-slate-200 bg-white px-2.5 py-1 text-[11px] font-medium text-slate-700 hover:bg-slate-100 disabled:opacity-40"
                      >
                        <FolderOpenIcon className="h-3.5 w-3.5" />
                        Ver archivos
                      </button>
                      <button
                        type="button"
                        disabled={busyKey === `toggle-${t.id}`}
                        onClick={() => void handleToggle(t)}
                        className="inline-flex items-center gap-1 rounded-md border border-slate-200 bg-white px-2.5 py-1 text-[11px] font-medium text-slate-700 hover:bg-slate-100"
                      >
                        {t.enabled ? (
                          <>
                            <PauseIcon className="h-3.5 w-3.5" />
                            Pausar
                          </>
                        ) : (
                          <>
                            <PlayIcon className="h-3.5 w-3.5" />
                            Activar
                          </>
                        )}
                      </button>
                      <button
                        type="button"
                        onClick={() => setConfirmRemove(t)}
                        className="inline-flex items-center gap-1 rounded-md border border-red-200 bg-white px-2.5 py-1 text-[11px] font-medium text-red-700 hover:bg-red-50"
                      >
                        <TrashIcon className="h-3.5 w-3.5" />
                        Quitar
                      </button>
                    </div>
                  </div>
                );
              })}
            </div>
          </div>
        )}

        {/* Easy 1-click setup */}
        <div className="grid grid-cols-1 gap-4 lg:grid-cols-2">
          {/* 1. USB Pendrive */}
          <div className="space-y-3 rounded-lg border border-slate-200 bg-slate-50/50 p-4">
            <div className="flex items-center gap-2">
              <ServerStackIcon className="h-4 w-4 text-slate-700" />
              <p className="text-sm font-semibold text-slate-900">
                1. Guardar en un pendrive (USB)
              </p>
            </div>
            {(config?.detectedDrives ?? []).length === 0 ? (
              <p className="rounded-lg border border-dashed border-slate-300 bg-white px-3 py-4 text-center text-xs text-slate-500">
                Enchufá un pendrive en la PC y tocá <strong>Actualizar</strong>.
              </p>
            ) : (
              <div className="space-y-2">
                {config!.detectedDrives.map((d) => (
                  <div
                    key={d.driveLetter}
                    className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-slate-200 bg-white px-3 py-2.5"
                  >
                    <div className="min-w-0">
                      <p className="font-semibold text-slate-900">
                        {d.volumeLabel} ({d.driveLetter})
                      </p>
                      <p className="text-[11px] text-slate-500">
                        {formatFileSize(d.freeBytes)} libres
                      </p>
                    </div>
                    {d.alreadyRegisteredTargetId ? (
                      <span className="inline-flex items-center gap-1 rounded-full bg-emerald-100 px-2.5 py-1 text-[11px] font-semibold text-emerald-800">
                        <CheckCircleIcon className="h-3.5 w-3.5" />
                        En uso
                      </span>
                    ) : (
                      <button
                        type="button"
                        disabled={busyKey === `usb-${d.driveLetter}`}
                        onClick={() =>
                          void handleRegisterUsb(
                            d.driveLetter,
                            `${d.volumeLabel} (${d.driveLetter})`,
                          )
                        }
                        className="rounded-lg bg-slate-900 px-3 py-1.5 text-xs font-semibold text-white hover:bg-slate-800 disabled:opacity-50"
                      >
                        Usar este pendrive
                      </button>
                    )}
                  </div>
                ))}
              </div>
            )}
            <p className="text-[11px] text-slate-500">
              Podés agregar más de un pendrive (por ejemplo uno fijo en la PC y
              otro para llevar a tu casa).
            </p>
          </div>

          {/* 2. Google Drive / Cloud folder */}
          <div className="space-y-3 rounded-lg border border-slate-200 bg-slate-50/50 p-4">
            <div className="flex items-center gap-2">
              <CloudArrowUpIcon className="h-4 w-4 text-sky-700" />
              <p className="text-sm font-semibold text-slate-900">
                2. Guardar en Google Drive
              </p>
            </div>

            {(config?.suggestedCloudFolders ?? []).length > 0 && (
              <div className="space-y-2">
                {config!.suggestedCloudFolders.map((cf) => (
                  <div
                    key={cf.path}
                    className={`flex flex-wrap items-center justify-between gap-2 rounded-lg border bg-white px-3 py-2.5 ${
                      cf.label === "Google Drive"
                        ? "border-sky-300"
                        : "border-slate-200"
                    }`}
                  >
                    <div className="min-w-0">
                      <p className="font-semibold text-slate-900">{cf.label}</p>
                      <p className="text-[10px] text-slate-500">
                        Sube automáticamente cuando hay internet.
                      </p>
                    </div>
                    {cf.alreadyRegistered ? (
                      <span className="inline-flex items-center gap-1 rounded-full bg-emerald-100 px-2.5 py-1 text-[11px] font-semibold text-emerald-800">
                        <CheckCircleIcon className="h-3.5 w-3.5" />
                        En uso
                      </span>
                    ) : (
                      <button
                        type="button"
                        disabled={busyKey === `folder-${cf.path}`}
                        onClick={() => void handleAddFolder(cf.path, cf.label)}
                        className={`shrink-0 rounded-lg px-3 py-1.5 text-xs font-semibold text-white disabled:opacity-50 ${
                          cf.label === "Google Drive"
                            ? "bg-sky-700 hover:bg-sky-800"
                            : "bg-slate-900 hover:bg-slate-800"
                        }`}
                      >
                        Usar {cf.label}
                      </button>
                    )}
                  </div>
                ))}
              </div>
            )}

            {!hasGoogleDriveSuggested && (
              <p className="rounded-lg border border-dashed border-sky-200 bg-white px-3 py-2.5 text-[11px] text-slate-600">
                Para usar <strong>Google Drive</strong>, instalá{" "}
                <em>Google Drive para PC</em>, iniciá sesión con tu Gmail y tocá{" "}
                <strong>Actualizar</strong>.
              </p>
            )}

            <button
              type="button"
              disabled={pickingFolder}
              onClick={() => void handlePickFolder()}
              className="inline-flex w-full items-center justify-center gap-1.5 rounded-lg border border-slate-300 bg-white px-3 py-2 text-xs font-semibold text-slate-700 hover:bg-slate-100 disabled:opacity-50"
            >
              <FolderOpenIcon className="h-4 w-4" />
              {pickingFolder
                ? "Abriendo selector..."
                : "Elegir otra carpeta..."}
            </button>
          </div>
        </div>

        {/* Auto-saving policy row */}
        <div className="flex flex-wrap items-center gap-x-5 gap-y-2 border-t border-slate-200 pt-4">
          <label className="inline-flex cursor-pointer items-center gap-2 font-semibold text-slate-800">
            <input
              type="checkbox"
              disabled={savingPolicy}
              checked={autoEnabled}
              onChange={(e) => {
                const v = e.target.checked;
                setAutoEnabled(v);
                void savePolicyChange({ autoEnabled: v });
              }}
              className="h-4 w-4 rounded border-slate-300 text-slate-900"
            />
            <span>Hacer copias automáticamente</span>
          </label>

          <div className="flex items-center gap-1.5">
            <span className="text-slate-600">Frecuencia:</span>
            <select
              disabled={savingPolicy}
              value={intervalMin}
              onChange={(e) => {
                const v = Number.parseInt(e.target.value, 10) || 10;
                setIntervalMin(v);
                void savePolicyChange({ intervalMin: v });
              }}
              className="rounded-md border border-slate-300 bg-white px-2 py-1 text-xs font-medium text-slate-800 disabled:opacity-50"
            >
              <option value={5}>Cada 5 min</option>
              <option value={10}>Cada 10 min</option>
              <option value={15}>Cada 15 min</option>
              <option value={30}>Cada 30 min</option>
              <option value={60}>Cada 1 hora</option>
            </select>
          </div>

          <div className="flex items-center gap-1.5">
            <span className="text-slate-600">Historial:</span>
            <select
              disabled={savingPolicy}
              value={keepCount}
              onChange={(e) => {
                const v = Number.parseInt(e.target.value, 10) || 20;
                setKeepCount(v);
                void savePolicyChange({ keepCount: v });
              }}
              className="rounded-md border border-slate-300 bg-white px-2 py-1 text-xs font-medium text-slate-800 disabled:opacity-50"
            >
              <option value={10}>Últimas 10 copias</option>
              <option value={20}>Últimas 20 copias</option>
              <option value={30}>Últimas 30 copias</option>
              <option value={50}>Últimas 50 copias</option>
            </select>
          </div>

          <label className="inline-flex cursor-pointer items-center gap-1.5 text-slate-700">
            <input
              type="checkbox"
              disabled={savingPolicy}
              checked={syncImages}
              onChange={(e) => {
                const v = e.target.checked;
                setSyncImages(v);
                void savePolicyChange({ syncImages: v });
              }}
              className="h-4 w-4 rounded border-slate-300 text-slate-900"
            />
            <span>Guardar también fotos de productos</span>
          </label>
        </div>
      </div>

      <ConfirmDialog
        open={confirmRemove !== null}
        variant="warning"
        confirmTone="danger"
        title="¿Dejar de guardar copias aquí?"
        description={
          confirmRemove
            ? `Se quitará "${confirmRemove.label}" de la lista. Las copias ya guardadas en ese lugar NO se borran.`
            : ""
        }
        cancelLabel="Cancelar"
        confirmLabel="Quitar"
        busy={confirmRemove !== null && busyKey === `remove-${confirmRemove.id}`}
        onCancel={() => setConfirmRemove(null)}
        onConfirm={() => void handleConfirmRemove()}
      />

      {restoreOpen && (
        <div
          className="fixed inset-0 z-50 flex items-center justify-center bg-slate-900/50 p-4 backdrop-blur-[1px]"
          role="dialog"
          aria-modal="true"
          aria-labelledby="restore-backup-title"
        >
          <div className="flex max-h-[85vh] w-full max-w-2xl flex-col overflow-hidden rounded-xl border border-slate-200 bg-white shadow-xl">
            <div className="flex items-center justify-between border-b border-slate-200 bg-slate-50 px-5 py-3.5">
              <div className="flex items-center gap-2">
                <ArrowUturnLeftIcon className="h-4 w-4 text-slate-700" />
                <h3
                  id="restore-backup-title"
                  className="text-sm font-bold text-slate-900"
                >
                  Restaurar una copia de seguridad
                </h3>
              </div>
              <button
                type="button"
                disabled={restoring}
                onClick={() => setRestoreOpen(false)}
                aria-label="Cerrar"
                className="rounded-md p-1 text-slate-500 hover:bg-slate-200/70 hover:text-slate-800 disabled:opacity-40"
              >
                <XMarkIcon className="h-4 w-4" />
              </button>
            </div>

            <div className="min-h-0 flex-1 space-y-4 overflow-y-auto p-5 text-xs">
              {restoreError && (
                <div className="rounded-lg border border-red-200 bg-red-50 px-3.5 py-2.5 font-medium text-red-700">
                  {restoreError}
                </div>
              )}

              {!restorePreview ? (
                <>
                  <div className="flex flex-wrap items-center justify-between gap-2">
                    <p className="text-slate-600">
                      Elegí una copia disponible en tus destinos conectados o
                      seleccioná un archivo <code>.db</code> desde la PC.
                    </p>
                    <button
                      type="button"
                      disabled={restoreInspecting}
                      onClick={() => void handlePickRestoreFile()}
                      className="inline-flex shrink-0 items-center gap-1.5 rounded-lg border border-slate-300 bg-white px-3 py-1.5 font-semibold text-slate-800 hover:bg-slate-100 disabled:opacity-50"
                    >
                      <FolderOpenIcon className="h-4 w-4" />
                      Elegir archivo .db desde la PC...
                    </button>
                  </div>

                  {restoreInspecting ? (
                    <div className="rounded-lg border border-slate-200 bg-slate-50 px-4 py-8 text-center text-slate-600">
                      Verificando integridad de la copia...
                    </div>
                  ) : restoreLoadingList ? (
                    <div className="rounded-lg border border-slate-200 bg-slate-50 px-4 py-8 text-center text-slate-500">
                      Buscando copias disponibles...
                    </div>
                  ) : restoreFiles.length === 0 ? (
                    <div className="rounded-lg border border-dashed border-slate-300 px-4 py-8 text-center text-slate-500">
                      No se encontraron copias automáticas en los destinos
                      conectados. Podés elegir un archivo <code>.db</code>{" "}
                      manualmente con el botón de arriba.
                    </div>
                  ) : (
                    <div className="divide-y divide-slate-100 rounded-lg border border-slate-200">
                      {restoreFiles.map((f) => (
                        <div
                          key={f.fullPath}
                          className="flex flex-wrap items-center justify-between gap-3 px-4 py-2.5 hover:bg-slate-50"
                        >
                          <div className="min-w-0 flex-1">
                            <p className="truncate font-semibold text-slate-900">
                              {f.fileName}
                            </p>
                            <p className="text-[11px] text-slate-500">
                              {f.targetLabel} ·{" "}
                              {formatUtcToLocalDateTime(f.modifiedAt)} ·{" "}
                              {formatFileSize(f.sizeBytes)}
                            </p>
                          </div>
                          <button
                            type="button"
                            disabled={restoreInspecting}
                            onClick={() => void handleInspectBackup(f.fullPath)}
                            className="shrink-0 rounded-md bg-slate-900 px-3 py-1.5 text-[11px] font-semibold text-white hover:bg-slate-800 disabled:opacity-50"
                          >
                            Seleccionar
                          </button>
                        </div>
                      ))}
                    </div>
                  )}
                </>
              ) : (
                <div className="space-y-4">
                  <div className="rounded-lg border border-slate-200 bg-slate-50 p-4">
                    <div className="flex flex-wrap items-center justify-between gap-2">
                      <div>
                        <p className="text-sm font-bold text-slate-900">
                          {restorePreview.fileName}
                        </p>
                        <p className="text-[11px] text-slate-500">
                          {formatFileSize(restorePreview.sizeBytes)} · Esquema v
                          {restorePreview.schemaVersion} · Integridad verificada
                        </p>
                      </div>
                      <button
                        type="button"
                        disabled={restoring}
                        onClick={() => {
                          setRestorePreview(null);
                          setRestoreError(null);
                        }}
                        className="rounded-md border border-slate-300 bg-white px-2.5 py-1 text-[11px] font-medium text-slate-700 hover:bg-slate-100 disabled:opacity-40"
                      >
                        Cambiar archivo
                      </button>
                    </div>

                    <div className="mt-3 grid grid-cols-2 gap-2 sm:grid-cols-4">
                      <div className="rounded-lg border border-slate-200 bg-white p-2.5 text-center">
                        <p className="text-[10px] text-slate-500">Productos</p>
                        <p className="text-base font-bold text-slate-900">
                          {restorePreview.productsCount}
                        </p>
                      </div>
                      <div className="rounded-lg border border-slate-200 bg-white p-2.5 text-center">
                        <p className="text-[10px] text-slate-500">
                          Lotes activos
                        </p>
                        <p className="text-base font-bold text-slate-900">
                          {restorePreview.activeBatchesCount}
                        </p>
                      </div>
                      <div className="rounded-lg border border-slate-200 bg-white p-2.5 text-center">
                        <p className="text-[10px] text-slate-500">Compras</p>
                        <p className="text-base font-bold text-slate-900">
                          {restorePreview.purchasesCount}
                        </p>
                      </div>
                      <div className="rounded-lg border border-slate-200 bg-white p-2.5 text-center">
                        <p className="text-[10px] text-slate-500">Ventas</p>
                        <p className="text-base font-bold text-slate-900">
                          {restorePreview.salesCount}
                        </p>
                      </div>
                    </div>
                  </div>

                  {restorePreview.hasImagesFolder &&
                    restorePreview.imagesCount > 0 && (
                      <label className="flex cursor-pointer items-center gap-2 rounded-lg border border-slate-200 bg-white px-3.5 py-2.5 font-medium text-slate-800">
                        <input
                          type="checkbox"
                          disabled={restoring}
                          checked={restoreImages}
                          onChange={(e) => setRestoreImages(e.target.checked)}
                          className="h-4 w-4 rounded border-slate-300 text-slate-900"
                        />
                        <span>
                          Restaurar también fotos de productos (
                          {restorePreview.imagesCount}{" "}
                          {restorePreview.imagesCount === 1 ? "foto" : "fotos"})
                        </span>
                      </label>
                    )}

                  <div className="flex items-start gap-2.5 rounded-lg border border-amber-200 bg-amber-50 px-3.5 py-3 text-amber-950">
                    <ExclamationTriangleIcon className="mt-0.5 h-4 w-4 shrink-0 text-amber-600" />
                    <div className="space-y-1 text-[11px]">
                      <p className="font-semibold">
                        Se reemplazará la base de datos actual.
                      </p>
                      <p>
                        Antes de restaurar, la aplicación guardará una copia de
                        resguardo automática de los datos actuales en{" "}
                        <code>backups/pre_restore_*.db</code>.
                      </p>
                    </div>
                  </div>
                </div>
              )}
            </div>

            <div className="flex items-center justify-end gap-2 border-t border-slate-200 bg-slate-50 px-5 py-3">
              <button
                type="button"
                disabled={restoring}
                onClick={() => setRestoreOpen(false)}
                className="rounded-lg border border-slate-300 bg-white px-3.5 py-2 text-xs font-medium text-slate-700 hover:bg-slate-100 disabled:opacity-50"
              >
                Cancelar
              </button>
              {restorePreview && (
                <button
                  type="button"
                  disabled={restoring}
                  onClick={() => void handleConfirmRestore()}
                  className="inline-flex items-center gap-1.5 rounded-lg bg-red-600 px-4 py-2 text-xs font-semibold text-white hover:bg-red-700 disabled:opacity-50"
                >
                  {adminStatus.configured && !adminStatus.unlocked && (
                    <LockClosedIcon className="h-3.5 w-3.5" />
                  )}
                  {restoring ? "Restaurando..." : "Restaurar ahora"}
                </button>
              )}
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
