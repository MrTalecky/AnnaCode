#!/bin/sh
set -eu
cd "$(dirname "$0")/../.."
destination="$HOME/Library/Application Support/AnnaCode Optimization Pilot"
mkdir -p "$destination"
uv venv --allow-existing --python 3.12 "$destination/gepa-venv"
uv venv --allow-existing --python 3.12 "$destination/halo-venv"
uv pip install --python "$destination/gepa-venv/bin/python" gepa==0.1.4 openai==3.66.0
uv pip install --python "$destination/halo-venv/bin/python" halo-engine==0.3.5
build=$(mktemp)
trap 'rm -f "$build"' EXIT
cargo test -p harness-core --test goal_retention --no-run --message-format=json > "$build"
runner=$(python3 - "$build" <<'PY'
import json
import sys
with open(sys.argv[1]) as log:
    print(next(record["executable"] for line in log if (record := json.loads(line)).get("executable")
               and record["target"]["name"] == "goal_retention"))
PY
)
cp "$runner" "$destination/goal-retention"
cp evals/goal-retention/run_gepa.py evals/goal-retention/score.py evals/goal-retention/desktop_run.py evals/goal-retention/halo_report.py evals/goal-retention/cases.jsonl evals/goal-retention/halo-input.jsonl "$destination/"
