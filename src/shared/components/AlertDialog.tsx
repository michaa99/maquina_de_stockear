import { useEffect, useId, useRef } from "react";
import { createPortal } from "react-dom";
import {
  ExclamationTriangleIcon,
  InformationCircleIcon,
} from "@heroicons/react/24/outline";

export type AlertDialogVariant = "error" | "warning" | "info";

export interface AlertDialogProps {
  open: boolean;
  title?: string;
  message: string;
  variant?: AlertDialogVariant;
  buttonLabel?: string;
  onClose: () => void;
}

const VARIANT_BADGE: Record<
  AlertDialogVariant,
  { haloClass: string; icon: "warning" | "info"; iconClass: string }
> = {
  error: {
    haloClass: "bg-rose-50 ring-1 ring-rose-100",
    icon: "warning",
    iconClass: "h-7 w-7 text-rose-600",
  },
  warning: {
    haloClass: "bg-amber-50 ring-1 ring-amber-100",
    icon: "warning",
    iconClass: "h-7 w-7 text-amber-600",
  },
  info: {
    haloClass: "bg-slate-100 ring-1 ring-slate-200",
    icon: "info",
    iconClass: "h-7 w-7 text-slate-700",
  },
};

export function parseScannerAlertMessage(raw: string): {
  title: string;
  message: string;
} {
  const match = /^(Scanner\s+[^:]+):\s*(.+)$/i.exec(raw.trim());
  if (match) {
    return {
      title: `Atención · ${match[1].trim()}`,
      message: match[2].trim(),
    };
  }
  return {
    title: "Atención",
    message: raw,
  };
}

export function AlertDialog({
  open,
  title = "Atención",
  message,
  variant = "error",
  buttonLabel = "Entendido",
  onClose,
}: AlertDialogProps) {
  const titleId = useId();
  const messageId = useId();
  const closeBtnRef = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    if (!open) return;
    const timer = window.setTimeout(() => {
      closeBtnRef.current?.focus();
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
      onClose();
    }
    window.addEventListener("keydown", handleKeyDown, true);
    return () => window.removeEventListener("keydown", handleKeyDown, true);
  }, [open, onClose]);

  if (!open || typeof document === "undefined") {
    return null;
  }

  const badge = VARIANT_BADGE[variant];

  return createPortal(
    <div
      role="alertdialog"
      aria-modal="true"
      aria-labelledby={titleId}
      aria-describedby={messageId}
      onClick={onClose}
      className="fixed inset-0 z-[70] flex items-center justify-center bg-slate-900/55 p-4 backdrop-blur-[2px]"
    >
      <div
        onClick={(e) => e.stopPropagation()}
        className="w-full max-w-md rounded-2xl bg-white p-6 text-center shadow-2xl ring-1 ring-slate-200/80"
      >
        <div
          className={`mx-auto flex h-14 w-14 items-center justify-center rounded-full ${badge.haloClass}`}
        >
          {badge.icon === "info" ? (
            <InformationCircleIcon className={badge.iconClass} />
          ) : (
            <ExclamationTriangleIcon className={badge.iconClass} />
          )}
        </div>

        <h3 id={titleId} className="mt-4 text-lg font-bold text-slate-900">
          {title}
        </h3>

        <p
          id={messageId}
          className="mt-2 break-words text-sm leading-relaxed text-slate-600"
        >
          {message}
        </p>

        <button
          ref={closeBtnRef}
          type="button"
          onClick={onClose}
          className="mt-6 w-full rounded-xl bg-slate-900 px-4 py-2.5 text-sm font-semibold text-white shadow-xs transition hover:bg-slate-800 focus:outline-none focus:ring-2 focus:ring-slate-500 focus:ring-offset-1"
        >
          {buttonLabel}
        </button>
      </div>
    </div>,
    document.body,
  );
}
