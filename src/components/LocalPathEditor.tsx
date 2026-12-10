import { useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { api } from "../api";
import { useT } from "../i18n";

export default function LocalPathEditor({
  bucketId,
  bucketName,
  current,
  defaultPath,
  onClose,
  onSaved,
}: {
  bucketId: string;
  bucketName: string;
  current: string;
  defaultPath: string;
  onClose: () => void;
  onSaved: () => void;
}) {
  const t = useT();
  const [path, setPath] = useState(current);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  async function pick() {
    const sel = await open({ directory: true, multiple: false, title: t("pathTitle", { name: bucketName }) });
    if (typeof sel === "string") setPath(sel);
  }

  async function save(e: React.FormEvent) {
    e.preventDefault();
    setBusy(true);
    setError(null);
    try {
      await api.setBucketLocalPath(bucketId, path);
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

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-4" onClick={onClose}>
      <form
        onSubmit={save}
        onClick={(e) => e.stopPropagation()}
        className="w-full max-w-md rounded-2xl border border-zinc-800 bg-zinc-950 p-6 shadow-2xl"
      >
        <h2 className="mb-1 text-lg font-semibold text-zinc-100">{t("pathTitle", { name: bucketName })}</h2>
        <p className="mb-4 text-xs text-zinc-500">{t("pathHint", { path: defaultPath })}</p>
        <div className="flex gap-2">
          <input className={input} value={path} onChange={(e) => setPath(e.target.value)} placeholder={defaultPath} />
          <button
            type="button"
            onClick={pick}
            className="shrink-0 rounded-lg border border-zinc-700 px-3 py-2 text-sm text-zinc-300 hover:bg-zinc-800"
          >
            {t("choose")}
          </button>
        </div>
        <p className="mt-3 rounded-lg border border-amber-500/30 bg-amber-500/10 p-3 text-xs text-amber-400">
          {t("pathWarn")}
        </p>
        {error && <p className="mt-3 text-xs text-red-400">{error}</p>}
        <div className="mt-5 flex justify-end gap-3">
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
      </form>
    </div>
  );
}