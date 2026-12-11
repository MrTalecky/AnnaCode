#!/bin/sh
set -eu

usage() {
  printf '%s\n' 'Usage: sh scripts/web-artifact.sh init <app-slug>' \
    '       sh scripts/web-artifact.sh bundle <generated-project-directory>' >&2
  exit 2
}

[ "$#" -eq 2 ] || usage
operation=$1
case "$operation" in init|bundle) ;; *) usage ;; esac

script_dir=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
upstream="$script_dir/vendor/web-artifacts-builder/scripts"
command -v node >/dev/null && command -v pnpm >/dev/null || {
  echo 'Install Node.js and pnpm before using Web Artifacts Builder.' >&2
  exit 1
}
node -e 'const [major, minor] = process.versions.node.split(".").map(Number); process.exit(major > 22 || major === 22 && minor >= 12 ? 0 : 1)' || {
  echo 'Use Node.js 22.12 or newer for the current Vite template.' >&2
  exit 1
}
export CI=1

if [ "$operation" = init ]; then
  name=$2
  case "$name" in ''|-*|*[!a-z0-9-]*) usage ;; esac
  staging=$(mktemp -d "${TMPDIR:-/tmp}/annacode-web-artifact.XXXXXXXX")
  staging=$(CDPATH= cd -- "$staging" && pwd -P)
  printf 'Builder workspace: %s\n' "$staging" >&2
  cd "$staging"
  bash "$upstream/init-artifact.sh" "$name" >&2
  cd "$name"
  # The upstream bootstrap uses the latest template, which now includes React 19
  # and an absolute favicon path Parcel cannot resolve.
  pnpm add --save-exact react@18.3.1 react-dom@18.3.1 >&2
  pnpm add -D --save-exact @types/react@18.3.28 @types/react-dom@18.3.7 annacode-typescript-parser@npm:typescript@5.9.3 >&2
  node <<'JS'
const fs = require("node:fs");
const html = fs.readFileSync("index.html", "utf8");
fs.writeFileSync("index.html", html.replace(/^[\t ]*<link rel="icon"[^>]+href="\/favicon\.svg"[^>]*>\r?\n/m, ""));
const manifest = JSON.parse(fs.readFileSync("package.json", "utf8"));
manifest["@parcel/resolver-default"] = { packageExports: true };
fs.writeFileSync("package.json", JSON.stringify(manifest, null, 2) + "\n");
JS
  : > .annacode-web-artifact
  printf '%s\n' "$staging/$name"
  exit 0
fi

cd -- "$2"
[ -f .annacode-web-artifact ] && [ -f package.json ] && [ -f index.html ] || {
  echo 'Choose a project created by Web Artifacts Builder.' >&2
  exit 1
}
if ! mkdir .annacode-builder-running; then
  echo 'A build is already active or the build directory is unavailable.' >&2
  exit 1
fi
# The upstream script replaces bundle.html. Keep the last good export if a rebuild fails.
published=no
started=no
finish_build() {
  if [ "$started" = yes ] && [ "$published" = no ]; then
    if [ -f .annacode-builder-running/bundle.html ]; then
      mv -f .annacode-builder-running/bundle.html bundle.html
    else
      rm -f bundle.html
    fi
  fi
  rm -f .annacode-builder-running/bundle.html
  rmdir .annacode-builder-running
}
trap finish_build EXIT
trap 'exit 1' HUP INT TERM
if [ -f bundle.html ]; then cp bundle.html .annacode-builder-running/bundle.html; fi
started=yes
bash "$upstream/bundle-artifact.sh" >&2
[ -s bundle.html ]
published=yes
printf '%s/bundle.html\n' "$(pwd -P)"
