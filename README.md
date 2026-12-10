# bucket-drive

App desktop Linux (Fedora/KDE) fino, de tray, que sincroniza pastas locais com buckets S3 —
**rclone é o motor, o app é a casca** (tray, UI, watcher, orquestração). Sem servidor, sem
Nextcloud, sem encryption: arquivos legíveis no bucket, estrutura de pastas normal.

## UX

- Vive na system tray (SNI/appindicator — KDE nativo). Ícone com status: idle / syncing / erro / pausado.
- Múltiplos buckets S3-compatible (AWS, Hetzner, DO, MinIO…).
- Navegador de pastas do bucket (`rclone lsf`) com **checkbox por pasta** e **modo por pasta**:
  - **Sync completo** — `rclone bisync` bidirecional, cópia local offline, watcher inotify + poll remoto.
  - **Mount on-demand** — `rclone mount --vfs-cache-mode full`: arquivos aparecem, só baixam ao abrir.
- Status por pasta (syncing / idle / mounted / erro / última sync) + notificações (conflito, erro, baseline).

## Stack

Tauri 2 (backend Rust) + React + TypeScript + Vite + Tailwind v4.
Credenciais no keyring (Secret Service → KWallet) via `oo7`, injetadas no rclone por env vars
`RCLONE_CONFIG_*` — **nunca em argv, log ou disco**. O config pessoal do rclone do usuário não é
tocado (`RCLONE_CONFIG=/dev/null` em toda invocação).

## Desenvolvimento (Fedora Kinoite — imutável)

Host imutável: nada de `rpm-ostree`. Toolchain vive no toolbox `bucket-drive` (Fedora 45):

```bash
# dependências de build já instaladas dentro do toolbox:
# webkit2gtk4.1-devel libappindicator-gtk3-devel openssl-devel librsvg2-devel
# gcc gcc-c++ make pkgconf nodejs npm rust cargo

# rclone no host (script oficial instala em /usr/local/bin, gravável no ostree):
sudo -v ; curl https://rclone.org/install.sh | sudo bash

# dev (roda o app com display/tray reais via toolbox):
toolbox run -c bucket-drive npm install
toolbox run -c bucket-drive npm run tauri dev
```

O app procura o rclone em: caminho configurado → `$PATH` → `~/.local/bin` → `/usr/local/bin`.

## Segurança do primeiro sync (bisync --resync)

O baseline inicial escolhe o lado vencedor com cuidado para **nunca apagar dados**:

- local vazio/inexistente + remoto com dados → `--resync-mode path2` (remoto vence, baixa tudo);
- remoto vazio + local com dados → `--resync-mode path1` (local vence, sobe tudo);
- ambos com dados → `--resync-mode newer` (vence o mais recente) + aviso.

Conflitos em regime normal: `--conflict-resolve newer --conflict-loser num`
(perdedor vira `arquivo.conflict1`), com notificação na tray.

## Roadmap

- [x] Esqueleto: tray + config de buckets + navegador de pastas (checkbox/modo) + bisync + mount
- [ ] Watcher inotify com debounce + poll remoto configurável
- [ ] Conflitos: UI de resolução dedicada
- [ ] Empacotamento: Flatpak (runtime GNOME inclui WebKit; rclone via `flatpak-spawn --host` ou bundle)
- [ ] S3 Events → SQS (poll eficiente, futuro)

Veja `ARCHITECTURE.md` para as decisões e o desenho interno.