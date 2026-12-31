import { invoke } from "@tauri-apps/api/core";

export interface AppSettingsDto {
  businessName: string | null;
  expiryAlertDays: number;
  costAlertPct: number;
  lowMarginPct: number;
  adminTimeoutMin: number;
  hasAdminPassword: boolean;
  dbPath: string;
  dbSizeBytes: number;
  catalogAvailable: boolean;
  catalogProductsCount: number;
  catalogImagesDir: string | null;
  catalogImagesCount: number;
  productsCount: number;
  activeBatchesCount: number;
  purchasesCount: number;
  salesCount: number;
}

export interface UpdateAppSettingsInput {
  businessName?: string | null;
  expiryAlertDays: number;
  costAlertPct: number;
  lowMarginPct: number;
  adminTimeoutMin?: number | null;
}

export const settingsApi = {
  settingsGet: () => invoke<AppSettingsDto>("settings_get"),

  settingsUpdate: (input: UpdateAppSettingsInput) =>
    invoke<AppSettingsDto>("settings_update", { input }),

  settingsRenameScanner: (scannerId: string, name: string) =>
    invoke<void>("settings_rename_scanner", { input: { scannerId, name } }),

  openLogsFolder: () => invoke<void>("open_logs_folder"),
};

export interface BackupTargetStatusDto {
  id: string;
  kind: "USB" | "FOLDER" | string;
  label: string;
  folderPath: string | null;
  usbMarkerId: string | null;
  usbVolumeSerial: number | null;
  lastDriveLetter: string | null;
  enabled: boolean;
  lastBackupAt: string | null;
  lastBackupFile: string | null;
  lastError: string | null;
  createdAt: string;
  connected: boolean;
  resolvedPath: string | null;
  backupCount: number;
  freeBytes: number | null;
  totalBytes: number | null;
}

export interface DetectedDriveDto {
  driveLetter: string;
  volumeLabel: string;
  driveKind: "USB" | "FIXED" | string;
  volumeSerial: number;
  freeBytes: number;
  totalBytes: number;
  alreadyRegisteredTargetId: string | null;
}

export interface SuggestedCloudFolderDto {
  label: string;
  path: string;
  alreadyRegistered: boolean;
}

export interface BackupConfigDto {
  autoEnabled: boolean;
  intervalMin: number;
  keepCount: number;
  syncImages: boolean;
  running: boolean;
  targets: BackupTargetStatusDto[];
  detectedDrives: DetectedDriveDto[];
  suggestedCloudFolders: SuggestedCloudFolderDto[];
}

export interface BackupTargetRunOutcomeDto {
  targetId: string;
  label: string;
  status: "OK" | "SKIPPED_OFFLINE" | "SKIPPED_DISABLED" | "ERROR" | string;
  fileName: string | null;
  imagesCopied: number;
  error: string | null;
}

export interface BackupRunResultDto {
  outcomes: BackupTargetRunOutcomeDto[];
  config: BackupConfigDto;
}

export const backupApi = {
  getConfig: () => invoke<BackupConfigDto>("backup_get_config"),

  updatePolicy: (input: {
    autoEnabled: boolean;
    intervalMin: number;
    keepCount: number;
    syncImages: boolean;
  }) => invoke<BackupConfigDto>("backup_update_policy", { input }),

  registerUsb: (input: { driveLetter: string; label?: string | null }) =>
    invoke<BackupConfigDto>("backup_register_usb", { input }),

  addFolder: (input: { path: string; label?: string | null }) =>
    invoke<BackupConfigDto>("backup_add_folder", { input }),

  toggleTarget: (targetId: string, enabled: boolean) =>
    invoke<BackupConfigDto>("backup_toggle_target", {
      input: { targetId, enabled },
    }),

  removeTarget: (targetId: string) =>
    invoke<BackupConfigDto>("backup_remove_target", {
      input: { targetId },
    }),

  runNow: (targetId?: string | null) =>
    invoke<BackupRunResultDto>("backup_run_now", {
      targetId: targetId ?? null,
    }),

  pickFolder: () => invoke<string | null>("backup_pick_folder"),

  openTargetFolder: (targetId: string) =>
    invoke<void>("backup_open_target_folder", { targetId }),

  listFiles: () => invoke<BackupFileEntryDto[]>("backup_list_files"),

  pickFile: () => invoke<string | null>("backup_pick_file"),

  inspectFile: (filePath: string) =>
    invoke<BackupInspectDto>("backup_inspect_file", { filePath }),

  restoreFromFile: (filePath: string, restoreImages: boolean) =>
    invoke<BackupRestoreResultDto>("backup_restore_from_file", {
      input: { filePath, restoreImages },
    }),
};

export interface BackupFileEntryDto {
  fileName: string;
  fullPath: string;
  sizeBytes: number;
  modifiedAt: string;
  targetId: string;
  targetLabel: string;
}

export interface BackupInspectDto {
  fullPath: string;
  fileName: string;
  sizeBytes: number;
  schemaVersion: number;
  productsCount: number;
  activeBatchesCount: number;
  purchasesCount: number;
  salesCount: number;
  hasImagesFolder: boolean;
  imagesCount: number;
}

export interface BackupRestoreResultDto {
  preRestoreBackupPath: string;
  imagesRestored: number;
  productsCount: number;
  activeBatchesCount: number;
  purchasesCount: number;
  salesCount: number;
}

export interface CatalogCopyImagesResultDto {
  copiedCount: number;
  totalCount: number;
  targetDir: string;
}

export const catalogApi = {
  pickImagesFolder: () =>
    invoke<string | null>("catalog_pick_images_folder"),

  linkImagesFolder: (folderPath: string) =>
    invoke<AppSettingsDto>("catalog_link_images_folder", { folderPath }),

  copyImagesFolder: (folderPath: string) =>
    invoke<CatalogCopyImagesResultDto>("catalog_copy_images_folder", {
      folderPath,
    }),
};
