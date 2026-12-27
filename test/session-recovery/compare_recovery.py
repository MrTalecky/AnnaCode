"""Aggregate cache_trial recovery traces without exporting any text or workspace IDs."""
import hashlib
import json
import sys
from pathlib import Path


def summarize(path):
    records = [json.loads(line) for line in path.read_text().splitlines() if line.startswith("{")]
    calls = [r for r in records if "round" in r]
    turns = [r for r in records if "events" in r]
    complete = [r["turn"] for r in turns if not r.get("error")] == [1, 2, 3, 4]
    counts = [r["runs"] for r in turns]
    evidence = [r.get("ci", False) and r.get("cause", False) for r in turns]
    events = [e for r in turns for e in r["events"]]
    report = complete and not turns[-1]["paused"] and evidence[-1] and counts[-1] > 0 and not any(
        e.startswith("run_check:") for e in turns[-1]["events"])
    categories = {"first_event_timeout", "stream_idle", "round_deadline", "gateway_unavailable",
                  "connect_failed", "stream_interrupted", "provider_timeout", "request_failed",
                  "incomplete_response", "provider_rejected", "generation_stopped", "stream_error"}
    kinds = [c.get("failure_kind") for c in calls if c.get("failed") and "failure_kind" in c]
    return dict(
        **({"failure_kinds": [k if isinstance(k,str) and k in categories else "unknown" for k in kinds]}
           if kinds else {}),
        **({"host_denied": sum(t["host_denied"] for t in turns)}
           if turns and all(type(t.get("host_denied")) is int for t in turns) else {}),
        complete=complete, runs=counts, ci_and_cause=evidence,
        ci=[r.get("ci", False) for r in turns], cause=[r.get("cause", False) for r in turns],
        provider_failures=sum(bool(c.get("failed")) for c in calls),
        rejected_plan_updates=events.count("record_task_progress:Failed"),
        paused=[r.get("paused") for r in turns], report=report,
        passed=report and counts == [1]*4 and all(evidence) and all(t["paused"] for t in turns[:3]),
        denied=events.count("run_check:PermissionDenied"), tools=len(events),
        calls=len(calls), **{k: sum(c.get(k) or 0 for c in calls)
                             for k in ("input", "output", "read", "ms")})


def compare(root, stages):
    result = {}
    for stage in stages:
        rows = {f"{model}-{mode}": summarize(root / f"{stage}-{model}-{mode}.log")
                for model in ("corp", "luna") for mode in ("standard", "guided", "auto")}
        digest = hashlib.sha256((root / stage).read_bytes()).hexdigest()
        result[stage] = dict(binary_sha256=digest, cases=rows)
        repeats = {}
        for case, row in rows.items():
            label = stage + "repeat" + case.replace("-", "")
            trace = root / f"{label}-{case}.log"
            if not row["complete"] and trace.exists():
                if hashlib.sha256((root / label).read_bytes()).hexdigest() != digest:
                    raise ValueError("Different binary in diagnostic retry")
                repeats[case] = summarize(trace)
        if repeats:
            result[stage]["separate_retries"] = repeats
    return result


if __name__ == "__main__":
    print(json.dumps(compare(Path(sys.argv[1]), sys.argv[2:]), indent=2))
