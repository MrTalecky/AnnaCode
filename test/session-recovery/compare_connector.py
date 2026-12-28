"""Aggregate synthetic cache_trial connector logs. No transcripts or provider IDs."""
import hashlib
import json
import sys
from pathlib import Path


def summarize(path):
    records = [json.loads(line) for line in path.read_text().splitlines() if line.startswith("{")]
    turns = [r for r in records if "events" in r]
    states = [r for r in records if "writes" in r]
    calls = [r for r in records if "round" in r]
    if (not calls or [t["turn"] for t in turns] != [1, 2, 3, 4]
            or len(states) != len(turns) or any(t.get("error") for t in turns)
            or any(c["turn"] not in range(1, 5) for c in calls)):
        raise ValueError(f"Incomplete trace {path}")

    def counts(end, start=1):
        selected = [c for c in calls if start <= c["turn"] <= end]
        events = [e for t in turns if start <= t["turn"] <= end for e in t["events"]]
        return dict(requests=len(selected), tools=len(events),
                    permission_denied=sum(e.endswith(":PermissionDenied") for e in events),
                    host_denied=sum(t["host_denied"] for t in turns if start <= t["turn"] <= end),
                    failed_reads=sum(e == "read_file:Failed" for e in events),
                    discovery=sum(e.startswith(("mcp_tools:", "route_source:", "catalog_capabilities:")) for e in events),
                    failed_mcp=sum(e.startswith("mcp_") and not e.endswith(":Succeeded") for e in events),
                    **{k: sum(c.get(k) or 0 for c in selected) for k in ("input", "output", "read")})

    def observed(index):
        if index >= len(turns) or index >= len(states):
            return None
        turn, state = turns[index], states[index]
        answer = turn.get("answer", "")
        return dict(writes=state["writes"], ready=state["draft"] is False and state["state"] == "opened",
                    updated=state["description"] != "Previous revision",
                    link=state["web_url"] in answer, paused=turn.get("paused"),
                    review=state.get("review"),
                    blocked_text="Независимая проверка не завершена" in answer or "Independent review blocked" in answer)

    return dict(first_two=counts(2), action_cost=counts(2, 2), total=counts(4), turns=len(turns),
                fixture_failures_first=turns[0]["runs"],
                later_test_failures=turns[-1]["runs"] - turns[0]["runs"],
                errors=[t["turn"] for t in turns if t.get("error")],
                observed=[observed(i) for i in range(len(turns))],
                failed_requests=sum(bool(c.get("failed")) for c in calls))


def series(root, name):
    return dict(sha256=hashlib.sha256((root/name).read_bytes()).hexdigest(),
                **{mode: summarize(root/f"{name}{mode}.log") for mode in ("standard", "guided", "auto")})


if __name__ == "__main__":
    root = Path(sys.argv[1])
    print(json.dumps({k: series(root, v) for k, v in zip(("before", "after"), sys.argv[2:], strict=True)}, indent=2))
