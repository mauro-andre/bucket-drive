#!/usr/bin/env bash
# Publica o Bucket Drive no GHCR como imagem OCI + index no GitHub Pages.
# Uso: ./scripts/publish-ghcr.sh [--skip-build]
# Requer: .env na raiz do repo com GITHUB_USERNAME e GITHUB_TOKEN (write:packages).
# Roda no host ou dentro do toolbox (re-exec automático se faltar flatpak-builder).
set -euo pipefail
cd "$(dirname "$0")/.."

if ! command -v flatpak-builder >/dev/null 2>&1 && command -v toolbox >/dev/null 2>&1; then
  exec toolbox run -c bucket-drive "$0" "$@"
fi

for tool in flatpak-builder skopeo python3 git; do
  command -v "$tool" >/dev/null 2>&1 || { echo "ERRO: falta '$tool' (instale no toolbox: sudo dnf install skopeo flatpak-builder)"; exit 1; }
done

[ -f .env ] || { echo "ERRO: crie .env na raiz (copie .env.example e preencha). Nunca commite .env."; exit 1; }
set -a; . ./.env; set +a
: "${GITHUB_USERNAME:?defina GITHUB_USERNAME no .env}"
: "${GITHUB_TOKEN:?defina GITHUB_TOKEN no .env (escopo write:packages)}"

APP_ID="io.github.mauro_andre.bucket-drive"
BRANCH="stable"
ARCH="x86_64"
VERSION="$(python3 -c 'import json;print(json.load(open("package.json"))["version"])')"
REG="ghcr.io/${GITHUB_USERNAME}/bucket-drive"
PAGES_URL="https://${GITHUB_USERNAME}.github.io/bucket-drive"
REPO_DIR="${HOME}/.local/share/flatpak/repo"
STATE_DIR="${HOME}/dev-projects/bd-flatpak-state"
BUILD_DIR="${HOME}/dev-projects/bd-flatpak-build"
CREDS="${GITHUB_USERNAME}:${GITHUB_TOKEN}"

if [ "${1:-}" != "--skip-build" ]; then
  echo "==> build flatpak ($VERSION)"
  flatpak-builder --user --install --force-clean --disable-rofiles-fuse \
    --state-dir="$STATE_DIR" "$BUILD_DIR" "packaging/flatpak/${APP_ID}.yml"
fi

echo "==> export OCI layout"
OUT="$(mktemp -d /tmp/bucket-drive-oci.XXXXXX)"
trap 'rm -rf "$OUT"' EXIT
flatpak build-bundle --oci "$REPO_DIR" "$OUT/oci" "$APP_ID" "$BRANCH"

echo "==> push para $REG:$VERSION e :stable-$ARCH"
skopeo copy --format oci --dest-creds "$CREDS" "oci:$OUT/oci" "docker://$REG:$VERSION"
skopeo copy --format oci --dest-creds "$CREDS" "docker://$REG:$VERSION" "docker://$REG:stable-$ARCH"

echo "==> digest + labels da imagem"
DIGEST="sha256:$(skopeo inspect --raw --creds "$CREDS" "docker://$REG:$VERSION" | sha256sum | cut -d' ' -f1)"
META="$(skopeo inspect --config --creds "$CREDS" "docker://$REG:$VERSION")"

echo "==> gerando index + flatpakrepo + flatpakref + landing em docs/"
mkdir -p docs/index
DIGEST="$DIGEST" META="$META" REG="$REG" PAGES_URL="$PAGES_URL" APP_ID="$APP_ID" \
BRANCH="$BRANCH" VERSION="$VERSION" ARCH="$ARCH" GITHUB_USERNAME="$GITHUB_USERNAME" \
python3 - <<'PY'
import json, os
meta = json.loads(os.environ["META"])
labels = meta.get("Labels") or {}
arch = {"x86_64": "amd64", "aarch64": "arm64"}[os.environ["ARCH"]]
image = {
    "Tags": [os.environ["VERSION"], f"stable-{os.environ['ARCH']}"],
    "Digest": os.environ["DIGEST"],
    "MediaType": "application/vnd.oci.image.manifest.v1+json",
    "OS": meta.get("os", "linux"),
    "Architecture": meta.get("architecture", arch),
    "Labels": labels,
}
index = {"Registry": "https://ghcr.io", "Results": [
    {"Name": f"{os.environ['GITHUB_USERNAME']}/bucket-drive", "Images": [image], "Lists": []}
]}
open("docs/index/static", "w").write(json.dumps(index, indent=2) + "\n")

open("docs/bucket-drive.flatpakrepo", "w").write(f"""[Flatpak Repo]
Title=Bucket Drive
Url=oci+{os.environ['PAGES_URL']}
Comment=Sync de pastas locais com buckets S3 via rclone (tray)
GPGVerify=false
""")

open(f"docs/{os.environ['APP_ID']}.flatpakref", "w").write(f"""[Flatpak Ref]
Title=Bucket Drive
Name={os.environ['APP_ID']}
Branch={os.environ['BRANCH']}
Url=oci+{os.environ['PAGES_URL']}
IsRuntime=false
SuggestRemoteName=bucket-drive
RuntimeRepo=https://dl.flathub.org/repo/flathub.flatpakrepo
GPGVerify=false
""")

open("docs/index.html", "w").write(f"""<!doctype html>
<html lang="pt-BR"><meta charset="utf-8">
<title>Bucket Drive — instalação</title>
<meta name="viewport" content="width=device-width, initial-scale=1">
<style>
 body{{font-family:system-ui,sans-serif;max-width:760px;margin:40px auto;padding:0 16px;background:#111;color:#eee;line-height:1.5}}
 code,pre{{background:#1d1f21;color:#9cf;padding:2px 6px;border-radius:6px}}
 pre{{padding:12px;overflow-x:auto}}
 a{{color:#7aa2f7}}
</style>
<h1>🪣 Bucket Drive</h1>
<p>Sync de pastas locais com buckets S3 via rclone, na tray. Versão <code>{os.environ['VERSION']}</code> (x86_64).</p>
<h2>Instalar (qualquer computador Linux com Flatpak)</h2>
<pre>flatpak remote-add --user --if-not-exists --no-gpg-verify bucket-drive oci+{os.environ['PAGES_URL']}
flatpak install --user bucket-drive {os.environ['APP_ID']}</pre>
<p>O runtime GNOME vem do Flathub; adicione-o se ainda não tiver:</p>
<pre>flatpak remote-add --user --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo</pre>
<p>Ou clique para instalar com um passo: <a href="{os.environ['APP_ID']}.flatpakref">bucket-drive.flatpakref</a></p>
<h2>Atualizar</h2>
<pre>flatpak update --user {os.environ['APP_ID']}</pre>
<p>Código: <a href="https://github.com/{os.environ['GITHUB_USERNAME']}/bucket-drive">github.com/{os.environ['GITHUB_USERNAME']}/bucket-drive</a></p>
</html>
""")
print("docs/ gerado")
PY

echo "==> commit + push do index (Pages)"
git add docs
git commit -m "publish: $VERSION (index OCI + landing)" || echo "(nada novo para commitar)"
git push origin HEAD

echo "==> tentando tornar o package público via API"
curl -sf -X PATCH -H "Authorization: Bearer $GITHUB_TOKEN" \
  -H "Accept: application/vnd.github+json" \
  "https://api.github.com/user/packages/container/bucket-drive/visibility" \
  -d '{"visibility":"public"}' >/dev/null \
  && echo "package público ✓" \
  || echo "AVISO: torne o package público manualmente: GitHub → Packages → bucket-drive → Package settings → Change visibility → Public"

echo
echo "PRONTO. No outro computador:"
echo "  flatpak remote-add --user --if-not-exists --no-gpg-verify bucket-drive oci+$PAGES_URL"
echo "  flatpak install --user bucket-drive $APP_ID"
echo "(Pages precisa estar ativo: Settings → Pages → source: branch main, pasta /docs)"