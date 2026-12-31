import { Component, type ErrorInfo, type ReactNode } from "react";
import { invoke } from "@tauri-apps/api/core";

interface ErrorBoundaryProps {
  children: ReactNode;
}

interface ErrorBoundaryState {
  hasError: boolean;
  errorMessage: string;
}

export class ErrorBoundary extends Component<
  ErrorBoundaryProps,
  ErrorBoundaryState
> {
  state: ErrorBoundaryState = {
    hasError: false,
    errorMessage: "",
  };

  static getDerivedStateFromError(error: Error): ErrorBoundaryState {
    return {
      hasError: true,
      errorMessage: error.message || "Error inesperado de interfaz.",
    };
  }

  componentDidCatch(error: Error, info: ErrorInfo) {
    const stack = [error.stack, info.componentStack].filter(Boolean).join("\n");
    invoke("log_frontend_error", {
      message: error.message || "Unknown React error",
      stack: stack || null,
    }).catch(() => {
      // Logging must never crash recovery UI
    });
  }

  render() {
    if (this.state.hasError) {
      return (
        <div className="flex min-h-screen items-center justify-center bg-slate-50 p-6 text-slate-900">
          <div className="w-full max-w-md rounded-xl border border-slate-200 bg-white p-6 text-center shadow-sm">
            <div className="mx-auto mb-3 flex h-11 w-11 items-center justify-center rounded-xl bg-slate-900 text-sm font-bold text-white">
              MS
            </div>
            <h1 className="text-lg font-bold text-slate-900">
              Ocurrió un error inesperado en MStocker
            </h1>
            <p className="mt-2 text-xs text-slate-600">
              El detalle fue guardado en el registro local de errores. Podés
              recargar la aplicación para continuar operando.
            </p>
            {this.state.errorMessage && (
              <pre className="mt-3 max-h-28 overflow-auto rounded-lg border border-red-200 bg-red-50 p-2.5 text-left font-mono text-[11px] text-red-800">
                {this.state.errorMessage}
              </pre>
            )}
            <button
              type="button"
              onClick={() => window.location.reload()}
              className="mt-4 w-full rounded-lg bg-slate-900 px-4 py-2 text-xs font-semibold text-white hover:bg-slate-800"
            >
              Recargar aplicación
            </button>
          </div>
        </div>
      );
    }

    return this.props.children;
  }
}
