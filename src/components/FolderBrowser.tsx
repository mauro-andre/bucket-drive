import { useCallback, useEffect, useState } from "react";
import { api } from "../api";
import type { Bucket, FolderOption, FolderStatus, TreeNode } from "../types";
import { optionOf } from "../types";
import StatusBadge from "./StatusBadge";
import LocalPathEditor from "./LocalPathEditor";

const ROOT = ".";

const OPTIONS: { value: FolderOption; label: string }[] = [
  { value: "off", label: "Não sincronizar" },
  { value: "sync-folder", label: "Sync — só esta pasta" },
  { value: "sync-subtree", label: "Sync — com subpastas" },
  { value: "mount-folder", label: "Mount — só esta pasta" },
  { value: "mount-subtree", label: "Mount — com subpastas" },
];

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
  const [levels, setLevels] = useState<Record<string, TreeNode[]>>({});
  const [filesCount, setFilesCount] = useState<Record<string, number>>({});
  const [expanded, setExpanded] = useState<Set<string>>(new Set());
  const [loading, setLoading] = useState<Set<string>>(new Set());
  const [busy, setBusy] = useState<Set<string>>(new Set());
  const [error, setError] = useState<string | null>(null);
  const [toast, setToast] = useState<string | null>(null);
  const [showPathEditor, setShowPathEditor] = useState(false);

  const resolvedRoot = bucket.localPath?.trim() || `${localRoot}/${bucket.name}`;

  const loadLevel = useCallback(
    async (subpath: string) => {
      setLoading((s) => new Set(s).add(subpath));
      try {
        const resp = await api.listFolders(bucket.id, subpath);
        setLevels((prev) => ({ ...prev, [subpath]: resp.nodes }));
        setFilesCount((prev) => ({ ...prev, [subpath]: resp.filesCount }));
      } catch (err) {
        setError(String(err));
      } finally {
        setLoading((s) => {
          const n = new Set(s);
          n.delete(subpath);
          return n;
        });
      }
    },
    [bucket.id],
  );

  const refresh = useCallback(() => {
    setError(null);
    loadLevel("");
    expanded.forEach((p) => {
      if (p !== ROOT) loadLevel(p);
    });
  }, [loadLevel, expanded]);

  useEffect(() => {
    setLevels({});
    setFilesCount({});
    setExpanded(new Set());
    setError(null);
    setToast(null);
    loadLevel("");
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [bucket.id]);

  function toggle(node: TreeNode) {
    const path = node.relpath;
    setExpanded((prev) => {
      const n = new Set(prev);
      if (n.has(path)) {
        n.delete(path);
      } else {
        n.add(path);
        if (path !== ROOT && !levels[path]) loadLevel(path);
      }
      return n;
    });
  }

  async function changeOption(node: TreeNode, option: FolderOption) {
    const old = node.setting;
    const isSubtree = option === "sync-subtree" || option === "mount-subtree";
    if (option === "sync-subtree" && node.relpath === ROOT) {
      if (!window.confirm("Sync completo da RAIZ baixa o bucket INTEIRO para a pasta local. Continuar?")) return;
    }
    if (isSubtree && node.hasActiveDescendants) {
      if (!window.confirm("Esta opção cobre as subpastas: as pastas ativas dentro dela serão DESATIVADAS. Continuar?"))
        return;
    }
    if (old?.mode === "mount" && option.startsWith("sync")) {
      if (
        !window.confirm(
          "Converter mount → sync: o mount será desmontado (uploads pendentes sobem) e a pasta local será RECRIADA a partir do bucket (o cache local é apagado). Continuar?",
        )
      )
        return;
    }
    setBusy((s) => new Set(s).add(node.relpath));
    setError(null);
    try {
      const res = await api.setFolder(bucket.id, node.relpath, option);
      if (res.deactivated.length > 0) {
        setToast(`Desativadas por cobertura: ${res.deactivated.join(", ")}`);
      }
      refresh();
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy((s) => {
        const n = new Set(s);
        n.delete(node.relpath);
        return n;
      });
    }
  }

  async function syncNow(relpath: string) {
    try {
      await api.syncNow(bucket.id, relpath);
    } catch (err) {
      setError(String(err));
    }
  }

  const statusOf = (n: TreeNode): FolderStatus | null => statuses[`${bucket.id}/${n.relpath}`] ?? n.status;

  function renderRow(node: TreeNode, depth: number) {
    const isRoot = node.relpath === ROOT;
    const st = statusOf(node);
    const covered = node.coveredBy !== null;
    const isBusy = busy.has(node.relpath);
    const isOpen = expanded.has(node.relpath);
    const children = isRoot ? (levels[""] ?? []).filter((n) => n.relpath !== ROOT) : levels[node.relpath];

    return (
      <div key={node.relpath}>
        <div
          className={`flex items-center gap-2 border-t border-zinc-800/60 py-2 pr-2 ${isRoot ? "bg-blue-500/5" : ""} ${
            covered ? "opacity-50" : ""
          }`}
          style={{ paddingLeft: 8 + depth * 22 }}
        >
          <button
            onClick={() => toggle(node)}
            className="w-5 shrink-0 text-zinc-500 hover:text-zinc-200"
            title={isOpen ? "Recolher" : "Expandir subpastas"}
          >
            {isOpen ? "▾" : "▸"}
          </button>
          <div className="min-w-0 flex-1">
            <span className={node.setting ? "text-zinc-100" : "text-zinc-400"}>
              {isRoot ? "🌐 (raiz)" : `📁 ${node.name}`}
            </span>
            {!isRoot && !node.remoteExists && node.localExists && (
              <span className="ml-2 text-xs text-blue-400">(só local)</span>
            )}
            {!isRoot && !node.remoteExists && !node.localExists && (
              <span className="ml-2 text-xs text-amber-500">(só na config)</span>
            )}
            {covered && (
              <span className="ml-2 text-xs text-zinc-500" title={node.coveredReason ?? undefined}>
                {node.coveredReason}
              </span>
            )}
            {st?.state === "error" && st.lastError && (
              <p className="mt-0.5 max-w-lg truncate text-xs text-red-400" title={st.lastError}>
                {st.lastError.split("\n")[0]}
              </p>
            )}
            {st?.detail && st.state !== "error" && <p className="mt-0.5 text-xs text-zinc-500">{st.detail}</p>}
          </div>
          <select
            value={optionOf(node.setting)}
            disabled={covered || isBusy}
            onChange={(e) => changeOption(node, e.target.value as FolderOption)}
            title={
              covered
                ? node.coveredReason ?? undefined
                : node.hasActiveDescendants
                  ? "Opções de mount bloqueadas: há pastas ativas dentro desta"
                  : "Escolha o que fazer com esta pasta"
            }
            className="w-52 shrink-0 rounded-lg border border-zinc-700 bg-zinc-900 px-2 py-1 text-xs text-zinc-200 disabled:opacity-50"
          >
            {OPTIONS.map((o) => (
              <option
                key={o.value}
                value={o.value}
                disabled={o.value.startsWith("mount") && node.hasActiveDescendants && !covered}
              >
                {o.label}
              </option>
            ))}
          </select>
          <div className="w-32 shrink-0">
            <StatusBadge status={node.setting ? st : null} />
          </div>
          <span className="w-28 shrink-0 text-xs text-zinc-500">{fmtTime(st?.lastSync ?? null)}</span>
          <div className="w-24 shrink-0 text-right">
            {node.setting?.mode === "sync" && (
              <button
                onClick={() => syncNow(node.relpath)}
                disabled={st?.state === "syncing" || isBusy}
                className="rounded-lg border border-zinc-700 px-2.5 py-1 text-xs text-zinc-300 hover:bg-zinc-800 disabled:opacity-40"
              >
                Sincronizar
              </button>
            )}
          </div>
        </div>
        {isOpen && (
          <div>
            {children === undefined && loading.has(isRoot ? "" : node.relpath) && (
              <p className="py-1.5 text-xs text-zinc-600" style={{ paddingLeft: 8 + (depth + 1) * 22 + 28 }}>
                Carregando…
              </p>
            )}
            {children?.map((c) => renderRow(c, depth + 1))}
            {children?.length === 0 && (
              <p className="py-1.5 text-xs text-zinc-600" style={{ paddingLeft: 8 + (depth + 1) * 22 + 28 }}>
                sem subpastas
              </p>
            )}
          </div>
        )}
      </div>
    );
  }

  const rootNodes = levels[""];
  const rootNode = rootNodes?.find((n) => n.relpath === ROOT);
  const rootFiles = filesCount[""] ?? 0;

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
            className="rounded-lg border border-zinc-700 px-3 py-1.5 text-xs text-zinc-300 hover:bg-zinc-800"
          >
            Atualizar pastas
          </button>
        </div>
      </div>

      {error && (
        <pre className="mx-6 mt-4 max-h-32 overflow-y-auto whitespace-pre-wrap rounded-lg border border-red-500/30 bg-red-500/10 p-3 text-xs text-red-400">
          {error}
        </pre>
      )}
      {toast && (
        <div className="mx-6 mt-4 flex items-center justify-between rounded-lg border border-blue-500/30 bg-blue-500/10 px-3 py-2 text-xs text-blue-300">
          <span>{toast}</span>
          <button onClick={() => setToast(null)} className="ml-3 text-blue-400 hover:text-blue-200">
            ✕
          </button>
        </div>
      )}

      <div className="flex-1 overflow-y-auto px-6 py-4">
        {rootNodes === undefined && !error && <p className="text-sm text-zinc-500">Listando pastas do bucket…</p>}

        {rootFiles > 0 && (
          <p className="mb-3 rounded-lg border border-amber-500/25 bg-amber-500/5 px-3 py-2 text-xs text-amber-400">
            📄 {rootFiles} arquivo(s) solto(s) na raiz do bucket — para sincronizá-los, configure a 🌐 (raiz) como
            “Sync — só esta pasta” (ou mova-os para uma pasta).
          </p>
        )}

        {rootNode && renderRow(rootNode, 0)}
        {rootNodes && rootNodes.length === 1 && rootFiles === 0 && (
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