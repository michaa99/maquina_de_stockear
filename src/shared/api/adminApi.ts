import { invoke } from "@tauri-apps/api/core";

export interface AdminStatusDto {
  configured: boolean;
  unlocked: boolean;
  remainingMinutes: number;
  remainingSeconds: number;
  timeoutMinutes: number;
  lockedOutSeconds: number;
}

export const adminApi = {
  adminStatus: () => invoke<AdminStatusDto>("admin_status"),

  adminSetPassword: (newPassword: string) =>
    invoke<AdminStatusDto>("admin_set_password", { newPassword }),

  adminChangePassword: (currentPassword: string, newPassword: string) =>
    invoke<AdminStatusDto>("admin_change_password", {
      currentPassword,
      newPassword,
    }),

  adminUnlock: (password: string) =>
    invoke<AdminStatusDto>("admin_unlock", { password }),

  adminLock: () => invoke<AdminStatusDto>("admin_lock"),
};
