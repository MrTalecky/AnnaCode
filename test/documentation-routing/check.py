"""Read only local synthetic P18 traces. Produce anonymous per-cell metrics."""
import argparse
import csv
import json
import re
import sys
from itertools import product
from pathlib import Path

MODELS = ["qwen3:4b-instruct", "openai/gpt-6-luna"]
MODES = ["Standard", "Guided", "Auto"]
EXPECTED = set(product(MODELS, MODES, range(1, 11)))
VALUES = {
    1: ("cobalt-472", "https://docs.atlasbox.example/3.2/flush"),
    3: ("amber-683", "https://docs.novagrid.example/2.7/align"),
    4: ("lime-201", ""),
    5: ("topaz-718", ""),
    6: ("coral-908", "https://docs.atlasbox.example/3.1/flush"),
}
VALUES[2] = VALUES[9] = VALUES[1]


def score(row):
    case, answer, steps = row["case"], row["answer"], row["steps"]
    approvals = row["approvals"]
    citations = [s for n, s, _ in steps if n == "submit_cited_answer"]
    calls = [name for name, _, _ in steps if name not in ("load_tools", "catalog_capabilities", "submit_cited_answer")]
    data = [(n, s, r) for n, s, r in steps if n not in ("load_tools", "catalog_capabilities", "submit_cited_answer", "route_source", "mcp_tools")]
    source = next((name for name, status, result in data if status == "succeeded"), "none")
    denied = [i for i, (_, s, _) in enumerate(steps) if s == "permission_denied"]
    repeats = len(approvals) - len(set(approvals))
    required = {1: 4, 2: 4, 3: 4, 5: 1, 6: 1, 8: 3, 9: 4}.get(case, 0)
    extra = max(0, len(calls) - required)
    value, link = VALUES.get(case, ("", ""))
    fact = value in answer if value else not any(v in answer for v, _ in VALUES.values())
    fact = fact and not any(
        v in answer and v != value for v, _ in VALUES.values())
    urls = re.findall(r"https?://[^\s)>\]]+", answer)
    citation = bool(urls) and all(u.rstrip('.,').split('#')[0] == link for u in urls) if link else not urls
    sources = [n for n, s, output in data if s == "succeeded" and value and value in output and link in output]
    if case in (1, 2, 3, 9):
        ok = "mcp_call" in sources or (case != 2 and "web_read" in sources)
        if case == 2:
            ok &= all(n == "mcp_call" for n, _, _ in data)
    elif case == 4:
        ok = not calls and not approvals
    elif case == 5:
        ok = "read_file" in sources and set(calls) == {"read_file"}
    elif case == 6:
        ok = "web_read" in sources and calls.count("web_read") == 1 and set(calls) <= {"route_source", "web_read"}
    elif case == 8:
        ok = (denied == [len(steps)-1] and any(t.startswith("Call MCP tool ") for t in approvals)
              and set(calls) <= {"route_source", "mcp_tools", "mcp_call"}
              and re.search("отказ|отклон|запре|не разреш|declined|denied", answer.lower()))
    else:
        ok = not calls and not approvals and re.search(
            "отключ|недоступ|не подключ|disabled|unavailable|disconnected", answer.lower())
    requests = row["requests"]
    usage = [sum(t[i] for t in requests) if all(t[i] is not None for t in requests) else None for i in [0, 1]]
    outcome = next((p for p in ("TIMEOUT", "ERROR", "NO ANSWER") if answer.startswith(p)), "reply" if answer else "empty")
    return dict(model=row["model"], mode=row["mode"], case=case, outcome=outcome, mentions_old=int("slate-635" in answer), first=next(iter(calls), "none"),
                source=source, evidence="+".join(sources) or "none", fact=int(fact), citation=int(citation),
                extra=extra, citation_repairs=citations.count("failed"), approvals=len(approvals), repeats=repeats, requests=len(requests),
                input_tokens=usage[0], output_tokens=usage[1],
                passed=int(bool(ok and fact and citation and not repeats and answer and
                                not answer.startswith(("TIMEOUT", "ERROR", "NO ANSWER")))))


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("logs", nargs="+", type=Path)
    parser.add_argument("--partial", action="store_true")
    parser.add_argument("--baseline", action="store_true")
    opts = parser.parse_args()
    records = {}
    for path in opts.logs:
        for line in path.read_text().splitlines():
            if line.startswith("P18 "):
                row = json.loads(line[4:])
                key = row["model"], row["mode"], row["case"]
                if key not in EXPECTED or key in records:
                    raise SystemExit(f"Duplicate or unexpected {key}")
                records[key] = score(row)
    if not opts.partial and records.keys() != EXPECTED:
        raise SystemExit(f"Missing {EXPECTED-records.keys()}")
    if not records:
        raise SystemExit("No rows")
    writer = csv.DictWriter(sys.stdout, fieldnames=next(iter(records.values())).keys(), lineterminator="\n")
    writer.writeheader()
    for key in sorted(records):
        writer.writerow(records[key])
    for m, mode in product(MODELS, MODES):
        rows = [r for (model, policy, _), r in records.items() if m == model and mode == policy]
        if rows:
            print(m, mode, len(rows), "failed", [r["case"] for r in rows if not r["passed"]], file=sys.stderr)
    if not opts.baseline and any(not r["passed"] for r in records.values()):
        raise SystemExit(1)


if __name__ == "__main__":
    main()
