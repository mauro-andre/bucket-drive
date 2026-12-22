import { useCallback, useEffect, useMemo, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { api } from "./api";
import { I18nProvider, useT } from "./i18n";
import type { AppConfig, Bucket, FolderStatus, Lang, RcloneInfo } from "./types";
import BucketForm from "./components/BucketForm";
import FolderBrowser from "./components/FolderBrowser";
import SettingsModal from "./components/SettingsModal";

function bucketCounts(bucketId: string, statuses: Record<string, FolderStatus>) {
  const list = Object.values(statuses).filter((s) => s.bucketId === bucketId);
  return {
    errs: list.filter((s) => s.state === "error").length,
    active: list.filter((s) => s.state === "syncing" || s.state === "mounted").length,
  };
}

function Shell({ onLang }: { onLang: (l: Lang) => void }) {
  const t = useT();
  const [config, setConfig] = useState<AppConfig | null>(null);
  const [buckets, setBuckets] = useState<Bucket[]>([]);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [statuses, setStatuses] = useState<Record<string, FolderStatus>>({});
  const [rclone, setRclone] = useState<RcloneInfo | null>(null);
  const [showAdd, setShowAdd] = useState(false);
  const [showSettings, setShowSettings] = useState(false);

  const reload = useCallback(async () => {
    const [cfg, bs, st, rc] = await Promise.all([
      api.getConfig(),
      api.listBuckets(),
      api.getStatuses(),
      api.getRcloneInfo(),
    ]);
    setConfig(cfg);
    setBuckets(bs);
    setRclone(rc);
    setStatuses(Object.fromEntries(st.map((s) => [s.key, s])));
    setSelectedId((cur) => cur ?? bs[0]?.id ?? null);
    onLang(cfg.language);
  }, [onLang]);

  useEffect(() => {
    reload();
    const un = listen<FolderStatus[]>("statuses", (e) => {
      setStatuses(Object.fromEntries(e.payload.map((s) => [s.key, s])));
    });
    return () => {
      un.then((f) => f());
    };
  }, [reload]);

  const selected = buckets.find((b) => b.id === selectedId) ?? null;

  const global = useMemo(() => {
    const list = Object.values(statuses);
    if (list.some((s) => s.state === "error")) return { label: t("globalError"), cls: "text-red-400" };
    if (config?.paused) return { label: t("globalPaused"), cls: "text-amber-400" };
    if (list.some((s) => s.state === "syncing" || s.state === "starting"))
      return { label: t("globalSyncing"), cls: "text-blue-400" };
    return { label: t("globalIdle"), cls: "text-emerald-400" };
  }, [statuses, config?.paused, t]);

  async function togglePause() {
    await api.togglePause();
    setConfig((c) => (c ? { ...c, paused: !c.paused } : c));
  }

  async function removeBucket(b: Bucket) {
    if (!window.confirm(t("removeBucketConfirm", { name: b.name }))) return;
    await api.removeBucket(b.id);
    if (selectedId === b.id) setSelectedId(null);
    reload();
  }

  return (
    <div className="flex h-screen flex-col bg-zinc-950 text-zinc-100">
      <header className="flex items-center justify-between gap-3 border-b border-zinc-800 px-4 py-2.5 xl:px-5 xl:py-3">
        <div className="flex min-w-0 items-center gap-3">
          <span className="truncate text-sm font-semibold tracking-tight xl:text-base">
            🪣 Bucket Drive
          </span>
          <span className={`shrink-0 text-xs font-medium ${global.cls}`}>● {global.label}</span>
        </div>
        <div className="flex shrink-0 items-center gap-2">
          {rclone && !rclone.found && (
            <span className="rounded-lg border border-red-500/30 bg-red-500/10 px-3 py-1 text-xs text-red-400">
              {t("rcloneMissing")}
            </span>
          )}
          {rclone?.found && (
            <span className="hidden text-xs text-zinc-500 lg:inline" title={rclone.path}>
              {rclone.version}
            </span>
          )}
          <button
            onClick={togglePause}
            className="rounded-lg border border-zinc-700 px-3 py-1.5 text-xs text-zinc-300 hover:bg-zinc-800"
          >
            {config?.paused ? t("resume") : t("pause")}
          </button>
          <button
            onClick={() => setShowSettings(true)}
            className="rounded-lg border border-zinc-700 px-3 py-1.5 text-xs text-zinc-300 hover:bg-zinc-800"
          >
            {t("settings")}
          </button>
        </div>
      </header>

      {rclone && !rclone.found && (
        <div className="border-b border-red-500/20 bg-red-500/10 px-4 py-2 text-xs text-red-300 xl:px-5">
          {t("rcloneInstallHint")}{" "}
          <code className="rounded bg-zinc-900 px-1.5 py-0.5">sudo -v ; curl https://rclone.org/install.sh | sudo bash</code>
        </div>
      )}

      {/* janela estreita (meia tela / coluna do niri): buckets em chips no topo */}
      <div className="flex items-center gap-1.5 overflow-x-auto border-b border-zinc-800 bg-zinc-900/30 px-3 py-2 xl:hidden">
        {buckets.map((b) => {
          const { errs, active } = bucketCounts(b.id, statuses);
          const isSelected = selectedId === b.id;
          return (
            <div
              key={b.id}
              onClick={() => setSelectedId(b.id)}
              className={`group flex max-w-[220px] shrink-0 cursor-pointer items-center gap-1.5 rounded-full border px-3 py-1 text-xs ${
                isSelected
                  ? "border-blue-500/40 bg-blue-500/15 text-blue-200"
                  : "border-zinc-800 bg-zinc-900 text-zinc-300 hover:bg-zinc-800"
              }`}
            >
              <span className="truncate font-medium">{b.name}</span>
              {errs > 0 && <span className="shrink-0 text-red-400">● {errs}</span>}
              {errs === 0 && active > 0 && <span className="shrink-0 text-blue-400">● {active}</span>}
              <button
                onClick={(e) => {
                  e.stopPropagation();
                  removeBucket(b);
                }}
                className="shrink-0 text-zinc-500 hover:text-red-400"
                title={t("removeBucketConfirm", { name: b.name })}
              >
                ✕
              </button>
            </div>
          );
        })}
        <button
          onClick={() => setShowAdd(true)}
          className="shrink-0 rounded-full border border-blue-500/40 bg-blue-600/20 px-3 py-1 text-xs font-medium text-blue-300 hover:bg-blue-600/30"
        >
          {t("addBucket")}
        </button>
      </div>

      <div className="flex flex-1 overflow-hidden">
        <aside className="hidden w-64 shrink-0 flex-col border-r border-zinc-800 bg-zinc-900/40 xl:flex">
          <div className="flex-1 overflow-y-auto p-3">
            <p className="mb-2 px-2 text-xs font-semibold uppercase tracking-wide text-zinc-500">{t("buckets")}</p>
            {buckets.length === 0 && <p className="px-2 text-xs text-zinc-600">{t("noBuckets")}</p>}
            {buckets.map((b) => {
              const { errs, active } = bucketCounts(b.id, statuses);
              return (
                <div
                  key={b.id}
                  onClick={() => setSelectedId(b.id)}
                  className={`group mb-1 cursor-pointer rounded-lg px-3 py-2 text-sm ${
                    selectedId === b.id ? "bg-blue-500/15 text-blue-300" : "text-zinc-300 hover:bg-zinc-800/60"
                  }`}
                >
                  <div className="flex items-center justify-between">
                    <span className="truncate font-medium">{b.name}</span>
                    <button
                      onClick={(e) => {
                        e.stopPropagation();
                        removeBucket(b);
                      }}
                      className="hidden text-zinc-500 hover:text-red-400 group-hover:block"
                      title={t("removeBucketConfirm", { name: b.name })}
                    >
                      ✕
                    </button>
                  </div>
                  <p className="truncate text-xs text-zinc-500">
                    {b.provider} · {b.bucket}
                  </p>
                  <p className="mt-0.5 text-xs text-zinc-500">
                    {active > 0 && <span className="text-blue-400">{t("activeCount", { n: active })} </span>}
                    {errs > 0 && <span className="text-red-400">{t("errorCount", { n: errs })}</span>}
                    {active === 0 && errs === 0 && "—"}
                  </p>
                </div>
              );
            })}
          </div>
          <div className="border-t border-zinc-800 p-3">
            <button
              onClick={() => setShowAdd(true)}
              className="w-full rounded-lg bg-blue-600 px-3 py-2 text-sm font-medium text-white hover:bg-blue-500"
            >
              {t("addBucket")}
            </button>
          </div>
        </aside>

        <main className="min-w-0 flex-1 overflow-hidden">
          {selected ? (
            <FolderBrowser
              bucket={selected}
              statuses={statuses}
              localRoot={config?.localRoot ?? "~/BucketDrive"}
              onReload={reload}
            />
          ) : (
            <div className="flex h-full flex-col items-center justify-center gap-4 px-6 text-center">
              <p className="text-4xl">🪣</p>
              <p className="max-w-sm text-sm text-zinc-400">{t("emptyText")}</p>
              <button
                onClick={() => setShowAdd(true)}
                className="rounded-lg bg-blue-600 px-4 py-2 text-sm font-medium text-white hover:bg-blue-500"
              >
                {t("addBucket")}
              </button>
            </div>
          )}
        </main>
      </div>

      {showAdd && (
        <BucketForm
          onClose={() => setShowAdd(false)}
          onAdded={(b) => {
            setShowAdd(false);
            setSelectedId(b.id);
            reload();
          }}
        />
      )}
      {showSettings && config && (
        <SettingsModal config={config} onClose={() => setShowSettings(false)} onSaved={reload} />
      )}
    </div>
  );
}

export default function App() {
  const [lang, setLang] = useState<Lang>("en");
  useEffect(() => {
    api.getConfig().then((c) => setLang(c.language));
  }, []);
  return (
    <I18nProvider lang={lang}>
      <Shell onLang={setLang} />
    </I18nProvider>
  );
}
