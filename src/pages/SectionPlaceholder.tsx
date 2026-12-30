import { LockClosedIcon } from "@heroicons/react/24/outline";
import type { NavSection } from "../types/domain";

interface SectionPlaceholderProps {
  section: Exclude<NavSection, "inicio">;
}

const SECTION_DETAILS: Record<
  Exclude<NavSection, "inicio">,
  { title: string; description: string; locked?: boolean }
> = {
  productos: {
    title: "Productos",
    description:
      "ABM de productos, categorías, códigos de barras/SKU, unidades de medida e historial de precios.",
  },
  inventario: {
    title: "Inventario",
    description:
      "Stock actual por lote, alertas de stock mínimo, ajustes manuales y toma de inventario físico.",
  },
  compras: {
    title: "Compras y Proveedores",
    description:
      "Carga de remitos/facturas, alta de lotes con vencimiento y administración de proveedores.",
  },
  ventas: {
    title: "Ventas",
    description:
      "Historial completo de ventas con filtros por fecha, scanner y estado, detalle por lote y devoluciones.",
  },
  finanzas: {
    title: "Finanzas",
    description:
      "Sección protegida con clave de administrador (Argon2): facturación, costo real por lote, márgenes y mermas.",
    locked: true,
  },
  configuracion: {
    title: "Configuración",
    description:
      "Nombre del negocio, clave de administrador, plazo de vencimientos y gestión de scanners.",
  },
};

export function SectionPlaceholder({ section }: SectionPlaceholderProps) {
  const info = SECTION_DETAILS[section];

  return (
    <div className="flex h-full items-center justify-center p-8">
      <div className="max-w-md rounded-xl border border-slate-200 bg-white p-8 text-center shadow-xs">
        {info.locked && (
          <div className="mx-auto mb-3 flex h-11 w-11 items-center justify-center rounded-full bg-slate-100 text-slate-700">
            <LockClosedIcon className="h-5 w-5" />
          </div>
        )}
        <h1 className="text-lg font-bold text-slate-900">{info.title}</h1>
        <p className="mt-2 text-sm text-slate-600">{info.description}</p>
        <p className="mt-4 inline-block rounded-full bg-slate-100 px-3 py-1 text-xs font-medium text-slate-600">
          Próximo módulo a implementar
        </p>
      </div>
    </div>
  );
}
