import { useEffect, useRef, type RefObject } from "react";

export interface ScannedBarcodePayload {
  scannerCode: string | null;
  barcode: string;
}

export interface ParsedScannerPayload {
  scannerCode: string | null;
  barcode: string;
  isReservedCommand: boolean;
}

export interface BurstTrackerOptions {
  maxIntervalMs?: number;
  minLength?: number;
}

export function parseScannerPayload(raw: string): ParsedScannerPayload | null {
  const trimmed = raw.trim();
  if (!trimmed) return null;

  let scannerCode: string | null = null;
  let barcode = trimmed;

  const pipeIdx = trimmed.indexOf("|");
  if (pipeIdx > 0 && pipeIdx < trimmed.length - 1) {
    const prefix = trimmed.slice(0, pipeIdx).trim();
    const rest = trimmed.slice(pipeIdx + 1).trim();
    if (prefix.length > 0 && rest.length > 0) {
      scannerCode = prefix;
      barcode = rest;
    }
  }

  const isReservedCommand = barcode.toUpperCase().startsWith("CMD-");
  return { scannerCode, barcode, isReservedCommand };
}

export function createScannerBurstTracker(options: BurstTrackerOptions = {}) {
  const maxIntervalMs = options.maxIntervalMs ?? 50;
  const minLength = options.minLength ?? 6;

  let buffer = "";
  let lastKeyTime = 0;

  return {
    pushKey(key: string, nowMs: number): ParsedScannerPayload | null {
      if (key === "Enter") {
        const candidate = buffer;
        buffer = "";
        lastKeyTime = 0;
        if (candidate.length < minLength) {
          return null;
        }
        return parseScannerPayload(candidate);
      }

      if (key.length !== 1) {
        return null;
      }

      if (lastKeyTime > 0 && nowMs - lastKeyTime > maxIntervalMs) {
        buffer = "";
      }

      buffer += key;
      lastKeyTime = nowMs;
      return null;
    },
    reset() {
      buffer = "";
      lastKeyTime = 0;
    },
  };
}

function isEditableElement(el: Element | null): boolean {
  if (!el || !(el instanceof HTMLElement)) return false;
  const tag = el.tagName;
  if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT") {
    return true;
  }
  return el.isContentEditable;
}

interface UseBarcodeScannerOptions {
  enabled?: boolean;
  targetInputRef?: RefObject<HTMLInputElement | null>;
  maxIntervalMs?: number;
  minLength?: number;
  onScan: (payload: ScannedBarcodePayload) => void;
}

export function useBarcodeScanner({
  enabled = true,
  targetInputRef,
  maxIntervalMs = 50,
  minLength = 6,
  onScan,
}: UseBarcodeScannerOptions) {
  const onScanRef = useRef(onScan);
  onScanRef.current = onScan;

  useEffect(() => {
    if (!enabled) return;

    const tracker = createScannerBurstTracker({ maxIntervalMs, minLength });

    function handleKeyDown(e: KeyboardEvent) {
      if (e.ctrlKey || e.altKey || e.metaKey) return;

      const active = document.activeElement;
      const isTarget =
        targetInputRef?.current != null && active === targetInputRef.current;

      if (isEditableElement(active) && !isTarget) {
        tracker.reset();
        return;
      }

      const parsed = tracker.pushKey(e.key, e.timeStamp);
      if (!parsed) return;

      if (parsed.isReservedCommand) {
        if (isTarget) e.preventDefault();
        return;
      }

      if (isTarget) {
        e.preventDefault();
        if (targetInputRef?.current) {
          targetInputRef.current.value = "";
        }
      }

      onScanRef.current({
        scannerCode: parsed.scannerCode,
        barcode: parsed.barcode,
      });
    }

    window.addEventListener("keydown", handleKeyDown);
    return () => {
      window.removeEventListener("keydown", handleKeyDown);
    };
  }, [enabled, targetInputRef, maxIntervalMs, minLength]);
}
