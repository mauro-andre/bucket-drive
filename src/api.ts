import { invoke } from "@tauri-apps/api/core";
import type {
  AddBucketPayload,
  AppConfig,
  Bucket,
  BulkResult,
  FolderOption,
  FolderSize,
  FolderStatus,
  ListFoldersResponse,
  RcloneInfo,
  SetFolderResult,
  SettingsPayload,
} from "./types";

export const api = {
  getRcloneInfo: () => invoke<RcloneInfo>("get_rclone_info"),
  getConfig: () => invoke<AppConfig>("get_config"),
  saveSettings: (payload: SettingsPayload) => invoke<void>("save_settings", { payload }),
  listBuckets: () => invoke<Bucket[]>("list_buckets"),
  addBucket: (payload: AddBucketPayload) => invoke<Bucket>("add_bucket", { payload }),
  setBucketLocalPath: (bucketId: string, localPath: string) =>
    invoke<void>("set_bucket_local_path", { bucketId, localPath }),
  removeBucket: (bucketId: string) => invoke<void>("remove_bucket", { bucketId }),
  listFolders: (bucketId: string, subpath: string) =>
    invoke<ListFoldersResponse>("list_folders", { bucketId, subpath }),
  folderSizes: (bucketId: string, subpath: string) =>
    invoke<FolderSize[]>("folder_sizes", { bucketId, subpath }),
  setFolder: (bucketId: string, relpath: string, option: FolderOption) =>
    invoke<SetFolderResult>("set_folder", { bucketId, relpath, option }),
  setFoldersBulk: (bucketId: string, relpaths: string[], option: FolderOption) =>
    invoke<BulkResult>("set_folders_bulk", { bucketId, relpaths, option }),
  syncNow: (bucketId: string, folder: string) => invoke<void>("sync_now", { bucketId, folder }),
  getStatuses: () => invoke<FolderStatus[]>("get_statuses"),
  togglePause: () => invoke<boolean>("toggle_pause"),
  openLocal: (bucketId?: string) => invoke<void>("open_local", { bucketId: bucketId ?? null }),
};