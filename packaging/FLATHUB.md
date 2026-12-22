# Submissão ao Flathub — passo a passo

App-id: `io.github.mauro_andre.bucket-drive`
(o underscore no segmento do meio é o mangling oficial para o username GitHub
`mauro-andre`; o Flathub demangleia de volta na verificação via login GitHub).

## 1. Preparar o repo do app (já feito)

- [x] Metainfo AppStream bilíngue: `packaging/io.github.mauro_andre.bucket-drive.metainfo.xml`
- [x] Desktop file: `packaging/io.github.mauro_andre.bucket-drive.desktop`
- [x] Screenshots: `docs/screenshots/{main,bulk}.png` (gerados via `scripts/screenshot.mjs`)
- [x] LICENSE MIT
- [x] Fontes offline: `packaging/flatpak/{cargo,npm}-sources.json`
- [x] Manifesto: `packaging/flatpak/io.github.mauro_andre.bucket-drive.yml`
- [ ] **Pinar commit** no source git do manifesto (trocar `branch: main` por
      `commit: <sha do release>`), para build reprodutível.

## 2. Build local de validação (já feito)

```bash
toolbox run -c bucket-drive flatpak-builder --user --install --force-clean \
  --disable-rofiles-fuse --state-dir=../bd-flatpak-state ../bd-flatpak-build \
  packaging/flatpak/io.github.mauro_andre.bucket-drive.yml
flatpak run io.github.mauro_andre.bucket-drive
```

Testar dentro do sandbox: tray, keyring (KWallet), mounts via
`flatpak-spawn --host` (rclone empacotado, caminho host-side do /app),
notificações, single-instance.

Lint do Flathub (opcional, recomendado):
```bash
flatpak run --command=flatpak-builder-lint org.flatpak.Builder manifest \
  packaging/flatpak/io.github.mauro_andre.bucket-drive.yml
flatpak run --command=flatpak-builder-lint org.flatpak.Builder repo <repo-ostree>
```

## 3. Submissão

1. Fork de `flathub/flathub` no GitHub (conta `mauro-andre`).
2. No fork, criar branch/repo conforme o processo atual:
   `https://github.com/flathub/flathub/blob/master/CONTRIBUTING.md` —
   hoje: abrir PR em `flathub/flathub` adicionando o manifesto em
   `io.github.mauro_andre.bucket-drive.yml` (nome do arquivo = app-id).
   O bot cria o repo `flathub/io.github.mauro_andre.bucket-drive` após aceite.
3. No manifesto submetido: source git com `commit` pinado + as fontes offline
   (cargo/npm-sources.json) commitadas junto no repo do Flathub.
4. Review: permissões justificadas no PR:
   - `--filesystem=home`: pastas sync escolhidas livremente pelo usuário;
   - `--talk-name=org.freedesktop.Flatpak`: mounts FUSE no host (namespace do
     sandbox não propaga mounts); rclone empacotado, sem dependência de host;
   - `--talk-name=org.freedesktop.secrets`: credenciais no keyring;
   - `--share=network`: bisync/lsf falam com S3 de dentro do sandbox;
   - SNI/Notifications: tray via KSNI (D-Bus puro) e notificações;
   - `--own-name=io.github.mauro_andre.bucket-drive.*`: single-instance.
   - Binário rclone pré-compilado: justificar (artefato oficial upstream MIT,
     pinado por sha256; build Go offline exigiria vendor de centenas de módulos).
     Se o review recusar: alternativa é build Go da fonte com extensão golang
     + vendor, ou dependência de rclone do host (menos preferido).
5. Após aceite: login em flathub.org → Developer Portal → verificação via
   **login GitHub** (conta dona do repo `mauro-andre/bucket-drive`).
6. Build oficial roda no infra do Flathub; app aparece em flathub.org e nos
   clients (Discover/GNOME Software).

## 4. Quirks de sandbox (justificativas para o review)

- **Config/state em `$HOME` fixos** (`~/.config/bucket-drive`, `~/.local/state/bucket-drive`):
  o Flatpak redireciona `XDG_*` para `.var/app/<id>/`; o estado do sync (baselines,
  locks do bisync) precisa ser único entre métodos de instalação (toolbox/release/
  flatpak), senão baselines divergentes conflitam. `--filesystem=home` cobre.
- **Keyring**: `oo7::Keyring::host()` força o Secret Service do host (oo7 auto-escolhe
  file backend em sandbox); `--talk-name=org.freedesktop.secrets` cobre. Credenciais
  compartilhadas entre instalações, nunca em disco/argv.
- **Mounts FUSE no host**: o mount namespace do sandbox não propaga mounts para o
  host (pasta "vazia" no Dolphin). `flatpak-spawn --host` + `--talk-name=org.freedesktop.Flatpak`.
  O rclone usado é o **empacotado**, pelo caminho host-side do install
  (`~/.local/share/flatpak/app/<id>/current/active/files/bin/rclone` ou
  `/var/lib/flatpak/...`), validado via `flatpak-spawn --host test -f` (o install dir
  é mascarado dentro do sandbox). Sem dependência de rclone na máquina.
- **Tray**: backend KSNI (StatusNotifierItem via D-Bus puro em Rust, sem
  libappindicator/GTK no sandbox). Clique esquerdo chama Activate (abre/fecha a
  janela), clique direito abre o DBusMenu. Em Flatpak o ksni registra o item pelo
  nome único da conexão (sem `--own-name=org.kde.*`).
- **rclone pré-compilado**: artefato oficial upstream MIT pinado por sha256 (mesmo
  do script oficial de instalação); build Go offline exigiria vendor de centenas
  de módulos. Alternativa se o review recusar: build da fonte com extensão golang.

## 5. Manutenção

- Novo release: bump `version` no tauri.conf + metainfo `<release>`, regenerar
  sources se Cargo.lock/package-lock mudarem, pinar novo commit, PR no repo
  flathub do app.
- Screenshots: regenerar com `node scripts/screenshot.mjs` (vite `--mode mock`).