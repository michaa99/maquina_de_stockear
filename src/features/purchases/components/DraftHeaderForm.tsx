import { useEffect, useState } from "react";
import {
  type DraftPurchaseDto,
  type SupplierDto,
  type UpdateDraftHeaderInput,
} from "../api/purchasesApi";
import { IVA_OPTIONS, type IvaBps } from "../utils/purchaseLineCost";
import { SupplierCombobox } from "./SupplierCombobox";

interface DraftHeaderFormProps {
  draft: DraftPurchaseDto;
  suppliers: SupplierDto[];
  disabled?: boolean;
  onUpdateHeader: (input: UpdateDraftHeaderInput) => Promise<void>;
  onSupplierCreated: (supplier: SupplierDto) => void;
}

export function DraftHeaderForm({
  draft,
  suppliers,
  disabled = false,
  onUpdateHeader,
  onSupplierCreated,
}: DraftHeaderFormProps) {
  const [supplierId, setSupplierId] = useState(draft.supplierId ?? "");
  const [purchaseDate, setPurchaseDate] = useState(draft.purchaseDate ?? "");
  const [defaultIvaBps, setDefaultIvaBps] = useState<IvaBps>(
    ((draft.defaultIvaBps ?? 0) as IvaBps),
  );
  const [notes, setNotes] = useState(draft.notes ?? "");

  useEffect(() => {
    setSupplierId(draft.supplierId ?? "");
    setPurchaseDate(draft.purchaseDate ?? "");
    setDefaultIvaBps((draft.defaultIvaBps ?? 0) as IvaBps);
    setNotes(draft.notes ?? "");
  }, [
    draft.id,
    draft.supplierId,
    draft.purchaseDate,
    draft.defaultIvaBps,
    draft.notes,
  ]);

  async function saveHeader(overrides?: Partial<UpdateDraftHeaderInput>) {
    const next: UpdateDraftHeaderInput = {
      supplierId:
        (overrides?.supplierId !== undefined
          ? overrides.supplierId
          : supplierId) || null,
      documentNumber: draft.documentNumber,
      purchaseDate:
        (overrides?.purchaseDate !== undefined
          ? overrides.purchaseDate
          : purchaseDate
        )?.trim() || null,
      notes:
        (overrides?.notes !== undefined ? overrides.notes : notes)?.trim() ||
        null,
      defaultIvaBps:
        overrides?.defaultIvaBps !== undefined
          ? overrides.defaultIvaBps
          : defaultIvaBps,
    };
    await onUpdateHeader(next);
  }

  return (
    <section className="rounded-xl border border-slate-200 bg-white p-4 shadow-xs">
      <div className="mb-3 flex flex-wrap items-center justify-between gap-2">
        <h2 className="text-sm font-semibold text-slate-900">
          Proveedor y fecha
        </h2>
        <span className="text-[11px] text-slate-500">
          Escribí para filtrar o crear proveedor con flechas y Enter
        </span>
      </div>

      <div className="grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-6">
        <div className="lg:col-span-2">
          <label className="block text-xs font-medium text-slate-600">
            Proveedor *
          </label>
          <SupplierCombobox
            suppliers={suppliers}
            value={supplierId}
            disabled={disabled}
            onSupplierCreated={onSupplierCreated}
            onSelect={async (nextSupplierId) => {
              setSupplierId(nextSupplierId);
              await saveHeader({ supplierId: nextSupplierId || null });
            }}
          />
        </div>

        <div className="lg:col-span-1">
          <label className="block text-xs font-medium text-slate-600">
            Fecha *
          </label>
          <input
            type="date"
            value={purchaseDate}
            disabled={disabled}
            onChange={(e) => {
              const val = e.target.value;
              setPurchaseDate(val);
              if (val) {
                void saveHeader({ purchaseDate: val });
              }
            }}
            className="mt-1 w-full rounded-lg border border-slate-300 bg-white px-3 py-2 text-xs text-slate-900 focus:border-slate-500 focus:outline-none"
          />
        </div>

        <div className="lg:col-span-1">
          <label className="block text-xs font-medium text-slate-600">
            IVA del comprobante
          </label>
          <select
            value={defaultIvaBps}
            disabled={disabled}
            onChange={(e) => {
              const next = Number(e.target.value) as IvaBps;
              setDefaultIvaBps(next);
              void saveHeader({ defaultIvaBps: next });
            }}
            className="mt-1 w-full rounded-lg border border-slate-300 bg-white px-2.5 py-2 text-xs text-slate-900 focus:border-slate-500 focus:outline-none disabled:bg-slate-100"
          >
            {IVA_OPTIONS.map((opt) => (
              <option key={opt.value} value={opt.value}>
                {opt.headerLabel}
              </option>
            ))}
          </select>
          {defaultIvaBps > 0 && (
            <p className="mt-1 text-[10px] text-amber-700">
              Se aplica a las nuevas líneas
            </p>
          )}
        </div>

        <div className="lg:col-span-2">
          <label className="block text-xs font-medium text-slate-600">
            Notas (opcional)
          </label>
          <input
            type="text"
            value={notes}
            disabled={disabled}
            onChange={(e) => setNotes(e.target.value)}
            onBlur={() => void saveHeader()}
            placeholder="Observaciones de la entrega..."
            className="mt-1 w-full rounded-lg border border-slate-300 bg-white px-3 py-2 text-xs text-slate-900 placeholder:text-slate-400 focus:border-slate-500 focus:outline-none"
          />
        </div>
      </div>
    </section>
  );
}
