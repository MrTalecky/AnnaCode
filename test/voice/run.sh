#!/bin/sh
set -eu
: "${VOICE_DATA:?Set VOICE_DATA to the absolute path containing data/ and model files}"
binary=$(cargo test --locked -p annacode --bin annacode --no-run --message-format=json | python3 -c 'import json,sys
for line in sys.stdin:
    row=json.loads(line)
    if row.get("executable") and row["target"]["name"]=="annacode": print(row["executable"])')
cd src-tauri
for engine in "$@"; do
  VOICE_ENGINE="$engine" /usr/bin/time -l "$binary" --ignored --exact voice::bench::paired_replay --nocapture 2>"$VOICE_DATA/$engine.time"
done
