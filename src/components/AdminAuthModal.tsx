import { useEffect, useRef, useState } from "react";
import {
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
    changePassword,
    unlock,
    lock,
  } = useAdmin();

  const [pwd, setPwd] = useState("");
  const [confirmPwd, setConfirmPwd] = useState("");
  const [newPwd, setNewPwd] = useState("");
  const [submitting, setSubmitting] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [successMsg, setSuccessMsg] = useState<string | null>(null);
  const firstInputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (!modalOpen) return;
    setPwd("");
    setConfirmPwd("");
    setNewPwd("");
    setError(null);
    setSuccessMsg(null);
    const timer = window.setTimeout(() => firstInputRef.current?.focus(), 30);
    return () => window.clearTimeout(timer);
  }, [modalOpen, modalMode]);

  useEffect(() => {
    if (!modalOpen) return;
    function onKey(e: KeyboardEvent) {
      if (e.key === "Escape" && !submitting) {
        closeAdminModal();
      }
    }
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [modalOpen, submitting, closeAdminModal]);

  if (!modalOpen) return null;

  const isFirstTimeSetup = !status.configured;
  const isChangeMode = status.configured && modalMode === "change";
  const isUnlockedView =
    status.configured && status.unlocked && modalMode !== "change";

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
        await setPassword(pwd);
        closeAdminModal();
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
                status.unlocked
                  ? "bg-emerald-100 text-emerald-700"
                  : "bg-slate-100 text-slate-700"
              }`}
            >
              {isChangeMode ? (
                <KeyIcon className="h-4 w-4" />
              ) : status.unlocked ? (
                <LockOpenIcon className="h-4 w-4" />
              ) : (
                <LockClosedIcon className="h-4 w-4" />
              )}
            </div>
            <div>
              <h3 className="text-sm font-semibold text-slate-900">
                {isFirstTimeSetup
                  ? "Crear clave de administrador"
                  : isChangeMode
                    ? "Cambiar clave de administrador"
                    : status.unlocked
                      ? "Modo administrador activo"
                      : "Activar modo administrador"}
              </h3>
              <p className="text-[11px] text-slate-500">
                {isFirstTimeSetup
                  ? "Protege costos, márgenes y ajustes masivos de precios."
                  : status.unlocked && !isChangeMode
                    ? `Expira automáticamente tras ${status.timeoutMinutes} min sin uso.`
                    : "Ingresá tu clave para ver costos y márgenes."}
              </p>
            </div>
          </div>

          <button
            type="button"
            onClick={closeAdminModal}
            className="rounded-lg p-1 text-slate-400 hover:bg-slate-100 hover:text-slate-700"
          >
            <XMarkIcon className="h-5 w-5" />
          </button>
        </div>

        {isUnlockedView ? (
          <div className="space-y-4 px-5 py-4 text-xs">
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

            <div className="flex flex-wrap items-center justify-between gap-2 pt-1">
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
                  Importante: no hay recuperación automática si olvidás esta
                  clave. Guardala en un lugar seguro.
                </p>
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

            {!isFirstTimeSetup && !isChangeMode && (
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
                disabled={submitting || (status.lockedOutSeconds > 0 && !isFirstTimeSetup)}
                className="rounded-lg bg-slate-900 px-4 py-2 font-semibold text-white hover:bg-slate-800 disabled:opacity-40"
              >
                {submitting
                  ? "Verificando..."
                  : isFirstTimeSetup
                    ? "Guardar y activar"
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
