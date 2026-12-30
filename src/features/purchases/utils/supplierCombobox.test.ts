import { describe, expect, it, vi } from "vitest";
import type { SupplierDto } from "../api/purchasesApi";
import {
  createAndSelectSupplier,
  filterSuppliers,
  normalizeSupplierName,
  resolveDuplicateSupplierFromError,
} from "./supplierCombobox";

const SAMPLE_SUPPLIERS: SupplierDto[] = [
  {
    id: "sup-1",
    name: "Distribuidora Córdoba",
    phone: null,
    notes: null,
    isSystem: false,
    createdAt: "2026-01-01T00:00:00Z",
  },
  {
    id: "sup-2",
    name: "Stock inicial",
    phone: null,
    notes: null,
    isSystem: false,
    createdAt: "2026-01-01T00:00:00Z",
  },
];

describe("supplierCombobox helpers", () => {
  it("normalizes case, accents, and extra whitespace and filters matches", () => {
    expect(normalizeSupplierName("  Distribuidora   CÓRDOBA  ")).toBe(
      "distribuidora cordoba",
    );

    const match = filterSuppliers(SAMPLE_SUPPLIERS, "  cordoba ");
    expect(match.filtered.map((s) => s.id)).toEqual(["sup-1"]);
    expect(match.exactMatch).toBeNull();
    expect(match.showCreateOption).toBe(true);

    const exact = filterSuppliers(SAMPLE_SUPPLIERS, "  distribuidora   CORDOBA ");
    expect(exact.exactMatch?.id).toBe("sup-1");
    expect(exact.showCreateOption).toBe(false);
  });

  it("shows create option and selects created supplier when there are 0 suppliers", async () => {
    const emptyRes = filterSuppliers([], "  Mayorista   Sur ");
    expect(emptyRes.filtered).toEqual([]);
    expect(emptyRes.showCreateOption).toBe(true);
    expect(emptyRes.trimmedQuery).toBe("Mayorista Sur");

    const createdDto: SupplierDto = {
      id: "sup-new-1",
      name: "Mayorista Sur",
      phone: null,
      notes: null,
      isSystem: false,
      createdAt: "2026-01-02T00:00:00Z",
    };
    const createSupplier = vi.fn().mockResolvedValue(createdDto);
    const onCreated = vi.fn();
    const onSelect = vi.fn().mockResolvedValue(undefined);

    const result = await createAndSelectSupplier({
      name: "  Mayorista   Sur ",
      createSupplier,
      onCreated,
      onSelect,
    });

    expect(createSupplier).toHaveBeenCalledWith("Mayorista Sur");
    expect(onCreated).toHaveBeenCalledWith(createdDto);
    expect(onSelect).toHaveBeenCalledWith("sup-new-1");
    expect(result.id).toBe("sup-new-1");
  });

  it("creates and leaves selected a new supplier when others already exist, and resolves SUPPLIER_DUPLICATE", async () => {
    const createdDto: SupplierDto = {
      id: "sup-3",
      name: "Lácteos del Valle",
      phone: null,
      notes: null,
      isSystem: false,
      createdAt: "2026-01-02T00:00:00Z",
    };
    const onCreated = vi.fn();
    const onSelect = vi.fn();

    await createAndSelectSupplier({
      name: "Lácteos del Valle",
      createSupplier: async () => createdDto,
      onCreated,
      onSelect,
    });
    expect(onCreated).toHaveBeenCalledWith(createdDto);
    expect(onSelect).toHaveBeenCalledWith("sup-3");

    const dup = resolveDuplicateSupplierFromError(
      {
        code: "SUPPLIER_DUPLICATE",
        message: "Ya existe ese proveedor",
        details: {
          existingSupplierId: "sup-1",
          existingSupplierName: "Distribuidora Córdoba",
        },
      },
      SAMPLE_SUPPLIERS,
      "distribuidora cordoba",
    );
    expect(dup).toEqual({
      id: "sup-1",
      name: "Distribuidora Córdoba",
    });
  });
});
