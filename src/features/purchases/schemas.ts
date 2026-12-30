import { z } from "zod";

export const supplierSchema = z.object({
  name: z
    .string()
    .trim()
    .min(1, "El nombre del proveedor es obligatorio.")
    .max(120, "El nombre es demasiado largo."),
  phone: z.string().trim().max(60).optional(),
  notes: z.string().trim().max(400).optional(),
});

export const draftHeaderSchema = z.object({
  supplierId: z.string().min(1, "Seleccioná un proveedor."),
  purchaseDate: z
    .string()
    .regex(/^\d{4}-\d{2}-\d{2}$/, "Ingresá una fecha válida (YYYY-MM-DD)."),
  notes: z.string().trim().max(500).optional(),
});

export const newPresentationSchema = z.object({
  id: z.string().nullable().optional(),
  name: z
    .string()
    .trim()
    .min(1, "El nombre de la presentación es obligatorio.")
    .max(80, "El nombre es demasiado largo."),
  unitsPerPack: z
    .number()
    .int("La cantidad por presentación debe ser entera.")
    .min(2, "Una presentación adicional debe tener al menos 2 unidades."),
  barcode: z.string().trim().max(64).nullable().optional(),
  salePriceCents: z
    .number()
    .int()
    .min(0, "El precio de venta no puede ser negativo."),
  productBarcode: z.string().trim().max(64).nullable().optional(),
});

export const newProductSchema = z.object({
  name: z
    .string()
    .trim()
    .min(1, "El nombre del producto es obligatorio.")
    .max(160, "El nombre es demasiado largo."),
  unitId: z.string().min(1, "Seleccioná una unidad."),
  isPerishable: z.boolean(),
  baseSalePriceCents: z
    .number()
    .int()
    .min(0, "El precio de venta no puede ser negativo."),
  imageSourcePath: z.string().nullable().optional(),
});
