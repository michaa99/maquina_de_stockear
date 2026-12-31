import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  ArchiveBoxArrowDownIcon,
  LockClosedIcon,
  LockOpenIcon,
} from "@heroicons/react/24/outline";
import { api } from "./api/tauri";
import { AdminAuthModal } from "./components/AdminAuthModal";
import { Sidebar } from "./components/Sidebar";
import { FinancePage } from "./features/finance/pages/FinancePage";
import { InventorySectionPage } from "./features/inventory/pages/InventorySectionPage";
import { ProductsPage } from "./features/products/pages/ProductsPage";
import { purchasesApi } from "./features/purchases/api/purchasesApi";
import { PurchasesSectionPage } from "./features/purchases/pages/PurchasesSectionPage";
import { SalesPage } from "./features/sales/pages/SalesPage";
import { SettingsPage } from "./features/settings/pages/SettingsPage";
import { HomePage } from "./pages/HomePage";
import { SectionPlaceholder } from "./pages/SectionPlaceholder";
import { ConfirmDialog } from "./shared/components/ConfirmDialog";
import { ReceiptPrintOverlay } from "./shared/components/ReceiptPrintOverlay";
import { AdminProvider, useAdmin } from "./shared/context/AdminContext";
import type { AppConfigSummary, NavSection } from "./types/domain";

const SECTION_LABELS: Record<NavSection, string> = {
  inicio: "Inicio",
  productos: "Productos",
  inventario: "Inventario",
  compras: "Compras",
  ventas: "Ventas",
  finanzas: "Finanzas",
  configuracion: "Configuración",
};

function AppShell() {
  const [activeSection, setActiveSection] = useState<NavSection>("inicio");
  const [targetProductId, setTargetProductId] = useState<string | null>(null);
  const [pendingDraftCount, setPendingDraftCount] = useState(0);
  const [pendingCloseItems, setPendingCloseItems] = useState<number | null>(
    null,
  );
  const [config, setConfig] = useState<AppConfigSummary>({
    businessName: null,
    expiryAlertDays: 14,
    hasAdminPassword: false,
  });
  const { status: adminStatus, openAdminModal, lock } = useAdmin();

  const loadConfig = useCallback(async () => {
    try {
      const summary = await api.getAppConfigSummary();
      setConfig(summary);
    } catch {
      // Keep safe defaults if config cannot be fetched yet
    }
  }, []);

  const refreshPendingDraft = useCallback(async () => {
    try {
      const open = await purchasesApi.draftPeekOpen();
      setPendingDraftCount(open?.items.length ?? 0);
    } catch {
      setPendingDraftCount(0);
    }
  }, []);

  useEffect(() => {
    void loadConfig();
    void refreshPendingDraft();
  }, [loadConfig, refreshPendingDraft]);

  useEffect(() => {
    const unlisten = listen<{ activeItems: number }>(
      "app-close-requested",
      (event) => {
        setPendingCloseItems(event.payload.activeItems);
      },
    );
    return () => {
      void unlisten.then((fn) => fn());
    };
  }, []);

  return (
    <>
      <div
        id="app-shell-root"
        className="flex h-screen overflow-hidden bg-slate-50 text-slate-900"
      >
      <Sidebar
        activeSection={activeSection}
        onSelect={setActiveSection}
        businessName={config.businessName}
      />

      <main className="flex min-w-0 flex-1 flex-col overflow-hidden">
        <header className="flex items-center justify-between gap-3 border-b border-slate-200 bg-white px-6 py-2">
          <div className="text-xs font-medium text-slate-500">
            Sección:{" "}
            <strong className="text-slate-800">
              {SECTION_LABELS[activeSection]}
            </strong>
          </div>

          <div className="flex items-center gap-2">
            {adminStatus.unlocked ? (
              <>
                <button
                  type="button"
                  onClick={() => openAdminModal("auto")}
                  title="Modo administrador activo (clic para gestionar o cambiar clave)"
                  className="inline-flex items-center gap-1.5 rounded-lg border border-emerald-300 bg-emerald-50 px-2.5 py-1 text-xs font-semibold text-emerald-800 hover:bg-emerald-100"
                >
                  <LockOpenIcon className="h-3.5 w-3.5 text-emerald-700" />
                  <span>
                    Admin activo · {adminStatus.remainingMinutes} min
                  </span>
                </button>
                <button
                  type="button"
                  onClick={() => void lock()}
                  className="rounded-lg border border-slate-300 bg-white px-2.5 py-1 text-xs font-medium text-slate-700 hover:bg-slate-100"
                >
                  Bloquear
                </button>
              </>
            ) : (
              <button
                type="button"
                onClick={() => openAdminModal("auto")}
                title={
                  adminStatus.configured
                    ? "Ingresar clave de administrador"
                    : "Configurar clave de administrador"
                }
                className="inline-flex items-center gap-1.5 rounded-lg border border-slate-300 bg-white px-2.5 py-1 text-xs font-medium text-slate-700 hover:bg-slate-100"
              >
                <LockClosedIcon className="h-3.5 w-3.5 text-slate-500" />
                <span>
                  {adminStatus.configured
                    ? "Modo administrador"
                    : "Configurar clave admin"}
                </span>
              </button>
            )}
          </div>
        </header>

        {pendingDraftCount > 0 && activeSection !== "compras" && (
          <div className="flex flex-wrap items-center justify-between gap-2 border-b border-amber-200 bg-amber-50 px-6 py-2.5 text-xs">
            <div className="flex items-center gap-2 font-medium text-amber-900">
              <ArchiveBoxArrowDownIcon className="h-4 w-4 text-amber-700" />
              <span>
                Tenés un ingreso de mercadería pendiente ({pendingDraftCount}{" "}
                {pendingDraftCount === 1 ? "línea" : "líneas"}).
              </span>
            </div>
            <button
              type="button"
              onClick={() => setActiveSection("compras")}
              className="rounded-md bg-amber-900 px-3 py-1 font-semibold text-white hover:bg-amber-800"
            >
              Continuar ingreso
            </button>
          </div>
        )}

        <div className="min-h-0 flex-1 overflow-hidden">
          {activeSection === "inicio" ? (
            <HomePage
              config={config}
              onConfigUpdated={loadConfig}
              onGoToAllSales={() => setActiveSection("ventas")}
            />
          ) : activeSection === "compras" ? (
            <PurchasesSectionPage
              onDraftStatusChanged={refreshPendingDraft}
              onGoToProduct={(productId) => {
                setTargetProductId(productId);
                setActiveSection("productos");
              }}
            />
          ) : activeSection === "inventario" ? (
            <InventorySectionPage
              onGoToProduct={(productId) => {
                setTargetProductId(productId);
                setActiveSection("productos");
              }}
            />
          ) : activeSection === "ventas" ? (
            <SalesPage
              onGoToProduct={(productId) => {
                setTargetProductId(productId);
                setActiveSection("productos");
              }}
            />
          ) : activeSection === "finanzas" ? (
            <FinancePage
              onGoToProduct={(productId) => {
                setTargetProductId(productId);
                setActiveSection("productos");
              }}
            />
          ) : activeSection === "configuracion" ? (
            <SettingsPage onConfigUpdated={loadConfig} />
          ) : activeSection === "productos" ? (
            <ProductsPage
              initialProductId={targetProductId}
              onInitialProductHandled={() => setTargetProductId(null)}
            />
          ) : (
            <SectionPlaceholder section={activeSection} />
          )}
        </div>
      </main>

      <AdminAuthModal />

      <ConfirmDialog
        open={pendingCloseItems !== null}
        variant="warning"
        confirmTone="danger"
        title="¿Salir con ventas sin cobrar?"
        description={
          pendingCloseItems !== null
            ? `Hay ${pendingCloseItems} ${pendingCloseItems === 1 ? "producto cargado" : "productos cargados"} en carritos activos. Si cerrás MStocker ahora, esos carritos se perderán.`
            : ""
        }
        cancelLabel="Seguir en MStocker"
        confirmLabel="Salir igual"
        onCancel={() => setPendingCloseItems(null)}
        onConfirm={() => {
          setPendingCloseItems(null);
          void invoke("confirm_close_app");
        }}
      />
      </div>

      <ReceiptPrintOverlay businessName={config.businessName} />
    </>
  );
}

export function App() {
  return (
    <AdminProvider>
      <AppShell />
    </AdminProvider>
  );
}

export default App;
