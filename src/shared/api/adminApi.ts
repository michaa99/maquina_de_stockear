import { invoke } from "@tauri-apps/api/core";

export interface AdminStatusDto {
  configured: boolean;
  unlocked: boolean;
  hasRecoveryCode: boolean;
  remainingMinutes: number;
  remainingSeconds: number;
  timeoutMinutes: number;
  lockedOutSeconds: number;
}

export interface AdminSetupResultDto {
  status: AdminStatusDto;
  recoveryCode: string;
}

export const adminApi = {
  adminStatus: () => invoke<AdminStatusDto>("admin_status"),

  adminSetPassword: (newPassword: string) =>
    invoke<AdminSetupResultDto>("admin_set_password", { newPassword }),

  adminRegenerateRecoveryCode: () =>
    invoke<AdminSetupResultDto>("admin_regenerate_recovery_code"),

  adminResetPasswordWithRecovery: (recoveryCode: string, newPassword: string) =>
    invoke<AdminSetupResultDto>("admin_reset_password_with_recovery", {
      recoveryCode,
      newPassword,
    }),

  adminChangePassword: (currentPassword: string, newPassword: string) =>
    invoke<AdminStatusDto>("admin_change_password", {
      currentPassword,
      newPassword,
    }),

  adminUnlock: (password: string) =>
    invoke<AdminStatusDto>("admin_unlock", { password }),

  adminLock: () => invoke<AdminStatusDto>("admin_lock"),
};
