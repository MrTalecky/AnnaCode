#!/bin/sh
# Build the isolated, relocatable runtime before Tauri seals the app and updater.
set -eu
cd "$(dirname "$0")/.."
command -v uv >/dev/null || { echo "Install uv to package GEPA and HALO." >&2; exit 1; }
src=evals/goal-retention
out=src-tauri/resources/optimization
mkdir -p "$out"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
root="$tmp/runtime"
mkdir -p "$root/python/bin" "$root/python/lib"
uv python install 3.12
python=$(uv python find --managed-python 3.12)
prefix=$(dirname "$(dirname "$python")")
cp "$python" "$root/python/bin/python3.12"
cp "$prefix/lib/libpython3.12.dylib" "$root/python/lib/"
rsync -a --exclude='__pycache__' --exclude=site-packages "$prefix/lib/python3.12/" "$root/python/lib/python3.12/"
for pkg in gepa halo; do
  uv pip install --no-deps --link-mode copy --python "$python" --target "$root/$pkg" -r "$src/$pkg-venv.txt"
  find "$root/$pkg/bin" -type f ! -name deno ! -name rg -delete
done
export DENO_DIR="$root/cache" DENO_NO_UPDATE_CHECK=1
"$root/halo/bin/deno" cache --no-config "$root/halo/engine/sandbox/runner.js"
test -s "$root/cache/npm/registry.npmjs.org/pyodide/0.29.3/pyodide.asm.wasm"
"$root/python/bin/python3.12" -IB scripts/optimization-wheels.py "$root"
cargo test --locked -p harness-core --test goal_retention --no-run --message-format=json > "$tmp/build"
runner=$("$python" -c 'import json,sys; print(next(r["executable"] for line in sys.stdin if (r:=json.loads(line)).get("executable") and r["target"]["name"]=="goal_retention"))' < "$tmp/build")
cp "$runner" "$root/goal-retention"
strip -S "$root/goal-retention"
codesign --force -s - "$root/goal-retention"
cp "$src/"*.py "$src/cases.jsonl" "$src/halo-input.jsonl" "$src/HALO-LICENSE.txt" "$root/"
"$root/python/bin/python3.12" -IB "$root/desktop_run.py" --self-test
COPYFILE_DISABLE=1 tar -czf "$tmp/runtime.tar.gz" -C "$root" .
mv "$tmp/runtime.tar.gz" "$out/runtime.tar.gz"
