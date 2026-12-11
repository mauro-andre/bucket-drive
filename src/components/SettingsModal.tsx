import { useEffect, useState } from "react";
import { getVersion } from "@tauri-apps/api/app";
import { api } from "../api";
import { useT } from "../i18n";
import type { AppConfig, Lang } from "../types";

export default function SettingsModal({
  config,
  onClose,
  onSaved,
}: {
  config: AppConfig;
  onClose: () => void;
  onSaved: () => void;
}) {
  const t = useT();
  const [localRoot, setLocalRoot] = useState(config.localRoot);
  const [poll, setPoll] = useState(config.pollIntervalSecs);
  const [vfs, setVfs] = useState(config.vfsCacheMaxSize);
  const [rclonePath, setRclonePath] = useState(config.rclonePath);
  const [language, setLanguage] = useState<Lang>(config.language);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [appVersion, setAppVersion] = useState<string | null>(null);

  useEffect(() => {
    getVersion().then(setAppVersion).catch(() => {});
  }, []);

  async function save(e: React.FormEvent) {
    e.preventDefault();
    setBusy(true);
    setError(null);
    try {
      await api.saveSettings({
        localRoot,
        pollIntervalSecs: poll,
        vfsCacheMaxSize: vfs,
        rclonePath,
        language,
      });
      onSaved();
      onClose();
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  }

  const input =
    "w-full rounded-lg border border-zinc-700 bg-zinc-900 px-3 py-2 text-sm text-zinc-100 outline-none focus:border-blue-500";
  const label = "mb-1 block text-xs font-medium text-zinc-400";

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-4" onClick={onClose}>
      <form
        onSubmit={save}
        onClick={(e) => e.stopPropagation()}
        className="w-full max-w-md rounded-2xl border border-zinc-800 bg-zinc-950 p-6 shadow-2xl"
      >
        <h2 className="mb-4 text-lg font-semibold text-zinc-100">{t("settingsTitle")}</h2>
        <div className="space-y-4">
          <div>
            <label className={label}>{t("language")}</label>
            <select className={input} value={language} onChange={(e) => setLanguage(e.target.value as Lang)}>
              <option value="pt-BR">Português (Brasil)</option>
              <option value="en">English</option>
            </select>
          </div>
          <div>
            <label className={label}>{t("localRoot")}</label>
            <input className={input} value={localRoot} onChange={(e) => setLocalRoot(e.target.value)} />
            <p className="mt-1 text-xs text-zinc-500">{t("localRootHint")}</p>
          </div>
          <div>
            <label className={label}>{t("poll")}</label>
            <input
              className={input}
              type="number"
              min={30}
              value={poll}
              onChange={(e) => setPoll(Number(e.target.value))}
            />
            <p className="mt-1 text-xs text-zinc-500">{t("pollHint")}</p>
          </div>
          <div>
            <label className={label}>{t("vfs")}</label>
            <input className={input} value={vfs} onChange={(e) => setVfs(e.target.value)} placeholder="10G" />
          </div>
          <div>
            <label className={label}>{t("rclonePath")}</label>
            <input className={input} value={rclonePath} onChange={(e) => setRclonePath(e.target.value)} />
          </div>
        </div>
        {error && <p className="mt-4 text-xs text-red-400">{error}</p>}
        <div className="mt-6 flex justify-end gap-3">
          <button type="button" onClick={onClose} className="rounded-lg px-4 py-2 text-sm text-zinc-400 hover:bg-zinc-800">
            {t("cancel")}
          </button>
          <button
            type="submit"
            disabled={busy}
            className="rounded-lg bg-blue-600 px-4 py-2 text-sm font-medium text-white hover:bg-blue-500 disabled:opacity-50"
          >
            {t("save")}
          </button>
        </div>
        {appVersion && (
          <p className="mt-4 text-center text-xs text-zinc-600">Bucket Drive v{appVersion}</p>
        )}
      </form>
    </div>
  );
}