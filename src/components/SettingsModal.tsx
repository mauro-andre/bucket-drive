import { useState } from "react";
import { api } from "../api";
import type { AppConfig } from "../types";

export default function SettingsModal({
  config,
  onClose,
  onSaved,
}: {
  config: AppConfig;
  onClose: () => void;
  onSaved: () => void;
}) {
  const [localRoot, setLocalRoot] = useState(config.localRoot);
  const [poll, setPoll] = useState(config.pollIntervalSecs);
  const [vfs, setVfs] = useState(config.vfsCacheMaxSize);
  const [rclonePath, setRclonePath] = useState(config.rclonePath);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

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
        <h2 className="mb-4 text-lg font-semibold text-zinc-100">Configurações</h2>
        <div className="space-y-4">
          <div>
            <label className={label}>Pasta local raiz</label>
            <input className={input} value={localRoot} onChange={(e) => setLocalRoot(e.target.value)} />
            <p className="mt-1 text-xs text-zinc-500">Cada bucket ganha uma subpasta com seu nome.</p>
          </div>
          <div>
            <label className={label}>Poll do remoto (segundos)</label>
            <input
              className={input}
              type="number"
              min={30}
              value={poll}
              onChange={(e) => setPoll(Number(e.target.value))}
            />
            <p className="mt-1 text-xs text-zinc-500">
              S3 não notifica mudanças; o app roda bisync periodicamente para puxar o que outros dispositivos subiram.
            </p>
          </div>
          <div>
            <label className={label}>Limite do cache VFS (mount)</label>
            <input className={input} value={vfs} onChange={(e) => setVfs(e.target.value)} placeholder="10G" />
          </div>
          <div>
            <label className={label}>Caminho do rclone (vazio = autodetectar)</label>
            <input className={input} value={rclonePath} onChange={(e) => setRclonePath(e.target.value)} />
          </div>
        </div>
        {error && <p className="mt-4 text-xs text-red-400">{error}</p>}
        <div className="mt-6 flex justify-end gap-3">
          <button type="button" onClick={onClose} className="rounded-lg px-4 py-2 text-sm text-zinc-400 hover:bg-zinc-800">
            Cancelar
          </button>
          <button
            type="submit"
            disabled={busy}
            className="rounded-lg bg-blue-600 px-4 py-2 text-sm font-medium text-white hover:bg-blue-500 disabled:opacity-50"
          >
            Salvar
          </button>
        </div>
      </form>
    </div>
  );
}