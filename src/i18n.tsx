import { createContext, useContext } from "react";

export type Lang = "en" | "pt-BR";

const en = {
  cancel: "Cancel",
  save: "Save",
  choose: "Choose…",
  globalError: "Error",
  globalPaused: "Paused",
  globalSyncing: "Syncing",
  globalIdle: "Idle",
  rcloneMissing: "rclone not found",
  rcloneInstallHint: "Install rclone:",
  pause: "⏸ Pause",
  resume: "▶ Resume",
  settings: "⚙ Settings",
  buckets: "Buckets",
  noBuckets: "No buckets registered yet.",
  addBucket: "+ Add bucket",
  emptyText:
    "Register an S3 bucket to choose which folders to sync — full sync for what you use daily, on-demand mount for large, rarely used files.",
  activeCount: "{n} active",
  errorCount: "{n} error(s)",
  removeBucketConfirm: 'Remove bucket "{name}"? Processes stop; local files are not deleted.',
  badgeIdle: "idle",
  badgeSyncing: "syncing",
  badgeStarting: "mounting",
  badgeMounted: "mounted",
  badgeError: "error",
  badgePaused: "paused",
  badgeOff: "—",
  addTitle: "Add S3 bucket",
  displayName: "Display name",
  provider: "Provider",
  region: "Region",
  endpoint: "Endpoint",
  bucketName: "Bucket",
  accessKey: "Access key",
  secretKey: "Secret key",
  keyringHint: "Stored in the system keyring (KWallet). Never in logs, argv or plaintext on disk.",
  localPath: "Local folder (root of this bucket)",
  localPathHint:
    "Any folder works — the bucket structure lives inside it. If it already has files, the first sync merges by newest.",
  localPathEmpty: "empty = ~/BucketDrive/{name}",
  testAdd: "Test & add",
  testing: "Testing connection…",
  openLocal: "Open local folder",
  refresh: "Refresh folders",
  listing: "Listing bucket folders…",
  rootFilesHint:
    '📄 {n} loose file(s) at the bucket root — to sync them, set 🌐 (root) to "Sync — this folder only" (or move them into a folder).',
  selectAll: "Select all (root)",
  selectedCount: "{n} selected",
  objectsTooltip: "{n} object(s) in bucket",
  applyTo: "Apply to {n}",
  applying: "Applying…",
  clearSel: "Clear",
  colName: "Name",
  colMode: "Mode",
  colSize: "Size",
  colStatus: "Status",
  colLastSync: "Last sync",
  sortNameTitle: "Sort by name: asc → desc → default",
  sortSizeTitle: "Sort by size: asc → desc → default",
  optOff: "Not syncing",
  optSyncFolder: "Sync — this folder only",
  optSyncSubtree: "Sync — with subfolders",
  optMountFolder: "Mount — this folder only",
  optMountSubtree: "Mount — with subfolders",
  root: "(root)",
  onlyLocal: "(local only)",
  onlyConfig: "(config only)",
  noSubfolders: "no subfolders",
  loading: "Loading…",
  syncNow: "Sync",
  emptyBucket: "No folders found at this bucket's root.",
  selectCheckboxTitle: "Select for bulk action",
  coveredCheckboxTitle: "Not selectable: covered by ancestor",
  expand: "Expand subfolders",
  collapse: "Collapse",
  mountBlockedTitle: "Mount options blocked: active folders inside this one",
  chooseModeTitle: "Choose what to do with this folder",
  confirmRootSync: "Full sync of the ROOT downloads the ENTIRE bucket to the local folder. Continue?",
  confirmSubtree:
    "This option covers subfolders: active folders inside the selection will be DEACTIVATED. Continue?",
  confirmMountToSync:
    "Mounts converted to sync: local folder recreated from the bucket (local cache erased). Continue?",
  bulkConfirmHeader: 'Apply "{option}" to {n} folder(s)?',
  toastApplied: "{n} applied",
  toastDeactivated: "{n} deactivated by coverage",
  toastProblems: "{n} not applied: {list}",
  changePath: "✎ change",
  changePathTitle: "Change this bucket's local folder",
  pathTitle: "Local folder — {name}",
  pathHint: "Root of this bucket's structure. Empty = default {path}.",
  pathWarn:
    "Changing the root stops this bucket's syncs and re-establishes the baseline in the new folder. If it is empty, the bucket content is downloaded again; if it already has the files (e.g. you moved the folder), bisync merges by newest. Mounts are remounted at the new path.",
  settingsTitle: "Settings",
  localRoot: "Local root folder",
  localRootHint: "Each bucket gets a subfolder named after it.",
  poll: "Remote poll (seconds)",
  pollHint:
    "S3 does not notify changes; the app runs bisync periodically to pull what other devices uploaded.",
  vfs: "VFS cache limit (mount)",
  rclonePath: "rclone path (empty = auto-detect)",
  language: "Language",
};

const ptBR: typeof en = {
  cancel: "Cancelar",
  save: "Salvar",
  choose: "Escolher…",
  globalError: "Erro",
  globalPaused: "Pausado",
  globalSyncing: "Sincronizando",
  globalIdle: "Idle",
  rcloneMissing: "rclone não encontrado",
  rcloneInstallHint: "Instale o rclone:",
  pause: "⏸ Pausar",
  resume: "▶ Retomar",
  settings: "⚙ Configurações",
  buckets: "Buckets",
  noBuckets: "Nenhum bucket cadastrado ainda.",
  addBucket: "+ Adicionar bucket",
  emptyText:
    "Cadastre um bucket S3 para escolher quais pastas sincronizar — sync completo para o que você usa sempre, mount on-demand para o que é grande e raro.",
  activeCount: "{n} ativa(s)",
  errorCount: "{n} erro(s)",
  removeBucketConfirm: 'Remover o bucket "{name}"? Os processos param; os arquivos locais não são apagados.',
  badgeIdle: "idle",
  badgeSyncing: "sincronizando",
  badgeStarting: "montando",
  badgeMounted: "mounted",
  badgeError: "erro",
  badgePaused: "pausado",
  badgeOff: "—",
  addTitle: "Adicionar bucket S3",
  displayName: "Nome de exibição",
  provider: "Provider",
  region: "Região",
  endpoint: "Endpoint",
  bucketName: "Bucket",
  accessKey: "Access key",
  secretKey: "Secret key",
  keyringHint: "Guardada no keyring do sistema (KWallet). Nunca vai para logs, argv ou disco em texto claro.",
  localPath: "Pasta local (raiz deste bucket)",
  localPathHint:
    "Qualquer pasta serve — a estrutura do bucket fica dentro dela. Se já tiver arquivos, o primeiro sync faz merge pelo mais recente.",
  localPathEmpty: "vazio = ~/BucketDrive/{name}",
  testAdd: "Testar e adicionar",
  testing: "Testando conexão…",
  openLocal: "Abrir pasta local",
  refresh: "Atualizar pastas",
  listing: "Listando pastas do bucket…",
  rootFilesHint:
    '📄 {n} arquivo(s) solto(s) na raiz do bucket — para sincronizá-los, configure a 🌐 (raiz) como "Sync — só esta pasta" (ou mova-os para uma pasta).',
  selectAll: "Selecionar todas (raiz)",
  selectedCount: "{n} selecionada(s)",
  objectsTooltip: "{n} objeto(s) no bucket",
  applyTo: "Aplicar a {n}",
  applying: "Aplicando…",
  clearSel: "Limpar",
  colName: "Nome",
  colMode: "Modo",
  colSize: "Tamanho",
  colStatus: "Status",
  colLastSync: "Última sync",
  sortNameTitle: "Ordenar por nome: asc → desc → padrão",
  sortSizeTitle: "Ordenar por tamanho: asc → desc → padrão",
  optOff: "Não sincronizar",
  optSyncFolder: "Sync — só esta pasta",
  optSyncSubtree: "Sync — com subpastas",
  optMountFolder: "Mount — só esta pasta",
  optMountSubtree: "Mount — com subpastas",
  root: "(raiz)",
  onlyLocal: "(só local)",
  onlyConfig: "(só na config)",
  noSubfolders: "sem subpastas",
  loading: "Carregando…",
  syncNow: "Sincronizar",
  emptyBucket: "Nenhuma pasta encontrada na raiz deste bucket.",
  selectCheckboxTitle: "Selecionar para ação em lote",
  coveredCheckboxTitle: "Não selecionável: coberto por ancestral",
  expand: "Expandir subpastas",
  collapse: "Recolher",
  mountBlockedTitle: "Opções de mount bloqueadas: há pastas ativas dentro desta",
  chooseModeTitle: "Escolha o que fazer com esta pasta",
  confirmRootSync: "Sync completo da RAIZ baixa o bucket INTEIRO para a pasta local. Continuar?",
  confirmSubtree:
    "Esta opção cobre as subpastas: as pastas ativas dentro da seleção serão DESATIVADAS. Continuar?",
  confirmMountToSync:
    "Mounts convertidos para sync: pasta local recriada a partir do bucket (cache local apagado). Continuar?",
  bulkConfirmHeader: 'Aplicar "{option}" a {n} pasta(s)?',
  toastApplied: "{n} aplicada(s)",
  toastDeactivated: "{n} desativada(s) por cobertura",
  toastProblems: "{n} não aplicada(s): {list}",
  changePath: "✎ mudar",
  changePathTitle: "Mudar pasta local deste bucket",
  pathTitle: "Pasta local — {name}",
  pathHint: "Raiz da estrutura deste bucket. Vazio = padrão {path}.",
  pathWarn:
    "Ao mudar a raiz, os syncs deste bucket param e o baseline é refeito na nova pasta. Se ela estiver vazia, o conteúdo do bucket será baixado de novo; se já tiver os arquivos (ex.: você moveu a pasta), o bisync faz o merge pelo mais recente. Mounts são remontados no novo caminho.",
  settingsTitle: "Configurações",
  localRoot: "Pasta local raiz",
  localRootHint: "Cada bucket ganha uma subpasta com seu nome.",
  poll: "Poll do remoto (segundos)",
  pollHint:
    "S3 não notifica mudanças; o app roda bisync periodicamente para puxar o que outros dispositivos subiram.",
  vfs: "Limite do cache VFS (mount)",
  rclonePath: "Caminho do rclone (vazio = autodetectar)",
  language: "Idioma",
};

export type TKey = keyof typeof en;
const DICTS: Record<Lang, typeof en> = { en, "pt-BR": ptBR };

const I18nContext = createContext<Lang>("en");

export function I18nProvider({ lang, children }: { lang: Lang; children: React.ReactNode }) {
  return <I18nContext.Provider value={lang}>{children}</I18nContext.Provider>;
}

export function useT() {
  const lang = useContext(I18nContext);
  return (key: TKey, params?: Record<string, string | number>): string => {
    let s = DICTS[lang][key];
    if (params) {
      for (const [k, v] of Object.entries(params)) s = s.replaceAll(`{${k}}`, String(v));
    }
    return s;
  };
}

export function useLang(): Lang {
  return useContext(I18nContext);
}

export function dateLocale(lang: Lang): string {
  return lang === "pt-BR" ? "pt-BR" : "en-US";
}