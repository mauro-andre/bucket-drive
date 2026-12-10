import type { FolderStatus } from "../types";
import { useT, type TKey } from "../i18n";

const STYLES: Record<string, { key: TKey; cls: string; pulse?: boolean }> = {
  idle: { key: "badgeIdle", cls: "bg-emerald-500/15 text-emerald-400 border-emerald-500/30" },
  syncing: { key: "badgeSyncing", cls: "bg-blue-500/15 text-blue-400 border-blue-500/30", pulse: true },
  starting: { key: "badgeStarting", cls: "bg-blue-500/15 text-blue-400 border-blue-500/30", pulse: true },
  mounted: { key: "badgeMounted", cls: "bg-purple-500/15 text-purple-400 border-purple-500/30" },
  error: { key: "badgeError", cls: "bg-red-500/15 text-red-400 border-red-500/30" },
  paused: { key: "badgePaused", cls: "bg-amber-500/15 text-amber-400 border-amber-500/30" },
  disabled: { key: "badgeOff", cls: "bg-zinc-500/10 text-zinc-500 border-zinc-600/30" },
};

export default function StatusBadge({ status }: { status: FolderStatus | null }) {
  const t = useT();
  const s = STYLES[status?.state ?? "disabled"] ?? STYLES.disabled;
  return (
    <span
      className={`inline-flex items-center gap-1.5 rounded-full border px-2.5 py-0.5 text-xs font-medium ${s.cls}`}
      title={status?.lastError ?? status?.detail ?? undefined}
    >
      <span className={`h-1.5 w-1.5 rounded-full bg-current ${s.pulse ? "animate-pulse" : ""}`} />
      {t(s.key)}
    </span>
  );
}