export type FolderMode = "sync" | "mount";

export interface FolderSetting {
  enabled: boolean;
  mode: FolderMode;
}

export interface Bucket {
  id: string;
  name: string;
  provider: string;
  region: string;
  endpoint: string;
  bucket: string;
  localPath: string;
  folders: Record<string, FolderSetting>;
}

export interface AppConfig {
  localRoot: string;
  pollIntervalSecs: number;
  vfsCacheMaxSize: string;
  paused: boolean;
  rclonePath: string;
  buckets: Bucket[];
}

export interface FolderStatus {
  key: string;
  bucketId: string;
  folder: string;
  mode: FolderMode;
  state: "disabled" | "idle" | "syncing" | "mounted" | "starting" | "error" | "paused" | string;
  lastSync: string | null;
  lastError: string | null;
  detail: string | null;
}

export interface FolderInfo {
  name: string;
  enabled: boolean;
  mode: FolderMode;
  remoteExists: boolean;
  localExists: boolean;
  status: FolderStatus | null;
}

export interface ListFoldersResponse {
  folders: FolderInfo[];
  rootFiles: string[];
}

export interface RcloneInfo {
  found: boolean;
  path: string;
  version: string;
}

export interface AddBucketPayload {
  name: string;
  provider: string;
  region: string;
  endpoint: string;
  bucket: string;
  accessKey: string;
  secretKey: string;
  localPath: string;
}

export interface SettingsPayload {
  localRoot: string;
  pollIntervalSecs: number;
  vfsCacheMaxSize: string;
  rclonePath: string;
}