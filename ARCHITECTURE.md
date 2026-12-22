# Arquitetura — bucket-drive

> rclone é o motor; o app é a casca (tray, UI, watcher, orquestração).

## Camadas

```
┌────────────────────────────────────────────────────┐
│ Frontend (React + TS + Tailwind, WebKitGTK)        │
│  sidebar buckets · navegador de pastas · settings  │
└───────────────▲────────────────────────────────────┘
                │ invoke (commands) + evento "statuses"
┌───────────────┴────────────────────────────────────┐
│ Backend Rust (Tauri 2)                             │
│  commands.rs  — API da UI                          │
│  engine.rs    — reconciliação de workers por pasta │
│  rclone.rs    — wrapper (lsf / bisync / mount)     │
│  secrets.rs   — keyring (oo7 → Secret Service)     │
│  config.rs    — config.json (fonte da verdade)     │
│  tray.rs      — SNI/KSNI, clique, menu, ícones     │
└───────────────▲────────────────────────────────────┘
                │ processos filhos (env vars RCLONE_CONFIG_*)
┌───────────────┴────────────────────────────────────┐
│ rclone (um processo por pasta ativa)               │
│  bisync (one-shot, disparado) · mount (longo)      │
└────────────────────────────────────────────────────┘
```

## Decisões

1. **Config como fonte da verdade.** `~/.config/bucket-drive/config.json` guarda buckets,
   pastas habilitadas e modos. `Engine::reconcile()` compara o desejado com os workers
   vivos e start/stop/restart. Mudou checkbox/modo → reconcilia.

2. **Credenciais fora do disco e do argv.** Secret Service (KWallet no KDE) via `oo7`.
   Cada invocação do rclone recebe um remote efêmero por env vars
   (`RCLONE_CONFIG_BD<ID>_TYPE/PROVIDER/REGION/ENDPOINT/ACCESS_KEY_ID/SECRET_ACCESS_KEY`)
   e `RCLONE_CONFIG=/dev/null` — o config pessoal do rclone (sync hourly da transição)
   nunca é tocado. Fallback: arquivo 0600 se não há Secret Service.

3. **Sync por pasta = `rclone bisync`**, com escopo por nó (`folder` = só arquivos
   diretos via filtros `- **/` `+ /*` `- **`; `subtree` = recursivo). Árvore navegável
   com expansão lazy; cobertura geral: ancestral `subtree` ou `mount` bloqueia
   descendentes. One-shot, disparado por:
   - watcher inotify (`notify`) com debounce de 4s;
   - poll global (padrão 300s, configurável, mínimo 30s);
   - botão "Sincronizar" / catch-up ao iniciar / resume do pause.
   Baseline (`--resync`) uma única vez por par, registrado em
   `~/.local/state/bucket-drive/baselines.json`. Modo do resync escolhido por segurança:
   local vazio → `path2` (remoto vence); senão → `newer` (merge).
   Conflitos: `--conflict-resolve newer --conflict-loser num` + notificação.
   **Supressão de feedback:** eventos do watcher durante o bisync e por 3s depois são
   ignorados (senão o próprio bisync dispararia o próximo). Eventos `Access` (leitura)
   também são ignorados.

4. **Mount por pasta = `rclone mount --vfs-cache-mode full`.** Processo longo vigiado;
   morte inesperada → remontagem com backoff (5s→60s). Cache VFS isolado por pasta em
   `~/.local/state/bucket-drive/vfs-cache/<bucket>/<pasta>` com limite configurável
   (padrão 10G). Pasta local precisa estar vazia (senão erro explícito na UI).
   Stop = SIGTERM (rclone desmonta limpo) → timeout 10s → SIGKILL + `fusermount3 -u`.
   Pause NÃO desmonta (pause = para de sincronizar, acesso continua).

5. **Tray SNI** (KSNI via D-Bus, `ItemIsMenu=false`). Clique esquerdo abre/fecha a
   janela (Activate); clique direito abre o menu: abrir config, pausar/retomar, abrir
   pasta local, sair. Ícone agregado: erro > pausado > sincronizando > idle.
   Fechar a janela esconde; sair só pelo menu (shutdown desmonta tudo antes).
   UI responsiva: sidebar + tabela em `>=1280px`; chips de buckets + cartões compactos
   em janelas estreitas (meia tela/coluna do niri).

6. **Layout local:** `<localRoot>/<nome-do-bucket>/<pasta>` (padrão `~/BucketDrive`).

7. **Kinoite/imutável:** dev dentro do toolbox `bucket-drive` (Wayland + DBus + home
   compartilhados → tray, notificações e KWallet funcionam). rclone no host via script
   oficial (`/usr/local/bin` é gravável no ostree) ou binário em `~/.local/bin`.
   Empacotamento futuro: Flatpak com runtime GNOME (inclui WebKit).

8. **Mounts FUSE rodam no HOST.** Dentro de container (toolbox/Flatpak), o mount namespace
   é separado — um mount feito lá dentro fica invisível no host (pasta "vazia" no Dolphin).
   O app detecta `/run/.containerenv` e spawna `rclone mount` via
   `flatpak-spawn --host --watch-bus` (env vars encaminhadas, SIGTERM encaminhado,
   rclone do host morre se o app morrer). `is_mounted`/unmount consultam os dois namespaces.
   Bisync/lsf rodam dentro do container mesmo (só filesystem, sem mount).

## Estado por pasta (evento `statuses`)

`disabled | idle | syncing | starting | mounted | error | paused` + `lastSync`,
`lastError`, `detail`. A UI recebe o mapa completo a cada mudança (simples e barato
para dezenas de pastas).

## Limitações conhecidas do esqueleto

- Bisync é considerado experimental pelo rclone; em produção real validar com dados
  descartáveis antes de apontar para o bucket principal. `--max-delete` padrão (50%)
  protege contra deleções em massa.
- Pastas aninhadas: o navegador lista só o 1º nível; escolher uma pasta sincroniza a
  subárvore inteira dela (bisync/mount recursivos). Seleção granular dentro de uma
  pasta = filtros `--include/--exclude` (futuro).
- Mount + edição offline não é suportado pelo VFS full da mesma forma que sync
  (mount escreve no cache e sobe ao fechar o arquivo; sem rede, o comportamento é do
  rclone). Para trabalho offline pesado, usar modo sync.
- Notificações: erro e conflito notificam na hora (por pasta); baseline notifica uma vez;
  sucesso com mudanças só entra no **resumo do ciclo de poll** (1 notificação agregada,
  e apenas se algo mudou). Sync quieto = silêncio. Watcher/manual fora de ciclo: sem
  notificação de sucesso (a UI mostra status/última sync).
- Sem single-instance lock ainda (duas instâncias = dois trays; evitar).