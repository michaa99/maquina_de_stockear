import { useEffect, useId, useRef } from "react";
import { createPortal } from "react-dom";
import { CheckIcon, ExclamationTriangleIcon } from "@heroicons/react/24/outline";

export type ConfirmDialogVariant = "warning" | "danger" | "success";
export type ConfirmDialogTone = "danger" | "warning" | "primary";

export interface ConfirmDialogProps {
  open: boolean;
  title: string;
  description?: string;
  variant?: ConfirmDialogVariant;
  confirmTone?: ConfirmDialogTone;
  cancelLabel?: string;
  confirmLabel: string;
  busy?: boolean;
  onCancel: () => void;
  onConfirm: () => void;
}

const VARIANT_BADGE: Record<
  ConfirmDialogVariant,
  { haloClass: string; circleClass: string }
> = {
  warning: {
    haloClass: "bg-amber-100",
    circleClass: "bg-amber-500 text-white",
  },
  danger: {
    haloClass: "bg-red-100",
    circleClass: "bg-red-600 text-white",
  },
  success: {
    haloClass: "bg-emerald-100",
    circleClass: "bg-emerald-600 text-white",
  },
};

const CONFIRM_TONE_CLASS: Record<ConfirmDialogTone, string> = {
  danger: "bg-red-600 hover:bg-red-700 focus:ring-red-500",
  warning: "bg-amber-600 hover:bg-amber-700 focus:ring-amber-500",
  primary: "bg-slate-900 hover:bg-slate-800 focus:ring-slate-600",
};

export function ConfirmDialog({
  open,
  title,
  description,
  variant = "warning",
  confirmTone,
  cancelLabel = "Cancelar",
  confirmLabel,
  busy = false,
  onCancel,
  onConfirm,
}: ConfirmDialogProps) {
  const titleId = useId();
  const descriptionId = useId();
  const cancelBtnRef = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    if (!open) return;
    const timer = window.setTimeout(() => {
      cancelBtnRef.current?.focus();
    }, 10);
    return () => window.clearTimeout(timer);
  }, [open]);

  useEffect(() => {
    if (!open) return;
    function handleKeyDown(e: KeyboardEvent) {
      if (e.key !== "Escape") return;
      e.preventDefault();
      e.stopPropagation();
      e.stopImmediatePropagation();
      if (!busy) {
        onCancel();
      }
    }
    window.addEventListener("keydown", handleKeyDown, true);
    return () => window.removeEventListener("keydown", handleKeyDown, true);
  }, [open, busy, onCancel]);

  if (!open || typeof document === "undefined") {
    return null;
  }

  const resolvedTone: ConfirmDialogTone =
    confirmTone ??
    (variant === "danger"
      ? "danger"
      : variant === "warning"
        ? "warning"
        : "primary");
  const badge = VARIANT_BADGE[variant];

  return createPortal(
    <div
      role="alertdialog"
      aria-modal="true"
      aria-labelledby={titleId}
      aria-describedby={description ? descriptionId : undefined}
      onClick={() => {
        if (!busy) onCancel();
      }}
      className="fixed inset-0 z-[60] flex items-center justify-center bg-slate-900/50 p-4"
    >
      <div
        onClick={(e) => e.stopPropagation()}
        className="w-full max-w-sm rounded-2xl bg-white p-6 text-center shadow-2xl ring-1 ring-slate-200/80"
      >
        <div
          className={`mx-auto flex h-14 w-14 items-center justify-center rounded-full ${badge.haloClass}`}
        >
          <div
            className={`flex h-10 w-10 items-center justify-center rounded-full ${badge.circleClass}`}
          >
            {variant === "success" ? (
              <CheckIcon className="h-5 w-5 stroke-[2.5]" />
            ) : (
              <ExclamationTriangleIcon className="h-5 w-5 stroke-[2.2]" />
            )}
          </div>
        </div>

        <h3 id={titleId} className="mt-4 text-lg font-bold text-slate-900">
          {title}
        </h3>

        {description && (
          <p
            id={descriptionId}
            className="mt-2 text-sm leading-relaxed text-slate-600"
          >
            {description}
          </p>
        )}

        <div className="mt-6 flex items-center justify-center gap-3">
          <button
            ref={cancelBtnRef}
            type="button"
            disabled={busy}
            onClick={onCancel}
            className="flex-1 rounded-full border-2 border-slate-300 bg-white px-4 py-2.5 text-sm font-semibold text-slate-700 transition hover:bg-slate-50 focus:outline-none focus:ring-2 focus:ring-slate-400 focus:ring-offset-1 disabled:cursor-not-allowed disabled:opacity-50"
          >
            {cancelLabel}
          </button>
          <button
            type="button"
            disabled={busy}
            onClick={onConfirm}
            className={`flex-1 rounded-full px-4 py-2.5 text-sm font-semibold text-white shadow-sm transition focus:outline-none focus:ring-2 focus:ring-offset-1 disabled:cursor-not-allowed disabled:opacity-50 ${CONFIRM_TONE_CLASS[resolvedTone]}`}
          >
            {confirmLabel}
          </button>
        </div>
      </div>
    </div>,
    document.body,
  );
}
