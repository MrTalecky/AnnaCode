#!/bin/sh
set -eu
: "${VOICE_DATA:?Set VOICE_DATA to the absolute path containing data/ and model files}"
binary=$(cargo test --locked -p annacode --bin annacode --no-run --message-format=json | python3 -c 'import json,sys
for line in sys.stdin:
    row=json.loads(line)
    if row.get("executable") and row["target"]["name"]=="annacode": print(row["executable"])')
fixtures="$PWD/test/voice"
cd src-tauri
for arm in "$@"; do
  unset VOICE_CONTEXT
  case "$arm" in
    tiny|whisper) engine=$arm ;;
    plain) engine=tiny ;;
    project|control) engine=tiny; export VOICE_CONTEXT="$fixtures/$arm.txt" ;;
    *) echo "Unknown voice run $arm" >&2; exit 1 ;;
  esac
  VOICE_ENGINE="$engine" VOICE_ARM="$arm" /usr/bin/time -l "$binary" --ignored --exact voice::bench::paired_replay --nocapture 2>"$VOICE_DATA/$arm.time"
done
