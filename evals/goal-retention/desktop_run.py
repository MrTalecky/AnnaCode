"""Run both synthetic optimizers and write the desktop panel's versioned report."""
import json
import os
from pathlib import Path
import subprocess
import sys


def main():
    directory = Path(sys.argv[1])
    tools = Path(__file__).parent
    env = dict(os.environ)
    env.pop("INFERENCE_API_KEY", None)
    env.pop("INFERENCE_OTLP_ENDPOINT", None)
    env["OPENAI_API_KEY"] = env["ANNACODE_EVAL_OPENROUTER_KEY"]
    with (directory / "gepa.log").open("w") as log:
        subprocess.run(
            [sys.executable, str(tools / "run_gepa.py"), str(tools / "goal-retention"),
             str(directory / "gepa")],
            env=env, stdout=log, stderr=subprocess.STDOUT, check=True, timeout=360,
        )
    trace = directory / "halo-input.jsonl"
    trace.write_bytes((tools / "halo-input.jsonl").read_bytes())
    with (directory / "halo.md").open("w") as report, (directory / "halo.log").open("w") as log:
        subprocess.run(
            [str(tools / "halo-venv/bin/python"), str(tools / "halo_report.py"), str(trace)],
            env=env, stdout=report, stderr=log, check=True, timeout=120,
        )
    gepa = directory / "gepa"
    comparison = json.loads((gepa / "comparison.json").read_text())
    baseline = {case["id"]: case for case in comparison["seed"]}
    if not baseline or set(baseline) != {case["id"] for case in comparison["candidate"]}:
        raise ValueError("Incomplete holdout comparison")
    (directory / "report.json").write_text(json.dumps({
        "schema_version": 1,
        "model": "openai/gpt-6-luna",
        "run_id": directory.name,
        "halo": {
            "synthetic_traces": 12,
            "analysis": (directory / "halo.md").read_text().strip(),
        },
        "gepa": {
            "seed_policy": (gepa / "seed.txt").read_text().strip(),
            "candidate_policy": (gepa / "candidate.txt").read_text().strip(),
            "cases": [
                {"id": case["id"], "expected": case["expected"],
                 "baseline": baseline[case["id"]]["answer"], "candidate": case["answer"]}
                for case in comparison["candidate"]
            ],
        },
    }) + "\n")


if __name__ == "__main__":
    main()
