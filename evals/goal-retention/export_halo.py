"""Export the saved synthetic Luna goal-retention runs to HALO canonical JSONL."""
import argparse
import hashlib
import json
from pathlib import Path

BASELINE = ("old-handoff", "local-only", "pipeline-pass", "late-steering",
            "failed-pipeline", "local-request")
FOLLOW_UP = ("pipeline-lookup-B", "pipeline-lookup-L", "live-steering",
             "compacted-steering", "post-steering-compaction", "changed-file-compaction")
EVENT_FIELDS = {
    "tool_started": ("name", "input"),
    "tool_finished": ("name", "status", "result"),
    "input_steered": ("id",),
    "context_compaction_started": (),
    "context_compacted": ("estimated_before", "estimated_after"),
}
# The source events have only ordering. Use a constant timestamp rather than inventing durations.
TIMESTAMP = "1970-01-01T00:00:00Z"


def identifier(value, size):
    return hashlib.sha256(value.encode()).hexdigest()[:size]


def span(case, event, name, attributes, parent=""):
    return {
        "trace_id": identifier(case, 32),
        "span_id": identifier(f"{case}/{event}", 16),
        "parent_span_id": parent,
        "name": name,
        "kind": "SPAN_KIND_INTERNAL",
        "start_time": TIMESTAMP,
        "end_time": TIMESTAMP,
        "status": {"code": "STATUS_CODE_UNSET"},
        "resource": {"attributes": {"service.name": "AnnaCode synthetic goal retention"}},
        "scope": {"name": "annacode.goal-retention"},
        "attributes": {"annacode.case": case, **attributes},
    }


def export(path):
    case = path.stem
    record = json.loads(path.read_text())
    root = span(case, "root", case, {
        "openinference.span.kind": "CHAIN",
        "input.value": json.dumps(record.get("case", {}).get("trace", [])),
        "output.value": json.dumps(record["answer"]),
        "annacode.model": record["model"],
        "annacode.expected": json.dumps(record.get("expected", record.get("case", {}).get("expected"))),
        "annacode.test_passed": record["passed"],
        "annacode.source": path.name,
    })
    yield root
    for index, event in enumerate(record["events"]):
        kind = event["type"]
        if kind in EVENT_FIELDS:
            fields = {
                name: event[name][:1200] if isinstance(event[name], str) else event[name]
                for name in EVENT_FIELDS[kind] if name in event
            }
            yield span(case, index, kind, {
                "openinference.span.kind": "TOOL" if kind.startswith("tool_") else "CHAIN",
                "annacode.event_index": index,
                "output.value": json.dumps(fields),
            }, root["span_id"])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--baseline", type=Path, required=True)
    parser.add_argument("--follow-up", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    paths = [root / f"{case}.jsonl"
             for root, cases in ((args.baseline, BASELINE), (args.follow_up, FOLLOW_UP))
             for case in cases]
    rows = [item for path in paths for item in export(path)]
    with args.output.open("x") as output:
        output.writelines(json.dumps(row) + "\n" for row in rows)


if __name__ == "__main__":
    main()
