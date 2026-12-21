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
  echo 'Use Node.js 22.12 or newer for the artifact builder.' >&2
  exit 1
}
export CI=1

if [ "$operation" = init ]; then
  name=$2
  case "$name" in ''|-*|*[!a-z0-9-]*) usage ;; esac
  staging=$(mktemp -d "${TMPDIR:-/tmp}/annacode-web-artifact.XXXXXXXX")
  staging=$(CDPATH= cd -- "$staging" && pwd -P)
  printf 'Builder workspace: %s\n' "$staging" >&2
  # Freeze the official builder's generated scaffolding. Re-running create-vite
  # and pnpm add for each request made identical TSX depend on today's registry.
  template="$script_dir/web-artifact-template"
  mkdir -p "$staging/$name/src"
  cd "$staging/$name"
  for file in index.html package.json pnpm-lock.yaml postcss.config.js tailwind.config.js tsconfig.json src/main.tsx src/index.css; do
    cp "$template/$file" "$file"
  done
  cp "$template/parcelrc.json" .parcelrc
  tar -xzf "$upstream/shadcn-components.tar.gz" -C src/
  printf '%s\n' 'export default function App() { return <main /> }' > src/App.tsx
  pnpm install --frozen-lockfile --ignore-scripts --prefer-offline >&2
  printf '%s\n' frozen-v1 > .annacode-web-artifact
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
if grep -qx frozen-v1 .annacode-web-artifact; then
  pnpm exec parcel build index.html --dist-dir dist --no-source-maps --no-autoinstall >&2
  pnpm exec html-inline dist/index.html > bundle.html
else
  # Preserve the CLI for legacy, manually maintained Vite projects.
  bash "$upstream/bundle-artifact.sh" >&2
fi
[ -s bundle.html ]
published=yes
printf '%s/bundle.html\n' "$(pwd -P)"
