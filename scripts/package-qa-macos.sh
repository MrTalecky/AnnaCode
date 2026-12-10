#!/bin/sh
set -eu

source_root=$(git rev-parse --show-toplevel)
if [ -n "$(git -C "$source_root" status --porcelain)" ]; then
  echo 'Commit the approved source changes before packaging QA.' >&2
  exit 1
fi

revision=$(git -C "$source_root" rev-parse HEAD)
short_revision=$(git -C "$source_root" rev-parse --short HEAD)
branch=$(git -C "$source_root" branch --show-current)
timestamp=$(date -u +%Y%m%d%H%M%S)
version=$(node -e '
  const { version } = require(process.argv[1]);
  const match = /^(\d+)\.(\d+)\.(\d+)(?:[-+].*)?$/.exec(version);
  if (!match) throw new Error("Cannot determine the next QA version");
  console.log(`${match[1]}.${match[2]}.${Number(match[3]) + 1}-qa.${process.argv[2]}.g${process.argv[3]}`);
' "$source_root/src-tauri/tauri.conf.json" "$timestamp" "$short_revision")

qa_root=${ANNACODE_QA_DIR:-/private/tmp/annacode-latest-qa}
mkdir -p "$qa_root"
qa_root=$(cd "$qa_root" && pwd -P)
scratch=$(mktemp -d "$qa_root/.build.XXXXXX")
trap 'rm -rf "$scratch"' EXIT
destination="$qa_root/builds/$version"
if [ -e "$destination" ]; then
  echo "This QA version already exists: $version" >&2
  exit 1
fi

git -C "$source_root" archive "$revision" > "$scratch/source.tar"
tar -xf "$scratch/source.tar" -C "$scratch"
rm "$scratch/source.tar"
cd "$scratch"

# Cargo can otherwise reuse crates built from another checkout with older source mtimes.
find crates/harness-core/src src-tauri/src -name '*.rs' -exec touch {} +
if [ -x "$source_root/node_modules/.bin/tauri" ]; then
  mkdir node_modules
  for dependency in "$source_root"/node_modules/* "$source_root"/node_modules/.bin; do
    ln -s "$dependency" node_modules/
  done
else
  npm ci --no-audit --no-fund
fi

node -e '
  const fs = require("node:fs");
  const base = require("./src-tauri/tauri.conf.json");
  fs.writeFileSync("qa-config.json", JSON.stringify({
    productName: "AnnaCode QA",
    version: process.argv[1],
    identifier: "com.mrtalecky.annacode.latestqa",
    app: { windows: base.app.windows.map(window => ({ ...window, title: "AnnaCode QA" })) },
    plugins: { updater: { endpoints: [] } }
  }));
' "$version"

export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$qa_root/target}"
export APPLE_SIGNING_IDENTITY="${APPLE_SIGNING_IDENTITY:--}"
node_modules/.bin/tauri build --debug --bundles app --ci --config "$scratch/qa-config.json"

bundle="$CARGO_TARGET_DIR/debug/bundle/macos/AnnaCode QA.app"
installed="$destination/AnnaCode QA.app"
mkdir -p "$destination"
ditto "$bundle" "$installed"
codesign --verify --deep --strict "$installed"
actual_version=$(/usr/libexec/PlistBuddy -c 'Print CFBundleShortVersionString' "$installed/Contents/Info.plist")
test "$actual_version" = "$version"
node -e '
  const fs = require("node:fs");
  const [version, commit, branch, app, scratch, root] = process.argv.slice(1);
  const manifest = JSON.stringify({ version, commit, branch, app }, null, 2) + "\n";
  fs.writeFileSync(`${scratch}/latest.json`, manifest);
  fs.renameSync(`${scratch}/latest.json`, `${root}/latest.json`);
' "$version" "$revision" "$branch" "$installed" "$scratch" "$qa_root"
printf '%s\n' "$installed"
