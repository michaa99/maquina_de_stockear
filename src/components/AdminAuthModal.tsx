import { useEffect, useRef, useState } from "react";
import {
  ClipboardDocumentCheckIcon,
  ClipboardDocumentIcon,
  ExclamationTriangleIcon,
  KeyIcon,
  LockClosedIcon,
  LockOpenIcon,
  XMarkIcon,
} from "@heroicons/react/24/outline";
import { formatBackendError } from "../features/purchases/api/purchasesApi";
import { useAdmin } from "../shared/context/AdminContext";

export function AdminAuthModal() {
  const {
    status,
    modalOpen,
    modalMode,
    openAdminModal,
    closeAdminModal,
    setPassword,
    regenerateRecoveryCode,
    resetPasswordWithRecovery,
    changePassword,
    unlock,
    lock,
  } = useAdmin();

  const [pwd, setPwd] = useState("");
  const [confirmPwd, setConfirmPwd] = useState("");
  const [newPwd, setNewPwd] = useState("");
  const [recoveryInput, setRecoveryInput] = useState("");
  const [generatedRecoveryCode, setGeneratedRecoveryCode] = useState<
    string | null
  >(null);
  const [recoveryAck, setRecoveryAck] = useState(false);
  const [copiedCode, setCopiedCode] = useState(false);
  const [submitting, setSubmitting] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [successMsg, setSuccessMsg] = useState<string | null>(null);
  const firstInputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (!modalOpen) return;
    setPwd("");
    setConfirmPwd("");
    setNewPwd("");
    setRecoveryInput("");
    setError(null);
    setSuccessMsg(null);
    setCopiedCode(false);
    if (!generatedRecoveryCode) {
      setRecoveryAck(false);
    }
    const timer = window.setTimeout(() => firstInputRef.current?.focus(), 30);
    return () => window.clearTimeout(timer);
  }, [modalOpen, modalMode, generatedRecoveryCode]);

  useEffect(() => {
    if (!modalOpen) {
      setGeneratedRecoveryCode(null);
      setRecoveryAck(false);
      setCopiedCode(false);
    }
  }, [modalOpen]);

  useEffect(() => {
    if (!modalOpen) return;
    function onKey(e: KeyboardEvent) {
      if (e.key === "Escape" && !submitting && !generatedRecoveryCode) {
        closeAdminModal();
      }
    }
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [modalOpen, submitting, generatedRecoveryCode, closeAdminModal]);

  if (!modalOpen) return null;

  const isFirstTimeSetup = !status.configured;
  const isChangeMode = status.configured && modalMode === "change";
  const isRecoverMode = status.configured && modalMode === "recover";
  const isUnlockedView =
    status.configured &&
    status.unlocked &&
    modalMode !== "change" &&
    modalMode !== "recover";

  async function handleCopyRecoveryCode() {
    if (!generatedRecoveryCode) return;
    try {
      await navigator.clipboard.writeText(generatedRecoveryCode);
      setCopiedCode(true);
      window.setTimeout(() => setCopiedCode(false), 2500);
    } catch {
      // Clipboard may be unavailable; user can still select manually
    }
  }

  async function handleRegenerateCode() {
    setError(null);
    setSubmitting(true);
    try {
      const res = await regenerateRecoveryCode();
      setGeneratedRecoveryCode(res.recoveryCode);
      setRecoveryAck(false);
      setCopiedCode(false);
    } catch (err) {
      setError(formatBackendError(err));
    } finally {
      setSubmitting(false);
    }
  }

  async function handleSubmit(e: React.FormEvent) {
    e.preventDefault();
    setError(null);
    setSuccessMsg(null);

    if (isFirstTimeSetup) {
      if (pwd.length < 6) {
        setError("La clave debe tener al menos 6 caracteres.");
        return;
      }
      if (pwd !== confirmPwd) {
        setError("Las claves no coinciden.");
        return;
      }
      setSubmitting(true);
      try {
        const res = await setPassword(pwd);
        setGeneratedRecoveryCode(res.recoveryCode);
        setRecoveryAck(false);
        setCopiedCode(false);
      } catch (err) {
        setError(formatBackendError(err));
      } finally {
        setSubmitting(false);
      }
      return;
    }

    if (isRecoverMode) {
      if (!recoveryInput.trim()) {
        setError("Ingresá el código de recuperación.");
        return;
      }
      if (newPwd.length < 6) {
        setError("La nueva clave debe tener al menos 6 caracteres.");
        return;
      }
      if (newPwd !== confirmPwd) {
        setError("Las claves nuevas no coinciden.");
        return;
      }
      setSubmitting(true);
      try {
        const res = await resetPasswordWithRecovery(recoveryInput, newPwd);
        setGeneratedRecoveryCode(res.recoveryCode);
        setRecoveryAck(false);
        setCopiedCode(false);
      } catch (err) {
        setError(formatBackendError(err));
      } finally {
        setSubmitting(false);
      }
      return;
    }

    if (isChangeMode) {
      if (newPwd.length < 6) {
        setError("La nueva clave debe tener al menos 6 caracteres.");
        return;
      }
      if (newPwd !== confirmPwd) {
        setError("Las claves nuevas no coinciden.");
        return;
      }
      setSubmitting(true);
      try {
        await changePassword(pwd, newPwd);
        setSuccessMsg("Clave de administrador actualizada.");
        setPwd("");
        setNewPwd("");
        setConfirmPwd("");
      } catch (err) {
        setError(formatBackendError(err));
      } finally {
        setSubmitting(false);
      }
      return;
    }

    // Unlock flow
    if (!pwd) {
      setError("Ingresá la clave de administrador.");
      return;
    }
    setSubmitting(true);
    try {
      await unlock(pwd);
      closeAdminModal();
    } catch (err) {
      setError(formatBackendError(err));
    } finally {
      setSubmitting(false);
    }
  }

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-slate-900/50 p-4">
      <div className="w-full max-w-md overflow-hidden rounded-xl bg-white shadow-xl">
        <div className="flex items-center justify-between border-b border-slate-200 px-5 py-4">
          <div className="flex items-center gap-2.5">
            <div
              className={`flex h-8 w-8 items-center justify-center rounded-lg ${
                generatedRecoveryCode
                  ? "bg-amber-100 text-amber-800"
                  : status.unlocked
                    ? "bg-emerald-100 text-emerald-700"
                    : "bg-slate-100 text-slate-700"
              }`}
            >
              {generatedRecoveryCode || isChangeMode || isRecoverMode ? (
                <KeyIcon className="h-4 w-4" />
              ) : status.unlocked ? (
                <LockOpenIcon className="h-4 w-4" />
              ) : (
                <LockClosedIcon className="h-4 w-4" />
              )}
            </div>
            <div>
              <h3 className="text-sm font-semibold text-slate-900">
                {generatedRecoveryCode
                  ? "Guardá tu código de recuperación"
                  : isFirstTimeSetup
                    ? "Crear clave de administrador"
                    : isRecoverMode
                      ? "Recuperar clave de administrador"
                      : isChangeMode
                        ? "Cambiar clave de administrador"
                        : status.unlocked
                          ? "Modo administrador activo"
                          : "Activar modo administrador"}
              </h3>
              <p className="text-[11px] text-slate-500">
                {generatedRecoveryCode
                  ? "Se muestra una sola vez. Guardalo fuera de esta PC."
                  : isFirstTimeSetup
                    ? "Protege costos, márgenes y ajustes masivos de precios."
                    : isRecoverMode
                      ? "Ingresá tu código de 16 caracteres para crear una clave nueva."
                      : status.unlocked && !isChangeMode
                        ? `Expira automáticamente tras ${status.timeoutMinutes} min sin uso.`
                        : "Ingresá tu clave para ver costos y márgenes."}
              </p>
            </div>
          </div>

          {!generatedRecoveryCode && (
            <button
              type="button"
              onClick={closeAdminModal}
              className="rounded-lg p-1 text-slate-400 hover:bg-slate-100 hover:text-slate-700"
            >
              <XMarkIcon className="h-5 w-5" />
            </button>
          )}
        </div>

        {generatedRecoveryCode ? (
          <div className="space-y-4 px-5 py-4 text-xs">
            <div className="flex items-start gap-2.5 rounded-lg border border-amber-300 bg-amber-50 px-3.5 py-3 text-amber-950">
              <ExclamationTriangleIcon className="mt-0.5 h-4 w-4 shrink-0 text-amber-700" />
              <p className="text-[11px]">
                <strong>Importante:</strong> este código es la única forma de
                restablecer la clave de administrador si la olvidás. Al usarlo,
                se reemplaza automáticamente por uno nuevo.
              </p>
            </div>

            <div className="flex items-center justify-between gap-2 rounded-lg border border-slate-300 bg-slate-50 px-4 py-3">
              <code className="select-all font-mono text-base font-bold tracking-wider text-slate-900">
                {generatedRecoveryCode}
              </code>
              <button
                type="button"
                onClick={() => void handleCopyRecoveryCode()}
                className="inline-flex shrink-0 items-center gap-1 rounded-md border border-slate-300 bg-white px-2.5 py-1.5 text-[11px] font-semibold text-slate-700 hover:bg-slate-100"
              >
                {copiedCode ? (
                  <>
                    <ClipboardDocumentCheckIcon className="h-4 w-4 text-emerald-600" />
                    Copiado
                  </>
                ) : (
                  <>
                    <ClipboardDocumentIcon className="h-4 w-4" />
                    Copiar
                  </>
                )}
              </button>
            </div>

            <label className="flex cursor-pointer items-center gap-2 font-medium text-slate-800">
              <input
                type="checkbox"
                checked={recoveryAck}
                onChange={(e) => setRecoveryAck(e.target.checked)}
                className="h-4 w-4 rounded border-slate-300 text-slate-900"
              />
              <span>Ya guardé este código en un lugar seguro</span>
            </label>

            <div className="flex justify-end border-t border-slate-200 pt-3">
              <button
                type="button"
                disabled={!recoveryAck}
                onClick={() => {
                  setGeneratedRecoveryCode(null);
                  setRecoveryAck(false);
                  closeAdminModal();
                }}
                className="rounded-lg bg-slate-900 px-4 py-2 font-semibold text-white hover:bg-slate-800 disabled:opacity-40"
              >
                Entendido, cerrar
              </button>
            </div>
          </div>
        ) : isUnlockedView ? (
          <div className="space-y-4 px-5 py-4 text-xs">
            {error && (
              <div className="rounded-lg border border-red-200 bg-red-50 px-3 py-2 font-medium text-red-700">
                {error}
              </div>
            )}
            <div className="rounded-lg border border-emerald-200 bg-emerald-50 px-3.5 py-3 text-emerald-900">
              <p className="font-semibold">
                Sesión activa ({status.remainingMinutes}{" "}
                {status.remainingMinutes === 1 ? "minuto" : "minutos"}{" "}
                restantes)
              </p>
              <p className="mt-0.5 text-[11px] text-emerald-800">
                Podés bloquear inmediatamente cuando termines de revisar costos
                o ajustar precios.
              </p>
            </div>

            <div className="space-y-2 pt-1">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <button
                  type="button"
                  onClick={() => openAdminModal("change")}
                  className="inline-flex items-center gap-1.5 rounded-lg border border-slate-300 bg-white px-3 py-2 font-medium text-slate-700 hover:bg-slate-50"
                >
                  <KeyIcon className="h-4 w-4" />
                  Cambiar clave
                </button>
                <button
                  type="button"
                  onClick={() => {
                    void lock().then(() => closeAdminModal());
                  }}
                  className="inline-flex items-center gap-1.5 rounded-lg bg-slate-900 px-3.5 py-2 font-semibold text-white hover:bg-slate-800"
                >
                  <LockClosedIcon className="h-4 w-4" />
                  Bloquear ahora
                </button>
              </div>
              <button
                type="button"
                disabled={submitting}
                onClick={() => void handleRegenerateCode()}
                className="w-full rounded-lg border border-slate-200 bg-slate-50 px-3 py-2 text-[11px] font-medium text-slate-700 hover:bg-slate-100 disabled:opacity-50"
              >
                {submitting
                  ? "Generando..."
                  : "Generar nuevo código de recuperación"}
              </button>
            </div>
          </div>
        ) : (
          <form onSubmit={handleSubmit} className="space-y-3.5 px-5 py-4 text-xs">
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

            {status.lockedOutSeconds > 0 && !isFirstTimeSetup && (
              <div className="rounded-lg border border-amber-300 bg-amber-50 px-3 py-2 font-medium text-amber-950">
                Bloqueo temporal activo: podés reintentar en{" "}
                <strong>{status.lockedOutSeconds} s</strong>.
              </div>
            )}

            {isFirstTimeSetup && (
              <>
                <div>
                  <label className="block font-semibold text-slate-800">
                    Nueva clave * (mínimo 6 caracteres)
                  </label>
                  <input
                    ref={firstInputRef}
                    type="password"
                    required
                    minLength={6}
                    value={pwd}
                    onChange={(e) => setPwd(e.target.value)}
                    placeholder="Mínimo 6 caracteres"
                    className="mt-1 w-full rounded-lg border border-slate-300 px-3 py-2 text-sm text-slate-900 focus:border-slate-900 focus:outline-none"
                  />
                </div>
                <div>
                  <label className="block font-semibold text-slate-800">
                    Confirmar clave *
                  </label>
                  <input
                    type="password"
                    required
                    minLength={6}
                    value={confirmPwd}
                    onChange={(e) => setConfirmPwd(e.target.value)}
                    placeholder="Repetí la clave"
                    className="mt-1 w-full rounded-lg border border-slate-300 px-3 py-2 text-sm text-slate-900 focus:border-slate-900 focus:outline-none"
                  />
                </div>
                <p className="text-[11px] text-slate-500">
                  Al guardar, te mostraremos un código de recuperación único
                  para restablecer tu clave si algún día la olvidás.
                </p>
              </>
            )}

            {isRecoverMode && (
              <>
                <div>
                  <label className="block font-semibold text-slate-800">
                    Código de recuperación *
                  </label>
                  <input
                    ref={firstInputRef}
                    type="text"
                    required
                    value={recoveryInput}
                    onChange={(e) => setRecoveryInput(e.target.value)}
                    placeholder="XXXX-XXXX-XXXX-XXXX"
                    className="mt-1 w-full rounded-lg border border-slate-300 px-3 py-2 font-mono text-sm uppercase tracking-wider text-slate-900 focus:border-slate-900 focus:outline-none"
                  />
                </div>
                <div>
                  <label className="block font-semibold text-slate-800">
                    Nueva clave * (mínimo 6 caracteres)
                  </label>
                  <input
                    type="password"
                    required
                    minLength={6}
                    value={newPwd}
                    onChange={(e) => setNewPwd(e.target.value)}
                    className="mt-1 w-full rounded-lg border border-slate-300 px-3 py-2 text-sm text-slate-900 focus:border-slate-900 focus:outline-none"
                  />
                </div>
                <div>
                  <label className="block font-semibold text-slate-800">
                    Confirmar nueva clave *
                  </label>
                  <input
                    type="password"
                    required
                    minLength={6}
                    value={confirmPwd}
                    onChange={(e) => setConfirmPwd(e.target.value)}
                    className="mt-1 w-full rounded-lg border border-slate-300 px-3 py-2 text-sm text-slate-900 focus:border-slate-900 focus:outline-none"
                  />
                </div>
              </>
            )}

            {isChangeMode && (
              <>
                <div>
                  <label className="block font-semibold text-slate-800">
                    Clave actual *
                  </label>
                  <input
                    ref={firstInputRef}
                    type="password"
                    required
                    value={pwd}
                    onChange={(e) => setPwd(e.target.value)}
                    className="mt-1 w-full rounded-lg border border-slate-300 px-3 py-2 text-sm text-slate-900 focus:border-slate-900 focus:outline-none"
                  />
                </div>
                <div>
                  <label className="block font-semibold text-slate-800">
                    Nueva clave * (mínimo 6 caracteres)
                  </label>
                  <input
                    type="password"
                    required
                    minLength={6}
                    value={newPwd}
                    onChange={(e) => setNewPwd(e.target.value)}
                    className="mt-1 w-full rounded-lg border border-slate-300 px-3 py-2 text-sm text-slate-900 focus:border-slate-900 focus:outline-none"
                  />
                </div>
                <div>
                  <label className="block font-semibold text-slate-800">
                    Confirmar nueva clave *
                  </label>
                  <input
                    type="password"
                    required
                    minLength={6}
                    value={confirmPwd}
                    onChange={(e) => setConfirmPwd(e.target.value)}
                    className="mt-1 w-full rounded-lg border border-slate-300 px-3 py-2 text-sm text-slate-900 focus:border-slate-900 focus:outline-none"
                  />
                </div>
              </>
            )}

            {!isFirstTimeSetup && !isChangeMode && !isRecoverMode && (
              <div className="space-y-2">
                <div>
                  <label className="block font-semibold text-slate-800">
                    Clave de administrador *
                  </label>
                  <input
                    ref={firstInputRef}
                    type="password"
                    required
                    value={pwd}
                    onChange={(e) => setPwd(e.target.value)}
                    placeholder="Ingresá tu clave..."
                    className="mt-1 w-full rounded-lg border border-slate-300 px-3 py-2 text-sm text-slate-900 focus:border-slate-900 focus:outline-none"
                  />
                </div>
                {status.hasRecoveryCode && (
                  <button
                    type="button"
                    onClick={() => openAdminModal("recover")}
                    className="text-[11px] font-medium text-slate-600 underline hover:text-slate-900"
                  >
                    ¿Olvidaste tu clave? Usar código de recuperación
                  </button>
                )}
              </div>
            )}

            <div className="flex items-center justify-end gap-2 border-t border-slate-200 pt-3">
              <button
                type="button"
                disabled={submitting}
                onClick={closeAdminModal}
                className="rounded-lg border border-slate-300 bg-white px-3.5 py-2 font-medium text-slate-700 hover:bg-slate-50"
              >
                Cancelar
              </button>
              <button
                type="submit"
                disabled={
                  submitting ||
                  (status.lockedOutSeconds > 0 && !isFirstTimeSetup)
                }
                className="rounded-lg bg-slate-900 px-4 py-2 font-semibold text-white hover:bg-slate-800 disabled:opacity-40"
              >
                {submitting
                  ? "Verificando..."
                  : isFirstTimeSetup
                    ? "Guardar y activar"
                    : isRecoverMode
                      ? "Restablecer clave"
                      : isChangeMode
                        ? "Actualizar clave"
                        : "Desbloquear"}
              </button>
            </div>
          </form>
        )}
      </div>
    </div>
  );
}
