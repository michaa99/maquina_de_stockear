import { useCallback, useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import {
  ArrowPathIcon,
  CheckCircleIcon,
  LinkIcon,
  QrCodeIcon,
  TrashIcon,
  XMarkIcon,
} from "@heroicons/react/24/outline";
import { api } from "../api/tauri";
import type { DetectedUsbDevice, PairingDetectedEvent } from "../types/domain";

interface LinkScannerModalProps {
  open: boolean;
  onClose: () => void;
  onLinked: () => Promise<void>;
}

export function LinkScannerModal({
  open,
  onClose,
  onLinked,
}: LinkScannerModalProps) {
  const [devices, setDevices] = useState<DetectedUsbDevice[]>([]);
  const [loading, setLoading] = useState(false);
  const [detected, setDetected] = useState<PairingDetectedEvent | null>(null);
  const [detectedName, setDetectedName] = useState("");
  const [customNames, setCustomNames] = useState<Record<string, string>>({});
  const [busyCode, setBusyCode] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const loadDevices = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const list = await api.listDetectedUsbScanners();
      setDevices(list);
    } catch (err) {
      setError(String(err));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    if (!open) return;

    setDetected(null);
    setDetectedName("");
    setError(null);

    void api.setScannerPairingMode(true);
    void loadDevices();

    const unlistenPromise = listen<PairingDetectedEvent>(
      "scanner-pairing-detected",
      (event) => {
        const payload = event.payload;
        setDetected(payload);
        const suggested =
          payload.vid && payload.pid
            ? `Scanner ${payload.vid}:${payload.pid}`
            : "Scanner USB";
        setDetectedName((prev) => prev || suggested);
        void loadDevices();
      },
    );

    const unlistenHotplug = listen("scanners-changed", () => {
      void loadDevices();
    });

    return () => {
      void api.setScannerPairingMode(false);
      void unlistenPromise.then((fn) => fn());
      void unlistenHotplug.then((fn) => fn());
    };
  }, [open, loadDevices]);

  if (!open) return null;

  const availableDevices = devices.filter((d) => !d.alreadyLinked);
  const linkedDevices = devices.filter((d) => d.alreadyLinked);

  function getDefaultName(dev: DetectedUsbDevice): string {
    if (dev.productName) return dev.productName;
    if (dev.likelyScanner) return "Scanner 1";
    return dev.displayLabel;
  }

  async function handleLinkDevice(deviceCode: string, name: string) {
    const cleanName = name.trim();
    if (!cleanName) {
      setError("Ingresá un nombre para identificar el scanner.");
      return;
    }

    setBusyCode(deviceCode);
    setError(null);
    try {
      await api.createScanner(cleanName, deviceCode);
      await onLinked();
      await loadDevices();
      if (detected?.deviceCode === deviceCode) {
        setDetected(null);
        setDetectedName("");
      }
      onClose();
    } catch (err) {
      setError(String(err));
    } finally {
      setBusyCode(null);
    }
  }

  async function handleUnlink(scannerId: string, deviceCode: string) {
    setBusyCode(deviceCode);
    setError(null);
    try {
      await api.unlinkScanner(scannerId);
      await onLinked();
      await loadDevices();
    } catch (err) {
      setError(String(err));
    } finally {
      setBusyCode(null);
    }
  }

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-slate-900/50 p-4">
      <div className="flex max-h-[90vh] w-full max-w-2xl flex-col rounded-xl bg-white shadow-xl">
        <div className="flex items-center justify-between border-b border-slate-200 px-5 py-4">
          <div>
            <h3 className="text-base font-semibold text-slate-900">
              Vincular scanner USB
            </h3>
            <p className="text-xs text-slate-500">
              Escaneá cualquier código con tu lector para detectarlo al
              instante, o elegilo directamente de los USB conectados.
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

        <div className="flex-1 space-y-4 overflow-y-auto px-5 py-4">
          {error && (
            <div className="rounded-lg border border-red-200 bg-red-50 px-3 py-2 text-xs font-medium text-red-700">
              {error}
            </div>
          )}

          <div
            className={`rounded-xl border p-4 ${
              detected
                ? "border-emerald-300 bg-emerald-50"
                : "border-slate-200 bg-slate-50"
            }`}
          >
            <div className="flex items-start gap-3">
              <div className="relative mt-0.5 shrink-0">
                <QrCodeIcon
                  className={`h-6 w-6 ${
                    detected ? "text-emerald-600" : "text-slate-500"
                  }`}
                />
                {!detected && (
                  <span className="absolute -top-0.5 -right-0.5 flex h-2.5 w-2.5">
                    <span className="absolute inline-flex h-full w-full animate-ping rounded-full bg-emerald-400 opacity-75" />
                    <span className="relative inline-flex h-2.5 w-2.5 rounded-full bg-emerald-500" />
                  </span>
                )}
              </div>
              <div className="min-w-0 flex-1">
                {detected ? (
                  <>
                    <p className="text-sm font-semibold text-emerald-900">
                      ¡Lector USB detectado al escanear!
                    </p>
                    <p className="mt-0.5 text-xs text-emerald-800">
                      Lectura:{" "}
                      <span className="font-mono font-semibold">
                        {detected.scannedSample}
                      </span>{" "}
                      · ID:{" "}
                      <span className="font-mono">{detected.deviceCode}</span>
                    </p>
                    <div className="mt-3 flex flex-wrap items-center gap-2">
                      <input
                        type="text"
                        value={detectedName}
                        onChange={(e) => setDetectedName(e.target.value)}
                        placeholder="Nombre (ej. Caja 1)"
                        className="min-w-[200px] flex-1 rounded-lg border border-emerald-300 bg-white px-3 py-1.5 text-xs text-slate-900 focus:border-emerald-500 focus:outline-none"
                      />
                      <button
                        type="button"
                        disabled={busyCode === detected.deviceCode}
                        onClick={() =>
                          handleLinkDevice(detected.deviceCode, detectedName)
                        }
                        className="inline-flex items-center gap-1.5 rounded-lg bg-emerald-600 px-3.5 py-1.5 text-xs font-semibold text-white hover:bg-emerald-700 disabled:opacity-50"
                      >
                        <CheckCircleIcon className="h-4 w-4" />
                        Vincular este scanner
                      </button>
                    </div>
                  </>
                ) : (
                  <>
                    <p className="text-sm font-medium text-slate-800">
                      Escaneá cualquier código de barras ahora...
                    </p>
                    <p className="mt-0.5 text-xs text-slate-500">
                      La forma más fácil de identificar cuál es tu scanner entre
                      los USB es apuntarlo a cualquier código: se va a
                      seleccionar solo acá arriba.
                    </p>
                  </>
                )}
              </div>
            </div>
          </div>

          <div className="space-y-2">
            <div className="flex items-center justify-between">
              <h4 className="text-xs font-semibold tracking-wide text-slate-500 uppercase">
                Dispositivos USB conectados ({availableDevices.length}{" "}
                disponibles)
              </h4>
              <button
                type="button"
                disabled={loading}
                onClick={() => void loadDevices()}
                className="inline-flex items-center gap-1 rounded-md border border-slate-200 px-2.5 py-1 text-xs font-medium text-slate-600 hover:bg-slate-100"
              >
                <ArrowPathIcon
                  className={`h-3.5 w-3.5 ${loading ? "animate-spin" : ""}`}
                />
                Refrescar USB
              </button>
            </div>

            {availableDevices.length === 0 ? (
              <p className="rounded-lg border border-dashed border-slate-200 py-5 text-center text-xs text-slate-400">
                No hay dispositivos USB sin vincular conectados en este momento.
              </p>
            ) : (
              <div className="divide-y divide-slate-200 rounded-lg border border-slate-200">
                {availableDevices.map((dev) => {
                  const nameVal =
                    customNames[dev.deviceCode] ?? getDefaultName(dev);

                  return (
                    <div
                      key={dev.deviceCode}
                      className={`flex flex-wrap items-center justify-between gap-2 p-3 ${
                        dev.likelyScanner ? "bg-emerald-50/40" : ""
                      }`}
                    >
                      <div className="min-w-0 flex-1">
                        <div className="flex flex-wrap items-center gap-2">
                          <p className="text-xs font-semibold text-slate-900">
                            {dev.displayLabel}
                          </p>
                          <span
                            className={`rounded-full px-2 py-0.5 text-[11px] font-medium ${
                              dev.likelyScanner
                                ? "bg-emerald-100 text-emerald-800"
                                : "bg-slate-100 text-slate-600"
                            }`}
                          >
                            {dev.deviceKindLabel}
                          </span>
                        </div>
                        {(dev.serialNumber || dev.vid || dev.pid) && (
                          <p className="mt-0.5 text-[11px] text-slate-500">
                            {dev.vid && dev.pid
                              ? `USB ${dev.vid}:${dev.pid}`
                              : "USB"}
                            {dev.serialNumber
                              ? ` · Serie: ${dev.serialNumber}`
                              : ""}
                          </p>
                        )}
                        <p className="truncate font-mono text-[10px] text-slate-400">
                          {dev.deviceCode}
                        </p>
                      </div>
                      <div className="flex items-center gap-2">
                        <input
                          type="text"
                          value={nameVal}
                          onChange={(e) =>
                            setCustomNames((prev) => ({
                              ...prev,
                              [dev.deviceCode]: e.target.value,
                            }))
                          }
                          placeholder="Nombre del scanner"
                          className="w-40 rounded-md border border-slate-300 bg-white px-2.5 py-1 text-xs text-slate-900 focus:border-slate-500 focus:outline-none"
                        />
                        <button
                          type="button"
                          disabled={busyCode === dev.deviceCode}
                          onClick={() =>
                            handleLinkDevice(dev.deviceCode, nameVal)
                          }
                          className={`inline-flex items-center gap-1 rounded-md px-2.5 py-1.5 text-xs font-medium text-white disabled:opacity-50 ${
                            dev.likelyScanner
                              ? "bg-emerald-600 hover:bg-emerald-700"
                              : "bg-slate-900 hover:bg-slate-800"
                          }`}
                        >
                          <LinkIcon className="h-3.5 w-3.5" />
                          Vincular
                        </button>
                      </div>
                    </div>
                  );
                })}
              </div>
            )}
          </div>

          {linkedDevices.length > 0 && (
            <div className="space-y-2">
              <h4 className="text-xs font-semibold tracking-wide text-slate-500 uppercase">
                Ya vinculados y conectados ({linkedDevices.length})
              </h4>
              <div className="divide-y divide-slate-200 rounded-lg border border-slate-200 bg-slate-50/70">
                {linkedDevices.map((dev) => (
                  <div
                    key={dev.deviceCode}
                    className="flex items-center justify-between gap-2 p-3 text-xs"
                  >
                    <div className="min-w-0">
                      <p className="font-semibold text-slate-900">
                        {dev.linkedScannerName}{" "}
                        <span className="ml-1 rounded-full bg-emerald-100 px-2 py-0.5 text-[11px] font-medium text-emerald-700">
                          Activo
                        </span>
                      </p>
                      <p className="text-[11px] text-slate-500">
                        {dev.displayLabel}
                      </p>
                      <p className="truncate font-mono text-[10px] text-slate-400">
                        {dev.deviceCode}
                      </p>
                    </div>
                    {dev.linkedScannerId && (
                      <button
                        type="button"
                        disabled={busyCode === dev.deviceCode}
                        onClick={() =>
                          handleUnlink(dev.linkedScannerId!, dev.deviceCode)
                        }
                        className="inline-flex items-center gap-1 rounded-md border border-red-200 bg-white px-2.5 py-1 font-medium text-red-700 hover:bg-red-50 disabled:opacity-50"
                      >
                        <TrashIcon className="h-3.5 w-3.5" />
                        Desvincular
                      </button>
                    )}
                  </div>
                ))}
              </div>
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
