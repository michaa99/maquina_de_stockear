import { useEffect, useState } from "react";
import { formatCents, formatQty } from "../../api/tauri";
import { formatUtcToLocalDateTime } from "../../features/inventory/utils/inventoryFormat";
import {
  salesApi,
  type SaleFullDetailDto,
} from "../../features/sales/api/salesApi";
import { shortSaleId } from "../../features/sales/utils/salesFormat";
import {
  PRINT_RECEIPT_EVENT,
  type PrintReceiptPayload,
} from "../utils/printReceipt";

interface ReceiptPrintOverlayProps {
  businessName: string | null;
}

export function ReceiptPrintOverlay({
  businessName,
}: ReceiptPrintOverlayProps) {
  const [sale, setSale] = useState<SaleFullDetailDto | null>(null);

  useEffect(() => {
    let active = true;

    const handlePrintRequest = (ev: Event) => {
      const payload = (ev as CustomEvent<PrintReceiptPayload>).detail;
      if (!payload) return;

      if (payload.detail) {
        setSale(payload.detail);
        return;
      }

      if (payload.saleId) {
        salesApi
          .salesGetDetail(payload.saleId)
          .then((loaded) => {
            if (active) setSale(loaded);
          })
          .catch(() => {
            // Silently ignore if sale could not be loaded for printing
          });
      }
    };

    window.addEventListener(PRINT_RECEIPT_EVENT, handlePrintRequest);
    return () => {
      active = false;
      window.removeEventListener(PRINT_RECEIPT_EVENT, handlePrintRequest);
    };
  }, []);

  useEffect(() => {
    if (!sale) return;

    const cleanup = () => setSale(null);
    window.addEventListener("afterprint", cleanup, { once: true });

    let raf2 = 0;
    const raf1 = window.requestAnimationFrame(() => {
      raf2 = window.requestAnimationFrame(() => {
        window.print();
      });
    });

    const fallback = window.setTimeout(cleanup, 5_000);

    return () => {
      window.cancelAnimationFrame(raf1);
      window.cancelAnimationFrame(raf2);
      window.clearTimeout(fallback);
      window.removeEventListener("afterprint", cleanup);
    };
  }, [sale]);

  if (!sale) {
    return <div id="sale-receipt-print-root" aria-hidden="true" />;
  }

  return (
    <div id="sale-receipt-print-root">
      <div className="text-center">
        <p className="text-[14px] font-bold uppercase">
          {businessName || "MStocker"}
        </p>
        <p className="font-bold">COMPROBANTE NO FISCAL</p>
        <p className="text-[10px]">Documento no válido como factura</p>
      </div>

      <hr className="my-2 border-dashed border-black" />

      <div className="space-y-0.5 text-[10px]">
        <p>
          Comprobante: <strong>#{shortSaleId(sale.id)}</strong>
        </p>
        <p>Fecha: {formatUtcToLocalDateTime(sale.createdAt)}</p>
        <p>Caja: {sale.scannerName}</p>
        {sale.status === "CANCELLED" && (
          <p className="pt-1 text-center font-bold">*** VENTA ANULADA ***</p>
        )}
      </div>

      <hr className="my-2 border-dashed border-black" />

      <div className="space-y-1.5">
        {sale.items.map((item) => {
          const isPack = item.unitScale <= 1 && item.unitsPerPack > 1;
          const label = isPack
            ? `${item.productName} (${item.presentationName})`
            : item.productName;
          const qtyLabel = isPack
            ? `${item.packCount} × ${formatCents(item.chargedPriceCents)}`
            : `${formatQty(item.quantity, item.unitScale, item.unitSymbol)} × ${formatCents(item.chargedPriceCents)}`;
          return (
            <div key={item.id}>
              <p className="font-semibold">{label}</p>
              <div className="flex justify-between gap-2">
                <span>{qtyLabel}</span>
                <span>{formatCents(item.subtotalCents)}</span>
              </div>
            </div>
          );
        })}
      </div>

      <hr className="my-2 border-dashed border-black" />

      <div className="space-y-0.5">
        <div className="flex justify-between text-[13px] font-bold">
          <span>TOTAL</span>
          <span>{formatCents(sale.totalCents)}</span>
        </div>
        {sale.refundedCents > 0 && (
          <>
            <div className="flex justify-between text-[10px]">
              <span>Reintegrado</span>
              <span>-{formatCents(sale.refundedCents)}</span>
            </div>
            <div className="flex justify-between text-[12px] font-bold">
              <span>NETO</span>
              <span>{formatCents(sale.netTotalCents)}</span>
            </div>
          </>
        )}
      </div>

      <hr className="my-2 border-dashed border-black" />

      <p className="text-center text-[10px]">Gracias por su compra</p>
    </div>
  );
}
