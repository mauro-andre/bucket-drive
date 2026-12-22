# bucket-drive

App desktop Linux (Fedora/KDE) fino, de tray, que sincroniza pastas locais com buckets S3 —
**rclone é o motor, o app é a casca** (tray, UI, watcher, orquestração). Sem servidor, sem
Nextcloud, sem encryption: arquivos legíveis no bucket, estrutura de pastas normal.

## UX

- Vive na system tray (StatusNotifierItem via KSNI). Clique esquerdo abre/fecha a janela
  (como o calendário do DMS); clique direito abre o menu. Ícone com status: idle / syncing / erro / pausado.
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
# gcc gcc-c++ make pkgconf nodejs npm rust cargo flatpak-builder
# (a tray em si usa KSNI via D-Bus puro em Rust; libappindicator fica só como
# feature herdada do tauri/tray-icon e não é carregada em runtime)

# rclone no host (script oficial instala em /usr/local/bin, gravável no ostree;
# ou extraia o RPM oficial para ~/.local/bin):
sudo -v ; curl https://rclone.org/install.sh | sudo bash

# dev (roda o app com display/tray reais via toolbox):
toolbox run -c bucket-drive npm install
toolbox run -c bucket-drive npm run tauri dev
```

O app procura o rclone em: caminho configurado → `$PATH` → `~/.local/bin` → `/usr/local/bin`.

## Uso diário (release + autostart)

```bash
toolbox run -c bucket-drive cargo build --release --manifest-path src-tauri/Cargo.toml
```

- Lançador: `~/.local/share/applications/bucket-drive.desktop` (menu do KDE);
- Autostart no login: `~/.config/autostart/bucket-drive.desktop`;
- Single-instance: segunda chamada foca a janela existente.

## Instalar em qualquer computador (GHCR)

O app é publicado como imagem OCI no **GHCR** (`ghcr.io/mauro-andre/bucket-drive`),
com um index no **GitHub Pages** deste repo. Requer Flatpak e o runtime GNOME
(vindo do Flathub). Arquitetura: x86_64.

```bash
# runtime (se ainda não tiver o remote flathub):
flatpak remote-add --user --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo

# remote do Bucket Drive + instalação:
flatpak remote-add --user --if-not-exists --no-gpg-verify bucket-drive \
  oci+https://mauro-andre.github.io/bucket-drive
flatpak install --user bucket-drive io.github.mauro_andre.bucket-drive

# atualizar:
flatpak update --user io.github.mauro_andre.bucket-drive
```

Ou um clique: baixe o `.flatpakref` em
<https://mauro-andre.github.io/bucket-drive/> e abra-o.

Cada máquina tem seu próprio config/keyring: cadastre o bucket pela UI em cada
uma; cada máquina sincroniza a pasta local dela.

## Publicar uma release (GHCR, sem Actions)

```bash
cp .env.example .env   # preencha GITHUB_USERNAME e GITHUB_TOKEN (write:packages)
chmod 600 .env         # e nunca commite .env
./scripts/publish-ghcr.sh            # build + export OCI + push GHCR + index no Pages
./scripts/publish-ghcr.sh --skip-build   # reaproveita o build local existente
```

Setup único no GitHub: **Settings → Pages → source: branch `main`, pasta `/docs`**;
após o primeiro push, torne o package **público** (Packages → bucket-drive →
Package settings → Change visibility), senão outros computadores não conseguem puxar.
O script tenta fazer isso via API e avisa se precisar do passo manual.

Nota: o GitHub Pages envia `Cache-Control: max-age=600`, então clientes Flatpak
podem levar até ~10 min para enxergar um index recém-publicado (máquinas que
nunca instalaram pegam na hora).

## Flatpak / Flathub

Manifesto em `packaging/flatpak/io.github.mauro_andre.bucket-drive.yml`
(app-id `io.github.mauro_andre.bucket-drive`, runtime GNOME 50).

```bash
# fontes offline (gerados uma vez, commitados):
python3 flatpak-cargo-generator.py src-tauri/Cargo.lock -o packaging/flatpak/cargo-sources.json
python3 flatpak-node-generator.py npm package-lock.json -o packaging/flatpak/npm-sources.json

# build local:
flatpak-builder --user --install --force-clean build-dir packaging/flatpak/io.github.mauro_andre.bucket-drive.yml
flatpak run io.github.mauro_andre.bucket-drive
```

Permissões e mecanismos: mounts FUSE rodam **no host** via `flatpak-spawn --host`
(usando o rclone empacotado pelo caminho host-side do `/app` — sem depender de
rclone instalado na máquina); bisync/lsf rodam dentro do sandbox com o rclone
empacotado; credenciais via `org.freedesktop.secrets`; tray via SNI.
Para submissão ao Flathub: pinar `commit` em vez de `branch`, screenshots em
`docs/screenshots/`, e PR no repo flathub/flathub.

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