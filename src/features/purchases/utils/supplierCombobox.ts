import { extractAppError, type SupplierDto } from "../api/purchasesApi";

export function normalizeSupplierName(raw: string): string {
  return raw
    .trim()
    .replace(/\s+/g, " ")
    .normalize("NFD")
    .replace(/[\u0300-\u036f]/g, "")
    .toLowerCase();
}

export interface SupplierFilterResult {
  filtered: SupplierDto[];
  exactMatch: SupplierDto | null;
  showCreateOption: boolean;
  trimmedQuery: string;
}

export function filterSuppliers(
  suppliers: SupplierDto[],
  query: string,
): SupplierFilterResult {
  const trimmedQuery = query.trim().replace(/\s+/g, " ");
  const normQuery = normalizeSupplierName(trimmedQuery);
  const filtered =
    normQuery === ""
      ? suppliers
      : suppliers.filter((s) =>
          normalizeSupplierName(s.name).includes(normQuery),
        );
  const exactMatch =
    normQuery === ""
      ? null
      : (suppliers.find((s) => normalizeSupplierName(s.name) === normQuery) ??
        null);

  return {
    filtered,
    exactMatch,
    showCreateOption: trimmedQuery.length > 0 && exactMatch === null,
    trimmedQuery,
  };
}

export interface DuplicateSupplierMatch {
  id: string | null;
  name: string;
}

export function resolveDuplicateSupplierFromError(
  err: unknown,
  suppliers: SupplierDto[],
  attemptedName: string,
): DuplicateSupplierMatch | null {
  const parsed = extractAppError(err);
  if (parsed.code !== "SUPPLIER_DUPLICATE") {
    return null;
  }

  const detailId =
    typeof parsed.details?.existingSupplierId === "string" &&
    parsed.details.existingSupplierId.trim() !== ""
      ? parsed.details.existingSupplierId
      : null;
  const detailName =
    typeof parsed.details?.existingSupplierName === "string" &&
    parsed.details.existingSupplierName.trim() !== ""
      ? parsed.details.existingSupplierName
      : null;

  const targetNorm = normalizeSupplierName(detailName ?? attemptedName);
  const localMatch =
    (detailId ? suppliers.find((s) => s.id === detailId) : undefined) ??
    suppliers.find((s) => normalizeSupplierName(s.name) === targetNorm);

  if (localMatch) {
    return { id: localMatch.id, name: localMatch.name };
  }

  return {
    id: detailId,
    name: detailName ?? attemptedName.trim().replace(/\s+/g, " "),
  };
}

export async function createAndSelectSupplier(params: {
  name: string;
  createSupplier: (cleanName: string) => Promise<SupplierDto>;
  onCreated: (supplier: SupplierDto) => void;
  onSelect: (supplierId: string) => Promise<void> | void;
}): Promise<SupplierDto> {
  const cleanName = params.name.trim().replace(/\s+/g, " ");
  const created = await params.createSupplier(cleanName);
  params.onCreated(created);
  await params.onSelect(created.id);
  return created;
}
