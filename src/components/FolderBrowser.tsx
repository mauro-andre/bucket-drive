import { useCallback, useEffect, useState } from "react";
import { api } from "../api";
import { dateLocale, useLang, useT } from "../i18n";
import type { Bucket, FolderOption, FolderSize, FolderStatus, TreeNode } from "../types";
import { optionOf } from "../types";
import StatusBadge from "./StatusBadge";
import LocalPathEditor from "./LocalPathEditor";

const ROOT = ".";
const WIDE_COLS = "xl:grid-cols-[40px_minmax(140px,1fr)_184px_68px_104px_92px_84px]";

type Sort = { key: "name" | "size"; dir: "asc" | "desc" } | null;

function fmtBytes(b: number): string {
  if (b >= 2 ** 30) return `${(b / 2 ** 30).toFixed(2)} GiB`;
  if (b >= 2 ** 20) return `${(b / 2 ** 20).toFixed(1)} MiB`;
  if (b >= 2 ** 10) return `${(b / 2 ** 10).toFixed(0)} KiB`;
  return `${b} B`;
}

function levelOf(relpath: string): string {
  if (relpath === ROOT) return "";
  const i = relpath.lastIndexOf("/");
  return i === -1 ? "" : relpath.slice(0, i);
}

function isAncestor(a: string, b: string): boolean {
  if (a === b) return false;
  if (a === ROOT) return true;
  return b.startsWith(`${a}/`);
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
  const t = useT();
  const lang = useLang();
  const [levels, setLevels] = useState<Record<string, TreeNode[]>>({});
  const [filesCount, setFilesCount] = useState<Record<string, number>>({});
  const [sizes, setSizes] = useState<Record<string, FolderSize>>({});
  const [sizesLoading, setSizesLoading] = useState<Set<string>>(new Set());
  const [sort, setSort] = useState<Sort>(null);
  const [expanded, setExpanded] = useState<Set<string>>(new Set());
  const [loading, setLoading] = useState<Set<string>>(new Set());
  const [busy, setBusy] = useState<Set<string>>(new Set());
  const [selected, setSelected] = useState<Set<string>>(new Set());
  const [bulkOption, setBulkOption] = useState<FolderOption>("sync-subtree");
  const [bulkBusy, setBulkBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [toast, setToast] = useState<string | null>(null);
  const [showPathEditor, setShowPathEditor] = useState(false);

  const resolvedRoot = bucket.localPath?.trim() || `${localRoot}/${bucket.name}`;

  const OPTIONS: { value: FolderOption; label: string }[] = [
    { value: "off", label: t("optOff") },
    { value: "sync-folder", label: t("optSyncFolder") },
    { value: "sync-subtree", label: t("optSyncSubtree") },
    { value: "mount-folder", label: t("optMountFolder") },
    { value: "mount-subtree", label: t("optMountSubtree") },
  ];

  const loadLevel = useCallback(
    async (subpath: string) => {
      setLoading((s) => new Set(s).add(subpath));
      try {
        const resp = await api.listFolders(bucket.id, subpath);
        setLevels((prev) => ({ ...prev, [subpath]: resp.nodes }));
        setFilesCount((prev) => ({ ...prev, [subpath]: resp.filesCount }));
        // tamanhos em paralelo, sem bloquear a árvore
        setSizesLoading((s) => new Set(s).add(subpath));
        api
          .folderSizes(bucket.id, subpath)
          .then((fs) => setSizes((prev) => ({ ...prev, ...Object.fromEntries(fs.map((f) => [f.relpath, f])) })))
          .catch(() => {})
          .finally(() =>
            setSizesLoading((s) => {
              const n = new Set(s);
              n.delete(subpath);
              return n;
            }),
          );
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
    setSizes({});
    setSort(null);
    setExpanded(new Set());
    setSelected(new Set());
    setError(null);
    setToast(null);
    loadLevel("");
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [bucket.id]);

  function cycleSort(key: "name" | "size") {
    setSort((s) => {
      if (s?.key !== key) return { key, dir: "asc" };
      if (s.dir === "asc") return { key, dir: "desc" };
      return null;
    });
  }

  function sortArrow(key: "name" | "size"): string {
    if (sort?.key !== key) return "↕";
    return sort.dir === "asc" ? "▲" : "▼";
  }

  function sortNodes(list: TreeNode[]): TreeNode[] {
    if (!sort) return list;
    const arr = [...list];
    arr.sort((a, b) => {
      const v =
        sort.key === "name"
          ? a.name.localeCompare(b.name, dateLocale(lang), { sensitivity: "base" })
          : (sizes[a.relpath]?.bytes ?? -1) - (sizes[b.relpath]?.bytes ?? -1);
      return sort.dir === "asc" ? v : -v;
    });
    return arr;
  }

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

  function toggleSelect(relpath: string) {
    setSelected((prev) => {
      const n = new Set(prev);
      if (n.has(relpath)) n.delete(relpath);
      else n.add(relpath);
      return n;
    });
  }

  const allNodes: TreeNode[] = Object.values(levels).flat();
  const rootDirs = (levels[""] ?? []).filter((n) => n.relpath !== ROOT && !n.coveredBy);
  const allSelected = rootDirs.length > 0 && rootDirs.every((n) => selected.has(n.relpath));

  // somatório da seleção: só os "topos" (raiz selecionada já contém os filhos)
  const selectedPaths = [...selected];
  const topSelected = selectedPaths.filter((p) => !selectedPaths.some((o) => isAncestor(o, p)));
  const selBytes = topSelected.reduce((acc, p) => acc + (sizes[p]?.bytes ?? 0), 0);
  const selCount = topSelected.reduce((acc, p) => acc + (sizes[p]?.count ?? 0), 0);
  const selPending = topSelected.some(
    (p) => sizes[p] === undefined && (allNodes.find((n) => n.relpath === p)?.remoteExists ?? false),
  );

  function selectAll() {
    setSelected((prev) => {
      const n = new Set(prev);
      if (allSelected) rootDirs.forEach((d) => n.delete(d.relpath));
      else rootDirs.forEach((d) => n.add(d.relpath));
      return n;
    });
  }

  async function applyBulk() {
    const paths = [...selected];
    const nodes = paths
      .map((p) => allNodes.find((n) => n.relpath === p))
      .filter((n): n is TreeNode => n !== undefined);
    const warns: string[] = [];
    if (bulkOption === "sync-subtree" && paths.includes(ROOT)) {
      warns.push(`• ${t("confirmRootSync")}`);
    }
    if ((bulkOption === "sync-subtree" || bulkOption === "mount-subtree") && nodes.some((n) => n.hasActiveDescendants)) {
      warns.push(`• ${t("confirmSubtree")}`);
    }
    if (bulkOption.startsWith("sync") && nodes.some((n) => n.setting?.mode === "mount")) {
      warns.push(`• ${t("confirmMountToSync")}`);
    }
    const optLabel = OPTIONS.find((o) => o.value === bulkOption)?.label ?? bulkOption;
    if (
      warns.length > 0 &&
      !window.confirm(`${t("bulkConfirmHeader", { option: optLabel, n: paths.length })}\n\n${warns.join("\n")}`)
    ) {
      return;
    }
    setBulkBusy(true);
    setError(null);
    try {
      const res = await api.setFoldersBulk(bucket.id, paths, bulkOption);
      const parts = [t("toastApplied", { n: res.applied.length })];
      if (res.deactivated.length > 0) parts.push(t("toastDeactivated", { n: res.deactivated.length }));
      if (res.problems.length > 0) {
        parts.push(
          t("toastProblems", {
            n: res.problems.length,
            list: res.problems.map((p) => `${p.relpath} (${p.message})`).join("; "),
          }),
        );
      }
      setToast(parts.join(" · "));
      setSelected(new Set());
      refresh();
    } catch (err) {
      setError(String(err));
    } finally {
      setBulkBusy(false);
    }
  }

  async function changeOption(node: TreeNode, option: FolderOption) {
    const old = node.setting;
    const isSubtree = option === "sync-subtree" || option === "mount-subtree";
    if (option === "sync-subtree" && node.relpath === ROOT) {
      if (!window.confirm(t("confirmRootSync"))) return;
    }
    if (isSubtree && node.hasActiveDescendants) {
      if (!window.confirm(t("confirmSubtree"))) return;
    }
    if (old?.mode === "mount" && option.startsWith("sync")) {
      if (!window.confirm(t("confirmMountToSync"))) return;
    }
    setBusy((s) => new Set(s).add(node.relpath));
    setError(null);
    try {
      const res = await api.setFolder(bucket.id, node.relpath, option);
      if (res.deactivated.length > 0) {
        setToast(t("toastDeactivated", { n: res.deactivated.length }) + ": " + res.deactivated.join(", "));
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

  function fmtTime(iso: string | null): string {
    if (!iso) return "—";
    const d = new Date(iso);
    return d.toLocaleString(dateLocale(lang), { day: "2-digit", month: "2-digit", hour: "2-digit", minute: "2-digit" });
  }

  function modeSelect(node: TreeNode, covered: boolean, isBusy: boolean, className: string) {
    return (
      <select
        value={optionOf(node.setting)}
        disabled={covered || isBusy}
        onChange={(e) => changeOption(node, e.target.value as FolderOption)}
        title={covered ? node.coveredReason ?? undefined : node.hasActiveDescendants ? t("mountBlockedTitle") : t("chooseModeTitle")}
        className={className}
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
    );
  }

  function folderInfo(node: TreeNode, st: FolderStatus | null, covered: boolean, isRoot: boolean) {
    return (
      <>
        <div className="flex min-w-0 flex-wrap items-center gap-x-2 gap-y-0.5">
          <span className={`break-words ${node.setting ? "text-zinc-100" : "text-zinc-400"}`}>
            {isRoot ? `🌐 ${t("root")}` : `📁 ${node.name}`}
          </span>
          {!isRoot && !node.remoteExists && node.localExists && (
            <span className="text-xs text-blue-400">{t("onlyLocal")}</span>
          )}
          {!isRoot && !node.remoteExists && !node.localExists && (
            <span className="text-xs text-amber-500">{t("onlyConfig")}</span>
          )}
          {covered && (
            <span className="text-xs text-zinc-500" title={node.coveredReason ?? undefined}>
              {node.coveredReason}
            </span>
          )}
        </div>
        {st?.state === "error" && st.lastError && (
          <p className="mt-0.5 truncate text-xs text-red-400" title={st.lastError}>
            {st.lastError.split("\n")[0]}
          </p>
        )}
        {st?.detail && st.state !== "error" && <p className="mt-0.5 truncate text-xs text-zinc-500">{st.detail}</p>}
      </>
    );
  }

  function renderRow(node: TreeNode, depth: number) {
    const isRoot = node.relpath === ROOT;
    const st = statusOf(node);
    const covered = node.coveredBy !== null;
    const isBusy = busy.has(node.relpath);
    const isOpen = expanded.has(node.relpath);
    const rawChildren = isRoot ? levels[""]?.filter((n) => n.relpath !== ROOT) : levels[node.relpath];
    const children = rawChildren ? sortNodes(rawChildren) : undefined;
    const sz = sizes[node.relpath];
    const sizeText = sz ? fmtBytes(sz.bytes) : sizesLoading.has(levelOf(node.relpath)) ? "…" : "—";
    const syncButton = node.setting?.mode === "sync" && (
      <button
        onClick={() => syncNow(node.relpath)}
        disabled={st?.state === "syncing" || isBusy}
        className="rounded-lg border border-zinc-700 px-2.5 py-1 text-xs text-zinc-300 hover:bg-zinc-800 disabled:opacity-40"
      >
        {t("syncNow")}
      </button>
    );

    return (
      <div key={node.relpath}>
        {/* layout largo (>= 1280px): tabela de 7 colunas */}
        <div
          className={`hidden items-center gap-2 border-t border-zinc-800/60 py-2 pl-2 pr-2 xl:grid ${WIDE_COLS} ${
            isRoot ? "bg-blue-500/5" : ""
          } ${covered ? "opacity-50" : ""}`}
        >
          <div className="flex items-center gap-1.5">
            <input
              type="checkbox"
              checked={selected.has(node.relpath)}
              disabled={covered}
              onChange={() => toggleSelect(node.relpath)}
              title={covered ? t("coveredCheckboxTitle") : t("selectCheckboxTitle")}
              className="h-4 w-4 accent-blue-500 disabled:opacity-40"
            />
            <button
              onClick={() => toggle(node)}
              className="w-5 text-zinc-500 hover:text-zinc-200"
              title={isOpen ? t("collapse") : t("expand")}
            >
              {isOpen ? "▾" : "▸"}
            </button>
          </div>
          <div style={{ paddingLeft: depth * 22 }} className="min-w-0">
            {folderInfo(node, st, covered, isRoot)}
          </div>
          {modeSelect(
            node,
            covered,
            isBusy,
            "w-full rounded-lg border border-zinc-700 bg-zinc-900 px-2 py-1 text-xs text-zinc-200 disabled:opacity-50",
          )}
          <div className="text-right text-xs text-zinc-400" title={sz ? t("objectsTooltip", { n: sz.count }) : undefined}>
            {sizeText}
          </div>
          <div>
            <StatusBadge status={node.setting ? st : null} />
          </div>
          <span className="text-xs text-zinc-500">{fmtTime(st?.lastSync ?? null)}</span>
          <div className="flex justify-end">{syncButton}</div>
        </div>

        {/* layout compacto (< 1280px, meia tela): cartão em duas linhas */}
        <div
          className={`border-t border-zinc-800/60 px-2 py-2.5 xl:hidden ${isRoot ? "bg-blue-500/5" : ""} ${
            covered ? "opacity-50" : ""
          }`}
        >
          <div className="flex items-start gap-2">
            <div className="flex h-7 shrink-0 items-center gap-1.5">
              <input
                type="checkbox"
                checked={selected.has(node.relpath)}
                disabled={covered}
                onChange={() => toggleSelect(node.relpath)}
                title={covered ? t("coveredCheckboxTitle") : t("selectCheckboxTitle")}
                className="h-4 w-4 accent-blue-500 disabled:opacity-40"
              />
              <button
                onClick={() => toggle(node)}
                className="w-5 text-zinc-500 hover:text-zinc-200"
                title={isOpen ? t("collapse") : t("expand")}
              >
                {isOpen ? "▾" : "▸"}
              </button>
            </div>
            <div className="min-w-0 flex-1" style={{ paddingLeft: Math.min(depth * 14, 84) }}>
              {folderInfo(node, st, covered, isRoot)}
            </div>
            <div className="flex shrink-0 items-center gap-1.5">
              <StatusBadge status={node.setting ? st : null} />
              {syncButton}
            </div>
          </div>
          <div
            className="mt-1.5 flex flex-wrap items-center gap-x-3 gap-y-1.5"
            style={{ paddingLeft: 44 + Math.min(depth * 14, 84) }}
          >
            {modeSelect(
              node,
              covered,
              isBusy,
              "w-44 max-w-full rounded-lg border border-zinc-700 bg-zinc-900 px-2 py-1 text-xs text-zinc-200 disabled:opacity-50",
            )}
            <span className="text-xs text-zinc-400" title={sz ? t("objectsTooltip", { n: sz.count }) : undefined}>
              {sizeText}
            </span>
            <span className="text-xs text-zinc-500">{fmtTime(st?.lastSync ?? null)}</span>
          </div>
        </div>

        {isOpen && (
          <div>
            {children === undefined && loading.has(isRoot ? "" : node.relpath) && (
              <p className="py-1.5 text-xs text-zinc-600" style={{ paddingLeft: 8 + (depth + 1) * 22 + 28 }}>
                {t("loading")}
              </p>
            )}
            {children?.map((c) => renderRow(c, depth + 1))}
            {children?.length === 0 && (
              <p className="py-1.5 text-xs text-zinc-600" style={{ paddingLeft: 8 + (depth + 1) * 22 + 28 }}>
                {t("noSubfolders")}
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
      <div className="border-b border-zinc-800 px-4 py-3 xl:px-6 xl:py-4">
        <div className="flex items-start justify-between gap-3">
          <h2 className="min-w-0 break-words text-lg font-semibold text-zinc-100">{bucket.name}</h2>
          <div className="flex shrink-0 gap-2">
            <button
              onClick={() => api.openLocal(bucket.id)}
              className="rounded-lg border border-zinc-700 px-3 py-1.5 text-xs text-zinc-300 hover:bg-zinc-800"
            >
              {t("openLocal")}
            </button>
            <button
              onClick={refresh}
              className="rounded-lg border border-zinc-700 px-3 py-1.5 text-xs text-zinc-300 hover:bg-zinc-800"
            >
              {t("refresh")}
            </button>
          </div>
        </div>
        <p className="mt-0.5 text-xs text-zinc-500">
          {bucket.provider} · {bucket.bucket}
          {bucket.region ? ` · ${bucket.region}` : ""} · local:{" "}
          <span className="break-all">{resolvedRoot}</span>
          <button
            onClick={() => setShowPathEditor(true)}
            className="ml-2 rounded border border-zinc-700 px-1.5 py-0.5 text-[10px] text-zinc-400 hover:bg-zinc-800"
            title={t("changePathTitle")}
          >
            {t("changePath")}
          </button>
        </p>
      </div>

      {error && (
        <pre className="mx-4 mt-3 max-h-32 overflow-y-auto whitespace-pre-wrap rounded-lg border border-red-500/30 bg-red-500/10 p-3 text-xs text-red-400 xl:mx-6 xl:mt-4">
          {error}
        </pre>
      )}
      {toast && (
        <div className="mx-4 mt-3 flex items-center justify-between rounded-lg border border-blue-500/30 bg-blue-500/10 px-3 py-2 text-xs text-blue-300 xl:mx-6 xl:mt-4">
          <span>{toast}</span>
          <button onClick={() => setToast(null)} className="ml-3 text-blue-400 hover:text-blue-200">
            ✕
          </button>
        </div>
      )}

      <div className="flex-1 overflow-auto px-4 py-3 xl:px-6 xl:py-4">
        {rootNodes === undefined && !error && <p className="text-sm text-zinc-500">{t("listing")}</p>}

        {rootFiles > 0 && (
          <p className="mb-3 rounded-lg border border-amber-500/25 bg-amber-500/5 px-3 py-2 text-xs text-amber-400">
            {t("rootFilesHint", { n: rootFiles })}
          </p>
        )}

        {rootNodes && rootDirs.length > 0 && (
          <div className="mb-3 flex flex-wrap items-center gap-3 rounded-lg border border-zinc-800 bg-zinc-900/60 px-3 py-2 text-xs">
            <label className="flex cursor-pointer items-center gap-2 text-zinc-300">
              <input type="checkbox" checked={allSelected} onChange={selectAll} className="h-4 w-4 accent-blue-500" />
              {t("selectAll")}
            </label>
            <span className="text-zinc-500" title={selected.size > 0 ? t("objectsTooltip", { n: selCount }) : undefined}>
              {t("selectedCount", { n: selected.size })}
              {selected.size > 0 && (
                <span className="ml-2 font-medium text-zinc-300">
                  · {fmtBytes(selBytes)}
                  {selPending ? "…" : ""}
                </span>
              )}
            </span>
            {selected.size > 0 && (
              <>
                <select
                  value={bulkOption}
                  onChange={(e) => setBulkOption(e.target.value as FolderOption)}
                  className="rounded-lg border border-zinc-700 bg-zinc-900 px-2 py-1 text-xs text-zinc-200"
                >
                  {OPTIONS.map((o) => (
                    <option key={o.value} value={o.value}>
                      {o.label}
                    </option>
                  ))}
                </select>
                <button
                  onClick={applyBulk}
                  disabled={bulkBusy}
                  className="rounded-lg bg-blue-600 px-3 py-1 font-medium text-white hover:bg-blue-500 disabled:opacity-50"
                >
                  {bulkBusy ? t("applying") : t("applyTo", { n: selected.size })}
                </button>
                <button onClick={() => setSelected(new Set())} className="text-zinc-400 hover:text-zinc-200">
                  {t("clearSel")}
                </button>
              </>
            )}
          </div>
        )}

        <div>
          {rootNodes && (
            <div
              className={`hidden items-center gap-2 border-b border-zinc-700 pb-2 pl-2 pr-2 text-xs font-semibold text-zinc-400 xl:grid ${WIDE_COLS}`}
            >
              <span />
              <button onClick={() => cycleSort("name")} className="text-left hover:text-zinc-100" title={t("sortNameTitle")}>
                {t("colName")}{" "}
                <span className={sort?.key === "name" ? "text-blue-400" : "text-zinc-600"}>{sortArrow("name")}</span>
              </button>
              <span>{t("colMode")}</span>
              <button onClick={() => cycleSort("size")} className="text-right hover:text-zinc-100" title={t("sortSizeTitle")}>
                {t("colSize")}{" "}
                <span className={sort?.key === "size" ? "text-blue-400" : "text-zinc-600"}>{sortArrow("size")}</span>
              </button>
              <span>{t("colStatus")}</span>
              <span>{t("colLastSync")}</span>
              <span />
            </div>
          )}

          {rootNode && renderRow(rootNode, 0)}
          {rootNodes && rootNodes.length === 1 && rootFiles === 0 && (
            <p className="mt-2 text-sm text-zinc-500">{t("emptyBucket")}</p>
          )}
        </div>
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
