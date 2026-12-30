import { useEffect, useId, useMemo, useRef, useState } from "react";
import {
  CheckIcon,
  ChevronUpDownIcon,
  PlusIcon,
  XMarkIcon,
} from "@heroicons/react/24/outline";
import {
  formatBackendError,
  purchasesApi,
  type SupplierDto,
} from "../api/purchasesApi";
import { supplierSchema } from "../schemas";
import {
  createAndSelectSupplier,
  filterSuppliers,
  resolveDuplicateSupplierFromError,
  type DuplicateSupplierMatch,
} from "../utils/supplierCombobox";

interface SupplierComboboxProps {
  suppliers: SupplierDto[];
  value: string;
  disabled?: boolean;
  allowCreate?: boolean;
  allowClear?: boolean;
  placeholder?: string;
  onSelect: (supplierId: string) => Promise<void> | void;
  onSupplierCreated?: (supplier: SupplierDto) => void;
}

export function SupplierCombobox({
  suppliers,
  value,
  disabled = false,
  allowCreate = true,
  allowClear = false,
  placeholder,
  onSelect,
  onSupplierCreated,
}: SupplierComboboxProps) {
  const listboxId = useId();
  const containerRef = useRef<HTMLDivElement>(null);
  const inputRef = useRef<HTMLInputElement>(null);

  const selectedSupplier = useMemo(
    () => suppliers.find((s) => s.id === value) ?? null,
    [suppliers, value],
  );

  const [open, setOpen] = useState(false);
  const [inputText, setInputText] = useState(selectedSupplier?.name ?? "");
  const [dirtySearch, setDirtySearch] = useState(false);
  const [highlightedIdx, setHighlightedIdx] = useState(0);
  const [creating, setCreating] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [duplicateMatch, setDuplicateMatch] =
    useState<DuplicateSupplierMatch | null>(null);

  useEffect(() => {
    if (!open) {
      setInputText(selectedSupplier?.name ?? "");
      setDirtySearch(false);
    }
  }, [selectedSupplier, open]);

  useEffect(() => {
    function handleOutsideClick(e: MouseEvent) {
      if (
        containerRef.current &&
        !containerRef.current.contains(e.target as Node)
      ) {
        setOpen(false);
        setDirtySearch(false);
        setInputText(selectedSupplier?.name ?? "");
      }
    }
    document.addEventListener("mousedown", handleOutsideClick);
    return () => document.removeEventListener("mousedown", handleOutsideClick);
  }, [selectedSupplier]);

  const effectiveQuery = dirtySearch ? inputText : "";
  const { filtered, showCreateOption: rawShowCreate, trimmedQuery } = useMemo(
    () => filterSuppliers(suppliers, effectiveQuery),
    [suppliers, effectiveQuery],
  );
  const showCreateOption = allowCreate && rawShowCreate;

  const totalOptions = filtered.length + (showCreateOption ? 1 : 0);

  useEffect(() => {
    if (highlightedIdx >= totalOptions) {
      setHighlightedIdx(Math.max(0, totalOptions - 1));
    }
  }, [totalOptions, highlightedIdx]);

  async function selectExisting(sup: SupplierDto) {
    setError(null);
    setDuplicateMatch(null);
    setOpen(false);
    setDirtySearch(false);
    setInputText(sup.name);
    await onSelect(sup.id);
  }

  async function handleQuickCreate(rawName: string) {
    const cleanName = rawName.trim().replace(/\s+/g, " ");
    const parsed = supplierSchema.safeParse({ name: cleanName });
    if (!parsed.success) {
      setError(
        parsed.error.issues[0]?.message ?? "Nombre de proveedor inválido.",
      );
      return;
    }

    setCreating(true);
    setError(null);
    setDuplicateMatch(null);
    try {
      const created = await createAndSelectSupplier({
        name: parsed.data.name,
        createSupplier: (name) =>
          purchasesApi.supplierCreate({
            name,
            phone: null,
            notes: null,
          }),
        onCreated: (sup) => onSupplierCreated?.(sup),
        onSelect: (supId) => onSelect(supId),
      });
      setOpen(false);
      setDirtySearch(false);
      setInputText(created.name);
    } catch (err) {
      const dup = resolveDuplicateSupplierFromError(err, suppliers, cleanName);
      if (dup) {
        setDuplicateMatch(dup);
        setError(`Ya existe ese proveedor ("${dup.name}").`);
      } else {
        setError(formatBackendError(err));
      }
    } finally {
      setCreating(false);
    }
  }

  async function handleSelectDuplicate(dup: DuplicateSupplierMatch) {
    let targetId = dup.id;
    let targetSup = targetId
      ? suppliers.find((s) => s.id === targetId)
      : undefined;

    if (!targetSup) {
      try {
        const refreshed = await purchasesApi.supplierList();
        targetSup =
          (targetId
            ? refreshed.find((s) => s.id === targetId)
            : undefined) ??
          refreshed.find(
            (s) => s.name.toLowerCase() === dup.name.toLowerCase(),
          );
        if (targetSup) {
          onSupplierCreated?.(targetSup);
          targetId = targetSup.id;
        }
      } catch {
        // ignore refresh failure, fallback below
      }
    }

    if (targetSup) {
      await selectExisting(targetSup);
    } else if (targetId) {
      setError(null);
      setDuplicateMatch(null);
      setOpen(false);
      setDirtySearch(false);
      setInputText(dup.name);
      await onSelect(targetId);
    }
  }

  function handleKeyDown(e: React.KeyboardEvent<HTMLInputElement>) {
    if (disabled || creating) return;

    if (e.key === "ArrowDown") {
      e.preventDefault();
      if (!open) {
        setOpen(true);
        setHighlightedIdx(0);
      } else if (totalOptions > 0) {
        setHighlightedIdx((prev) => (prev + 1) % totalOptions);
      }
      return;
    }

    if (e.key === "ArrowUp") {
      e.preventDefault();
      if (!open) {
        setOpen(true);
        setHighlightedIdx(Math.max(0, totalOptions - 1));
      } else if (totalOptions > 0) {
        setHighlightedIdx((prev) =>
          prev <= 0 ? totalOptions - 1 : prev - 1,
        );
      }
      return;
    }

    if (e.key === "Escape") {
      if (open) {
        e.preventDefault();
        setOpen(false);
        setDirtySearch(false);
        setInputText(selectedSupplier?.name ?? "");
        setError(null);
        setDuplicateMatch(null);
      }
      return;
    }

    if (e.key === "Enter") {
      if (!open) {
        return;
      }
      e.preventDefault();
      if (highlightedIdx >= 0 && highlightedIdx < filtered.length) {
        void selectExisting(filtered[highlightedIdx]);
        return;
      }
      if (
        showCreateOption &&
        (highlightedIdx === filtered.length || filtered.length === 0)
      ) {
        void handleQuickCreate(trimmedQuery);
      }
    }
  }

  return (
    <div ref={containerRef} className="relative">
      <div className="relative mt-1">
        <input
          ref={inputRef}
          type="text"
          role="combobox"
          aria-expanded={open}
          aria-controls={listboxId}
          aria-autocomplete="list"
          disabled={disabled || creating}
          value={inputText}
          onFocus={(e) => {
            setOpen(true);
            setHighlightedIdx(0);
            if (!dirtySearch) {
              e.currentTarget.select();
            }
          }}
          onChange={(e) => {
            setInputText(e.target.value);
            setDirtySearch(true);
            setOpen(true);
            setHighlightedIdx(0);
            setError(null);
            setDuplicateMatch(null);
          }}
          onKeyDown={handleKeyDown}
          placeholder={
            placeholder ??
            (suppliers.length === 0
              ? "Escribí el nombre del primer proveedor..."
              : "Buscá proveedor o escribí uno nuevo...")
          }
          className={`w-full rounded-lg border border-slate-300 bg-white py-2 ${
            allowClear && value ? "pr-14" : "pr-8"
          } pl-3 text-xs text-slate-900 placeholder:text-slate-400 focus:border-slate-900 focus:outline-none disabled:bg-slate-100`}
        />
        {allowClear && value && (
          <button
            type="button"
            tabIndex={-1}
            disabled={disabled || creating}
            onClick={() => {
              setError(null);
              setDuplicateMatch(null);
              setOpen(false);
              setDirtySearch(false);
              setInputText("");
              void onSelect("");
            }}
            aria-label="Limpiar proveedor"
            className="absolute inset-y-0 right-6 flex items-center px-1 text-slate-400 hover:text-slate-700 disabled:opacity-40"
          >
            <XMarkIcon className="h-3.5 w-3.5" />
          </button>
        )}
        <button
          type="button"
          tabIndex={-1}
          disabled={disabled || creating}
          onClick={() => {
            if (open) {
              setOpen(false);
              setDirtySearch(false);
              setInputText(selectedSupplier?.name ?? "");
            } else {
              setOpen(true);
              setHighlightedIdx(0);
              inputRef.current?.focus();
            }
          }}
          aria-label="Desplegar proveedores"
          className="absolute inset-y-0 right-0 flex items-center px-2 text-slate-400 hover:text-slate-700 disabled:opacity-40"
        >
          <ChevronUpDownIcon className="h-4 w-4" />
        </button>
      </div>

      {allowCreate && suppliers.length === 0 && !open && (
        <p className="mt-1 text-[11px] text-amber-700">
          Todavía no hay proveedores. Escribí un nombre arriba para crear el
          primero.
        </p>
      )}

      {error && (
        <div className="mt-1.5 flex flex-wrap items-center justify-between gap-2 rounded-md border border-red-200 bg-red-50 px-2.5 py-1.5 text-[11px] font-medium text-red-700">
          <span>{error}</span>
          {duplicateMatch && (
            <button
              type="button"
              onClick={() => void handleSelectDuplicate(duplicateMatch)}
              className="rounded bg-white px-2 py-0.5 font-semibold text-red-800 shadow-2xs ring-1 ring-red-300 hover:bg-red-100"
            >
              Seleccionar «{duplicateMatch.name}»
            </button>
          )}
        </div>
      )}

      {open && (
        <div
          id={listboxId}
          role="listbox"
          className="absolute z-30 mt-1 max-h-60 w-full overflow-y-auto rounded-lg border border-slate-200 bg-white py-1 shadow-lg"
        >
          {suppliers.length === 0 && !showCreateOption && (
            <div className="px-3 py-2 text-xs text-slate-500">
              No hay proveedores cargados. Escribí el nombre y elegí «+ Nuevo
              proveedor».
            </div>
          )}

          {suppliers.length > 0 && filtered.length === 0 && !showCreateOption && (
            <div className="px-3 py-2 text-xs text-slate-500">
              Sin coincidencias.
            </div>
          )}

          {filtered.map((sup, idx) => {
            const isSelected = sup.id === value;
            const isHighlighted = idx === highlightedIdx;
            return (
              <button
                key={sup.id}
                type="button"
                role="option"
                aria-selected={isSelected}
                onMouseEnter={() => setHighlightedIdx(idx)}
                onMouseDown={(e) => {
                  e.preventDefault();
                  void selectExisting(sup);
                }}
                className={`flex w-full items-center justify-between px-3 py-1.5 text-left text-xs ${
                  isHighlighted
                    ? "bg-slate-900 text-white"
                    : isSelected
                      ? "bg-slate-100 font-semibold text-slate-900"
                      : "text-slate-800 hover:bg-slate-50"
                }`}
              >
                <span className="truncate">{sup.name}</span>
                {isSelected && (
                  <CheckIcon
                    className={`h-3.5 w-3.5 shrink-0 ${
                      isHighlighted ? "text-white" : "text-emerald-600"
                    }`}
                  />
                )}
              </button>
            );
          })}

          {showCreateOption && (
            <button
              type="button"
              role="option"
              aria-selected={false}
              disabled={creating}
              onMouseEnter={() => setHighlightedIdx(filtered.length)}
              onMouseDown={(e) => {
                e.preventDefault();
                void handleQuickCreate(trimmedQuery);
              }}
              className={`flex w-full items-center gap-1.5 border-t border-slate-100 px-3 py-2 text-left text-xs font-semibold ${
                highlightedIdx === filtered.length
                  ? "bg-emerald-700 text-white"
                  : "text-emerald-800 hover:bg-emerald-50"
              }`}
            >
              <PlusIcon className="h-3.5 w-3.5 shrink-0" />
              <span>
                {creating
                  ? `Creando "${trimmedQuery}"...`
                  : `+ Nuevo proveedor «${trimmedQuery}»`}
              </span>
            </button>
          )}
        </div>
      )}
    </div>
  );
}
