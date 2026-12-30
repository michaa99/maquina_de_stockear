import { useState } from "react";
import {
  ArchiveBoxArrowDownIcon,
  ClockIcon,
} from "@heroicons/react/24/outline";
import { PurchaseHistoryPage } from "./PurchaseHistoryPage";
import { PurchaseReceivingPage } from "./PurchaseReceivingPage";

interface PurchasesSectionPageProps {
  onDraftStatusChanged?: () => Promise<void>;
  onGoToProduct?: (productId: string) => void;
}

type PurchasesTab = "receiving" | "history";

export function PurchasesSectionPage({
  onDraftStatusChanged,
  onGoToProduct,
}: PurchasesSectionPageProps) {
  const [activeTab, setActiveTab] = useState<PurchasesTab>("receiving");

  return (
    <div className="flex h-full flex-col overflow-y-auto p-6">
      <div className="mx-auto w-full max-w-6xl space-y-5">
        <div className="flex flex-wrap items-center justify-between gap-3 border-b border-slate-200 pb-3">
          <div>
            <h1 className="text-xl font-bold text-slate-900">Compras</h1>
            <p className="text-xs text-slate-500">
              Ingreso de mercadería con alta automática y revisión histórica de
              comprobantes
            </p>
          </div>

          <div className="inline-flex rounded-xl border border-slate-200 bg-slate-100 p-1">
            <button
              type="button"
              onClick={() => setActiveTab("receiving")}
              className={`inline-flex items-center gap-1.5 rounded-lg px-3.5 py-1.5 text-xs font-semibold transition ${
                activeTab === "receiving"
                  ? "bg-white text-slate-900 shadow-xs"
                  : "text-slate-600 hover:text-slate-900"
              }`}
            >
              <ArchiveBoxArrowDownIcon className="h-4 w-4" />
              Nuevo ingreso
            </button>
            <button
              type="button"
              onClick={() => setActiveTab("history")}
              className={`inline-flex items-center gap-1.5 rounded-lg px-3.5 py-1.5 text-xs font-semibold transition ${
                activeTab === "history"
                  ? "bg-white text-slate-900 shadow-xs"
                  : "text-slate-600 hover:text-slate-900"
              }`}
            >
              <ClockIcon className="h-4 w-4" />
              Historial
            </button>
          </div>
        </div>

        {activeTab === "receiving" ? (
          <PurchaseReceivingPage onDraftStatusChanged={onDraftStatusChanged} />
        ) : (
          <PurchaseHistoryPage onGoToProduct={onGoToProduct} />
        )}
      </div>
    </div>
  );
}
