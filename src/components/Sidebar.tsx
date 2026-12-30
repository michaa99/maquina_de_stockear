import type { ComponentType, SVGProps } from "react";
import {
  ArchiveBoxIcon,
  ChartBarIcon,
  ClipboardDocumentListIcon,
  Cog6ToothIcon,
  CubeIcon,
  HomeIcon,
  LockClosedIcon,
  ShoppingBagIcon,
} from "@heroicons/react/24/outline";
import type { NavSection } from "../types/domain";

interface SidebarProps {
  activeSection: NavSection;
  onSelect: (section: NavSection) => void;
  businessName: string | null;
}

interface NavItem {
  id: NavSection;
  label: string;
  icon: ComponentType<SVGProps<SVGSVGElement>>;
  locked?: boolean;
}

const NAV_ITEMS: NavItem[] = [
  { id: "inicio", label: "Inicio", icon: HomeIcon },
  { id: "productos", label: "Productos", icon: CubeIcon },
  { id: "inventario", label: "Inventario", icon: ArchiveBoxIcon },
  { id: "compras", label: "Compras", icon: ShoppingBagIcon },
  { id: "ventas", label: "Ventas", icon: ClipboardDocumentListIcon },
  { id: "finanzas", label: "Finanzas", icon: ChartBarIcon, locked: true },
  { id: "configuracion", label: "Configuración", icon: Cog6ToothIcon },
];

export function Sidebar({
  activeSection,
  onSelect,
  businessName,
}: SidebarProps) {
  return (
    <aside className="flex w-60 shrink-0 flex-col border-r border-slate-200 bg-white">
      <div className="border-b border-slate-200 px-4 py-4">
        <div className="flex items-center gap-2.5">
          <div className="flex h-9 w-9 items-center justify-center rounded-lg bg-slate-900 text-sm font-bold text-white">
            MS
          </div>
          <div className="min-w-0">
            <p className="truncate text-sm font-semibold text-slate-900">
              {businessName || "Máquina de Stockear"}
            </p>
            <p className="text-xs text-slate-500">Stock &amp; Caja Offline</p>
          </div>
        </div>
      </div>

      <nav className="flex-1 space-y-1 p-3" aria-label="Navegación principal">
        {NAV_ITEMS.map((item) => {
          const Icon = item.icon;
          const isActive = activeSection === item.id;
          return (
            <button
              key={item.id}
              type="button"
              onClick={() => onSelect(item.id)}
              className={`flex w-full items-center justify-between rounded-lg px-3 py-2.5 text-left text-sm font-medium transition-colors ${
                isActive
                  ? "bg-slate-900 text-white shadow-xs"
                  : "text-slate-700 hover:bg-slate-100 hover:text-slate-900"
              }`}
            >
              <span className="flex items-center gap-2.5">
                <Icon
                  className={`h-5 w-5 shrink-0 ${
                    isActive ? "text-white" : "text-slate-500"
                  }`}
                />
                <span>{item.label}</span>
              </span>
              {item.locked && (
                <LockClosedIcon
                  className={`h-4 w-4 shrink-0 ${
                    isActive ? "text-slate-300" : "text-slate-400"
                  }`}
                  title="Requiere clave de administrador"
                />
              )}
            </button>
          );
        })}
      </nav>

      <div className="border-t border-slate-200 px-4 py-3 text-xs text-slate-500">
        Base local SQLite · Offline
      </div>
    </aside>
  );
}
