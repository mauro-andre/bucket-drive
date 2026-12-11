//! Harness de mock para screenshots/dev sem backend Tauri (VITE_MOCK=1).
//! Instala um __TAURI_INTERNALS__ falso com fixtures realistas.
/* eslint-disable @typescript-eslint/no-explicit-any */

const GiB = 2 ** 30;
const MiB = 2 ** 20;
const KiB = 2 ** 10;

const SIZES: Record<string, [number, number]> = {
  ".": [56.4 * GiB, 36483],
  "gdrive-bkp": [47.01 * GiB, 31136],
  Photos: [7.43 * GiB, 3367],
  appsync: [1.21 * GiB, 1154],
  Videos: [283.6 * MiB, 1],
  "gdrive-bitcubo-bkp": [226.6 * MiB, 326],
  "bit-cubo": [106 * MiB, 159],
  Documentos: [80.6 * MiB, 100],
  "projeto ap": [49.3 * MiB, 69],
  IRPF: [9.3 * MiB, 126],
  "area-tecnica-ar-condicionado": [0.6 * MiB, 2],
  caixa: [0.6 * MiB, 4],
  "faturas-cartao": [0.5 * MiB, 4],
  Finanças: [0.5 * MiB, 6],
  Exames: [0.2 * MiB, 2],
  Deck: [0.2 * MiB, 1],
  keys: [120, 1],
  Notes: [4 * KiB, 1],
  "Documentos/2025": [30 * MiB, 40],
  "Documentos/2026": [25 * MiB, 35],
  "Documentos/contratos": [25 * MiB, 25],
};

const SETTINGS: Record<string, { mode: string; scope: string }> = {
  ".": { mode: "sync", scope: "folder" },
  Documentos: { mode: "sync", scope: "subtree" },
  Finanças: { mode: "sync", scope: "subtree" },
  IRPF: { mode: "sync", scope: "subtree" },
  Notes: { mode: "sync", scope: "subtree" },
  Photos: { mode: "mount", scope: "subtree" },
  Videos: { mode: "mount", scope: "subtree" },
};

const STATUS: Record<string, any> = {
  ".": { state: "idle", lastSync: "2026-12-10T17:31:00-03:00", detail: "sem mudanças" },
  Documentos: { state: "idle", lastSync: "2026-12-10T17:28:00-03:00", detail: "sem mudanças" },
  Finanças: { state: "idle", lastSync: "2026-12-10T17:28:00-03:00", detail: "sem mudanças" },
  IRPF: { state: "syncing", lastSync: "2026-12-10T17:20:00-03:00", detail: null },
  Notes: { state: "idle", lastSync: "2026-12-10T17:28:00-03:00", detail: "sem mudanças" },
  Photos: { state: "mounted", lastSync: null, detail: "on-demand (VFS full)" },
  Videos: { state: "mounted", lastSync: null, detail: "on-demand (VFS full)" },
};

const DIRS = Object.keys(SIZES).filter((k) => k !== "." && !k.includes("/"));
const CHILDREN: Record<string, string[]> = { Documentos: ["2025", "2026", "contratos"] };

const config = {
  localRoot: "~/BucketDrive",
  pollIntervalSecs: 300,
  vfsCacheMaxSize: "10G",
  paused: false,
  rclonePath: "",
  language: "pt-BR",
  buckets: [
    {
      id: "fixture-bucket",
      name: "Mauro Documentos",
      provider: "AWS",
      region: "sa-east-1",
      endpoint: "",
      bucket: "mauro-documentos",
      localPath: "",
      folders: Object.fromEntries(Object.entries(SETTINGS).map(([k, v]) => [k, { ...v, enabled: undefined }])),
    },
  ],
};

function node(relpath: string, name: string) {
  const setting = SETTINGS[relpath] ?? null;
  const st = STATUS[relpath];
  const covered = relpath !== "." && SETTINGS["."] && SETTINGS["."].scope === "subtree" ? "." : null;
  return {
    name,
    relpath,
    remoteExists: true,
    localExists: !!setting || relpath === "bit-cubo" || relpath === "caixa",
    setting: setting ? { mode: setting.mode, scope: setting.scope } : null,
    status: st
      ? {
          key: `fixture-bucket/${relpath}`,
          bucketId: "fixture-bucket",
          folder: relpath,
          mode: setting?.mode ?? "sync",
          state: st.state,
          lastSync: st.lastSync ?? null,
          lastError: null,
          detail: st.detail ?? null,
        }
      : null,
    coveredBy: covered,
    coveredReason: covered ? "coberto por '.' (+ subpastas)" : null,
    hasActiveDescendants: (CHILDREN[relpath] ?? []).some((c) => SETTINGS[`${relpath}/${c}`]),
  };
}

const callbacks: Record<number, any> = {};
let nextId = 1;

async function invoke(cmd: string, args: any): Promise<any> {
  switch (cmd) {
    case "get_config":
      return config;
    case "list_buckets":
      return config.buckets;
    case "get_rclone_info":
      return { found: true, path: "/usr/local/bin/rclone", version: "rclone v1.73.5" };
    case "get_statuses":
      return Object.entries(STATUS).map(([k, v]) => ({
        key: `fixture-bucket/${k}`,
        bucketId: "fixture-bucket",
        folder: k,
        mode: SETTINGS[k]?.mode ?? "sync",
        state: v.state,
        lastSync: v.lastSync ?? null,
        lastError: null,
        detail: v.detail ?? null,
      }));
    case "list_folders": {
      const sub = args?.subpath ?? "";
      const names = sub === "" ? DIRS : (CHILDREN[sub] ?? []);
      const nodes = names.map((n) => node(sub === "" ? n : `${sub}/${n}`, n));
      if (sub === "") nodes.unshift(node(".", "(raiz)"));
      return { nodes, filesCount: sub === "" ? 24 : 0 };
    }
    case "folder_sizes": {
      const sub = args?.subpath ?? "";
      const keys = sub === "" ? ["", ...DIRS] : (CHILDREN[sub] ?? []).map((c) => `${sub}/${c}`);
      return keys
        .map((k) => (k === "" ? "." : k))
        .filter((k) => SIZES[k])
        .map((k) => ({ relpath: k, bytes: Math.round(SIZES[k][0]), count: SIZES[k][1] }));
    }
    case "set_folder":
    case "set_folders_bulk":
      return { deactivated: [], applied: args?.relpaths ?? [args?.relpath], problems: [] };
    case "sync_now":
    case "save_settings":
    case "set_bucket_local_path":
    case "open_local":
      return null;
    case "toggle_pause":
      config.paused = !config.paused;
      return config.paused;
    case "plugin:event|listen": {
      const id = nextId++;
      callbacks[id] = args.handler;
      return id;
    }
    case "plugin:event|unlisten":
      delete callbacks[args?.eventId ?? args?.id];
      return null;
    case "plugin:dialog|open":
      return "/var/home/mauro/Documentos";
    case "plugin:app|version":
      return "0.0.2";
    default:
      console.warn("[mock] comando não mockado:", cmd);
      return null;
  }
}

(window as any).__TAURI_INTERNALS__ = {
  invoke,
  transformCallback: (cb: any) => {
    const id = nextId++;
    callbacks[id] = cb;
    return id;
  },
  unregisterCallback: (id: number) => {
    delete callbacks[id];
  },
  metadata: { currentWebview: { label: "main" }, currentWindow: { label: "main" } },
};

console.info("[mock] Tauri internals mockados (VITE_MOCK=1)");

export {};