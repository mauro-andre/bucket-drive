import { useCallback, useEffect, useState } from "react";
import { api } from "../api";
import type { Bucket, FolderInfo, FolderMode, FolderStatus, ListFoldersResponse } from "../types";
import StatusBadge from "./StatusBadge";
import LocalPathEditor from "./LocalPathEditor";

const ROOT = ".";

function fmtTime(iso: string | null): string {
  if (!iso) return "—";
  const d = new Date(iso);
  return d.toLocaleString("pt-BR", { day: "2-digit", month: "2-digit", hour: "2-digit", minute: "2-digit" });
}

export default function FolderBrowser({
  bucket,
  statuses,
  localRoot,
  onReload,
}: {
  bucket: Bucket;
  statuses: Record<string, FolderStatus>;
  localRoot: string;
  onReload: () => void;
}) {
  const [data, setData] = useState<ListFoldersResponse | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);
  const [showPathEditor, setShowPathEditor] = useState(false);

  const resolvedRoot = bucket.localPath?.trim() || `${localRoot}/${bucket.name}`;

  const refresh = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      setData(await api.listFolders(bucket.id));
    } catch (err) {
      setError(String(err));
    } finally {
      setLoading(false);
    }
  }, [bucket.id]);

  useEffect(() => {
    setData(null);
    refresh();
  }, [refresh]);

  const folders = data?.folders ?? null;
  const root = folders?.find((f) => f.name === ROOT) ?? null;
  const others = folders?.filter((f) => f.name !== ROOT) ?? [];
  const rootEnabled = root?.enabled ?? false;

  async function update(f: FolderInfo, enabled: boolean, mode: FolderMode) {
    if (f.name === ROOT && enabled) {
      const ok = window.confirm(
        f.mode === "sync"
          ? "Marcar a raiz em SYNC COMPLETO baixa o bucket INTEIRO para a pasta local e desmarca as pastas individuais. Continuar?"
          : "Marcar a raiz cobre o bucket inteiro (inclusive os arquivos soltos) e desmarca as pastas individuais. Continuar?",
      );
      if (!ok) return;
    }
    // atualização otimista
    setData((d) =>
      d
        ? {
            ...d,
            folders: d.folders.map((x) => {
              if (x.name === f.name) return { ...x, enabled, mode };
              if (f.name === ROOT && enabled && x.name !== ROOT) return { ...x, enabled: false };
              return x;
            }),
          }
        : d,
    );
    try {
      await api.setFolder(bucket.id, f.name, enabled, mode);
      if (f.name === ROOT && enabled) refresh();
    } catch (err) {
      setError(String(err));
      refresh();
    }
  }

  async function syncNow(name: string) {
    try {
      await api.syncNow(bucket.id, name);
    } catch (err) {
      setError(String(err));
    }
  }

  const statusOf = (f: FolderInfo): FolderStatus | null =>
    statuses[`${bucket.id}/${f.name}`] ?? f.status;

  function row(f: FolderInfo) {
    const isRoot = f.name === ROOT;
    const covered = !isRoot && rootEnabled;
    const st = statusOf(f);
    return (
      <tr key={f.name} className={`border-t border-zinc-800/60 ${isRoot ? "bg-blue-500/5" : ""}`}>
        <td className="py-2.5">
          <input
            type="checkbox"
            checked={f.enabled}
            disabled={covered}
            onChange={(e) => update(f, e.target.checked, f.mode)}
            title={covered ? "Coberta pela raiz do bucket (desmarque a raiz para selecionar pastas individuais)" : undefined}
            className="h-4 w-4 accent-blue-500 disabled:opacity-40"
          />
        </td>
        <td className="py-2.5 pr-2">
          <span className={f.enabled ? "text-zinc-100" : "text-zinc-500"}>
            {isRoot ? "🌐 (raiz do bucket — tudo)" : `📁 ${f.name}`}
          </span>
          {!isRoot && !f.remoteExists && f.localExists && (
            <span className="ml-2 text-xs text-blue-400">(só local — será enviada ao marcar)</span>
          )}
          {!isRoot && !f.remoteExists && !f.localExists && (
            <span className="ml-2 text-xs text-amber-500">(só na config — não existe mais)</span>
          )}
          {!isRoot && f.remoteExists && !f.localExists && f.enabled && (
            <span className="ml-2 text-xs text-zinc-600">(só no bucket)</span>
          )}
          {covered && <span className="ml-2 text-xs text-zinc-600">coberta pela raiz</span>}
          {st?.state === "error" && st.lastError && (
            <p className="mt-1 max-w-md truncate text-xs text-red-400" title={st.lastError}>
              {st.lastError.split("\n")[0]}
            </p>
          )}
          {st?.detail && st.state !== "error" && <p className="mt-0.5 text-xs text-zinc-500">{st.detail}</p>}
        </td>
        <td className="py-2.5 pr-2">
          <select
            value={f.mode}
            disabled={covered}
            onChange={(e) => update(f, f.enabled, e.target.value as FolderMode)}
            title="Escolha o modo antes de marcar a caixa para ativar"
            className={`w-full rounded-lg border border-zinc-700 bg-zinc-900 px-2 py-1 text-xs disabled:opacity-40 ${
              f.enabled ? "text-zinc-200" : "text-zinc-400"
            }`}
          >
            <option value="sync">Sync completo</option>
            <option value="mount">Mount on-demand</option>
          </select>
        </td>
        <td className="py-2.5 pr-2">
          <StatusBadge status={f.enabled ? st : null} />
        </td>
        <td className="py-2.5 pr-2 text-xs text-zinc-500">{fmtTime(st?.lastSync ?? null)}</td>
        <td className="py-2.5 text-right">
          {f.enabled && f.mode === "sync" && (
            <button
              onClick={() => syncNow(f.name)}
              disabled={st?.state === "syncing"}
              className="rounded-lg border border-zinc-700 px-2.5 py-1 text-xs text-zinc-300 hover:bg-zinc-800 disabled:opacity-40"
            >
              Sincronizar
            </button>
          )}
        </td>
      </tr>
    );
  }

  return (
    <div className="flex h-full flex-col">
      <div className="flex items-start justify-between gap-4 border-b border-zinc-800 px-6 py-4">
        <div>
          <h2 className="text-lg font-semibold text-zinc-100">{bucket.name}</h2>
          <p className="mt-0.5 text-xs text-zinc-500">
            {bucket.provider} · {bucket.bucket}
            {bucket.region ? ` · ${bucket.region}` : ""} · local: {resolvedRoot}
            <button
              onClick={() => setShowPathEditor(true)}
              className="ml-2 rounded border border-zinc-700 px-1.5 py-0.5 text-[10px] text-zinc-400 hover:bg-zinc-800"
              title="Mudar pasta local deste bucket"
            >
              ✎ mudar
            </button>
          </p>
        </div>
        <div className="flex gap-2">
          <button
            onClick={() => api.openLocal(bucket.id)}
            className="rounded-lg border border-zinc-700 px-3 py-1.5 text-xs text-zinc-300 hover:bg-zinc-800"
          >
            Abrir pasta local
          </button>
          <button
            onClick={refresh}
            disabled={loading}
            className="rounded-lg border border-zinc-700 px-3 py-1.5 text-xs text-zinc-300 hover:bg-zinc-800 disabled:opacity-50"
          >
            {loading ? "Listando…" : "Atualizar pastas"}
          </button>
        </div>
      </div>

      {error && (
        <pre className="mx-6 mt-4 max-h-32 overflow-y-auto whitespace-pre-wrap rounded-lg border border-red-500/30 bg-red-500/10 p-3 text-xs text-red-400">
          {error}
        </pre>
      )}

      <div className="flex-1 overflow-y-auto px-6 py-4">
        {folders === null && !error && <p className="text-sm text-zinc-500">Listando pastas do bucket…</p>}

        {data && data.rootFiles.length > 0 && (
          <details className="mb-4 rounded-lg border border-amber-500/25 bg-amber-500/5 px-4 py-2.5 text-xs">
            <summary className="cursor-pointer text-amber-400">
              📄 {data.rootFiles.length} arquivo(s) solto(s) na raiz do bucket — só sincronizam se a raiz estiver
              marcada (ou mova-os para uma pasta)
            </summary>
            <ul className="mt-2 max-h-40 overflow-y-auto pl-4 text-zinc-400">
              {data.rootFiles.map((f) => (
                <li key={f} className="list-disc">
                  {f}
                </li>
              ))}
            </ul>
          </details>
        )}

        <table className="w-full text-sm">
          {folders && folders.length > 0 && (
            <thead>
              <tr className="text-left text-xs text-zinc-500">
                <th className="w-10 pb-2">Ativar</th>
                <th className="pb-2">Pasta</th>
                <th className="w-44 pb-2">Modo</th>
                <th className="w-36 pb-2">Status</th>
                <th className="w-32 pb-2">Última sync</th>
                <th className="w-28 pb-2" />
              </tr>
            </thead>
          )}
          <tbody>
            {root && row(root)}
            {others.map(row)}
          </tbody>
        </table>
        {folders?.length === 1 && data?.rootFiles.length === 0 && (
          <p className="mt-2 text-sm text-zinc-500">Nenhuma pasta encontrada na raiz deste bucket.</p>
        )}
      </div>

      {showPathEditor && (
        <LocalPathEditor
          bucketId={bucket.id}
          bucketName={bucket.name}
          current={bucket.localPath ?? ""}
          defaultPath={`${localRoot}/${bucket.name}`}
          onClose={() => setShowPathEditor(false)}
          onSaved={() => {
            onReload();
            refresh();
          }}
        />
      )}
    </div>
  );
}