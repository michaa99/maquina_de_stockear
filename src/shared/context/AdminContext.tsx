import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useState,
  type ReactNode,
} from "react";
import { adminApi, type AdminStatusDto } from "../api/adminApi";

export type AdminModalMode = "auto" | "change";

interface AdminContextValue {
  status: AdminStatusDto;
  loading: boolean;
  refreshStatus: () => Promise<AdminStatusDto | null>;
  setPassword: (newPassword: string) => Promise<AdminStatusDto>;
  changePassword: (
    currentPassword: string,
    newPassword: string,
  ) => Promise<AdminStatusDto>;
  unlock: (password: string) => Promise<AdminStatusDto>;
  lock: () => Promise<void>;
  modalOpen: boolean;
  modalMode: AdminModalMode;
  openAdminModal: (mode?: AdminModalMode) => void;
  closeAdminModal: () => void;
}

const DEFAULT_STATUS: AdminStatusDto = {
  configured: false,
  unlocked: false,
  remainingMinutes: 0,
  remainingSeconds: 0,
  timeoutMinutes: 10,
  lockedOutSeconds: 0,
};

const AdminContext = createContext<AdminContextValue | null>(null);

export function AdminProvider({ children }: { children: ReactNode }) {
  const [status, setStatus] = useState<AdminStatusDto>(DEFAULT_STATUS);
  const [loading, setLoading] = useState(true);
  const [modalOpen, setModalOpen] = useState(false);
  const [modalMode, setModalMode] = useState<AdminModalMode>("auto");

  const refreshStatus = useCallback(async () => {
    try {
      const next = await adminApi.adminStatus();
      setStatus(next);
      return next;
    } catch {
      return null;
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void refreshStatus();
  }, [refreshStatus]);

  // Poll every 15s while unlocked (or counting down lockout) so expiration hides protected UI immediately.
  useEffect(() => {
    if (!status.unlocked && status.lockedOutSeconds <= 0) return;
    const intervalMs = status.unlocked ? 15_000 : 1_000;
    const id = window.setInterval(() => {
      void refreshStatus();
    }, intervalMs);
    return () => window.clearInterval(id);
  }, [status.unlocked, status.lockedOutSeconds, refreshStatus]);

  const setPassword = useCallback(async (newPassword: string) => {
    const next = await adminApi.adminSetPassword(newPassword);
    setStatus(next);
    return next;
  }, []);

  const changePassword = useCallback(
    async (currentPassword: string, newPassword: string) => {
      const next = await adminApi.adminChangePassword(
        currentPassword,
        newPassword,
      );
      setStatus(next);
      return next;
    },
    [],
  );

  const unlock = useCallback(async (password: string) => {
    const next = await adminApi.adminUnlock(password);
    setStatus(next);
    return next;
  }, []);

  const lock = useCallback(async () => {
    const next = await adminApi.adminLock();
    setStatus(next);
  }, []);

  const openAdminModal = useCallback(
    (mode: AdminModalMode = "auto") => {
      void refreshStatus();
      setModalMode(mode);
      setModalOpen(true);
    },
    [refreshStatus],
  );

  const closeAdminModal = useCallback(() => {
    setModalOpen(false);
  }, []);

  const value = useMemo<AdminContextValue>(
    () => ({
      status,
      loading,
      refreshStatus,
      setPassword,
      changePassword,
      unlock,
      lock,
      modalOpen,
      modalMode,
      openAdminModal,
      closeAdminModal,
    }),
    [
      status,
      loading,
      refreshStatus,
      setPassword,
      changePassword,
      unlock,
      lock,
      modalOpen,
      modalMode,
      openAdminModal,
      closeAdminModal,
    ],
  );

  return (
    <AdminContext.Provider value={value}>{children}</AdminContext.Provider>
  );
}

export function useAdmin(): AdminContextValue {
  const ctx = useContext(AdminContext);
  if (!ctx) {
    throw new Error("useAdmin debe usarse dentro de AdminProvider.");
  }
  return ctx;
}
