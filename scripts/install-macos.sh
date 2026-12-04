#!/bin/sh
set -eu

usage() {
  cat <<'EOF'
Usage: sh scripts/install-macos.sh [--build-only] [--open]

Build AnnieCode from this checkout and install it in ~/Applications.
Set ANNIECODE_INSTALL_DIR to choose a different installation directory.
Use --build-only to leave the app in Cargo's build directory.
Use --open to launch the app after verification.
EOF
}

fail() {
  printf '%s\n' "$*" >&2
  exit 1
}

build_only=false
open_app=false
for argument do
  case "$argument" in
    --build-only) build_only=true ;;
    --open) open_app=true ;;
    -h|--help) usage; exit 0 ;;
    *) fail "Unknown option: $argument. Use --help for usage." ;;
  esac
done

[ "$(uname -s)" = Darwin ] || fail 'The desktop installer requires macOS.'
xcode-select -p >/dev/null 2>&1 || fail 'Install Xcode Command Line Tools with xcode-select --install.'
for tool in git node npm rustc cargo cmake; do
  command -v "$tool" >/dev/null 2>&1 || fail "Missing $tool. See the macOS prerequisites in README.md."
done
node -e 'const [major, minor] = process.versions.node.split(".").map(Number); process.exit(major > 22 || (major === 22 && minor >= 12) ? 0 : 1)' \
  || fail 'Node.js 22.12 or newer is required. Put it on PATH and try again.'

cd "$(dirname "$0")/.."
install_dir=${ANNIECODE_INSTALL_DIR:-"$HOME/Applications"}
install_app="$install_dir/AnnieCode.app"
if [ "$build_only" = false ] && { [ -e "$install_app" ] || [ -L "$install_app" ]; }; then
  fail "AnnieCode already exists at $install_app. Move it or set ANNIECODE_INSTALL_DIR."
fi

metadata=$(cargo metadata --locked --no-deps --format-version 1)
target_dir=$(printf '%s' "$metadata" | node -p \
  'JSON.parse(require("node:fs").readFileSync(0, "utf8")).target_directory')
app="$target_dir/debug/bundle/macos/AnnieCode.app"

export CMAKE_POLICY_VERSION_MINIMUM=${CMAKE_POLICY_VERSION_MINIMUM:-3.5}
export MACOSX_DEPLOYMENT_TARGET=${MACOSX_DEPLOYMENT_TARGET:-11.0}
export APPLE_SIGNING_IDENTITY=${APPLE_SIGNING_IDENTITY:--}

npm ci
npm run desktop -- --ci
codesign --verify --deep --strict "$app"

if [ "$build_only" = false ]; then
  mkdir -p "$install_dir"
  staging_dir=$(mktemp -d "$install_dir/.anniecode-install.XXXXXX")
  trap 'rm -rf "$staging_dir"' EXIT
  ditto "$app" "$staging_dir/AnnieCode.app"
  codesign --verify --deep --strict "$staging_dir/AnnieCode.app"
  mv -n "$staging_dir/AnnieCode.app" "$install_dir/"
  [ ! -e "$staging_dir/AnnieCode.app" ] || fail "AnnieCode already exists at $install_app."
  app=$install_app
fi

printf 'AnnieCode app: %s\n' "$app"
if [ "$open_app" = true ]; then
  open "$app"
fi
