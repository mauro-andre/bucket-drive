export type FolderMode = "sync" | "mount";
export type FolderScope = "folder" | "subtree";
export type Lang = "en" | "pt-BR";

export interface FolderSetting {
  mode: FolderMode;
  scope: FolderScope;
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
  language: Lang;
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

export interface TreeNode {
  name: string;
  relpath: string;
  remoteExists: boolean;
  localExists: boolean;
  setting: FolderSetting | null;
  status: FolderStatus | null;
  coveredBy: string | null;
  coveredReason: string | null;
  hasActiveDescendants: boolean;
}

export interface ListFoldersResponse {
  nodes: TreeNode[];
  filesCount: number;
}

export interface FolderSize {
  relpath: string;
  bytes: number;
  count: number;
}

export interface SetFolderResult {
  deactivated: string[];
}

export interface BulkProblem {
  relpath: string;
  message: string;
}

export interface BulkResult {
  applied: string[];
  deactivated: string[];
  problems: BulkProblem[];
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
  language: Lang;
}

export type FolderOption = "off" | "sync-folder" | "sync-subtree" | "mount-folder" | "mount-subtree";

export function optionOf(setting: FolderSetting | null): FolderOption {
  if (!setting) return "off";
  return `${setting.mode}-${setting.scope}` as FolderOption;
}