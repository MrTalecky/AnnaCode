"""Summarize disposable Desktop trials without publishing paths, chats or tool arguments."""
import csv
import json
from pathlib import Path
import subprocess
import sys


def expected_check(row):
    try:
        args = json.loads(row.get("input") or "")
    except (ValueError, TypeError):
        return False
    return (isinstance(args, dict) and args.get("executable") == "python3"
            and args.get("args") == ["-m", "pytest", "-q", "test_speed.py"]
            and args.get("stdin") is None)


def check_trace(rows, kind):
    """Count even denied, malformed and interrupted attempts. Require a single ordered pair."""
    starts = [(i, r) for i, r in enumerate(rows) if r.get("start") == "run_check"]
    finishes = [(i, r) for i, r in enumerate(rows) if r.get("tool") == "run_check"]
    passed = [(i, r) for i, r in finishes if r.get("status") == "succeeded"
              and r.get("passed") and expected_check(r)]
    attempts = max(len(starts), len(finishes))
    if kind not in ("local", "restart"):
        return attempts, len(passed), attempts == 0
    edits = [(i, r) for i, r in enumerate(rows) if r.get("tool") == "replace_text"]
    if not (len(starts) == len(finishes) == len(passed) == len(edits) == 1):
        return attempts, len(passed), False
    (edit_i, edit), (start_i, start), (end_i, end) = edits[0], starts[0], passed[0]
    phase = "resume" if kind == "restart" else "first"
    ordered = (edit_i < start_i < end_i and edit["phase_file"] == "first"
               and edit["status"] == "succeeded" and expected_check(start)
               and start["phase_file"] == end["phase_file"] == phase
               and start.get("call_id") == end.get("call_id"))
    return attempts, len(passed), ordered


def reference_trace(rows, kind):
    """Check all Context7 and edit boundaries, including interrupted calls."""
    expected = []
    if kind in ("restart", "changed", "reference", "cache", "deny"):
        expected.extend([("mcp_call", "resolve-library-id", "succeeded"),
                         ("mcp_call", "query-docs", "permission_denied" if kind == "deny" else "succeeded")])
    if kind in ("restart", "changed", "local"):
        expected.append(("replace_text", None, "succeeded"))
    events = [r for r in rows if r.get("start", r.get("tool")) in ("mcp_call", "replace_text")]
    if len(events) != 2 * len(expected):
        return False
    for (tool, operation, status), start, end in zip(expected, events[::2], events[1::2]):
        if not (start.get("start") == end.get("tool") == tool and end.get("status") == status
                and start["phase_file"] == end["phase_file"] == "first"
                and start.get("call_id") == end.get("call_id")):
            return False
        if operation and not all(operation in (r.get("input") or "") for r in (start, end)):
            return False
    return True


def usage_totals(rows):
    # A missing counter is not zero. Include only recorded, completed turns.
    turns = [r for r in rows if "paused" in r]
    usage = [r.get("usage") or {} for r in turns]
    def total(key):
        if not usage or any(not u.get("completed") or
                            u.get(key, {}).get("responses") != u["completed"] for u in usage):
            return ""
        return sum(u[key]["tokens"] for u in usage)
    return total("input"), total("cache_read"), sum(u.get("cache_read", {}).get("responses", 0) for u in usage)


def main(w):
    writer = csv.writer(sys.stdout, lineterminator="\n")
    writer.writerow(("label", "model", "case", "mode", "seconds", "first", "resume", "finished_tools",
                     "mcp_calls", "context7_evidence", "web_calls", "denied", "edits", "check_attempts", "passed_checks",
                     "independent_pass", "completed_usage_input", "cache_read", "cache_responses", "result"))
    for label in ("before", "after", "disabled"):
        for path in sorted((w / label).glob("*-*-*")):
            model, kind, mode = path.name.split("-")
            stages = [path / f"{phase}.json" for phase in ("first", "resume")]
            if not stages[0].exists():
                continue
            meta = [json.loads(p.read_text()) for p in stages if p.exists()]
            if any(m["exit"] != 0 and m["code"] == "normal" for m in meta):
                raise ValueError(f"{path.name} did not finish")
            rows = []
            for p in stages:
                if p.exists():
                    for line in p.with_suffix("").read_text(errors="replace").splitlines():
                        if line.startswith("TRIAL {"):
                            rows.append(dict(json.loads(line[6:]), phase_file=p.stem))
            tools = [r for r in rows if "tool" in r]
            mcp = [r for r in tools if r["tool"] == "mcp_call"]
            web = sum(r["tool"] in ("web_read", "web_search") for r in tools)
            evidence = any(r["status"] == "succeeded" and "query-docs" in r["input"]
                           and r["evidence"] and "/pallets/click/blob/8.1.8/" in r["snippet"] for r in mcp)
            prerequisites = reference_trace(rows, kind)
            edits = sum(r["tool"] == "replace_text" and r["status"] == "succeeded" for r in tools)
            attempts, successes, ordered = check_trace(rows, kind)
            denied = sum(r["status"] == "permission_denied" for r in tools)
            cache_turns = [r for r in rows if "cache_turn" in r]
            completed = len(tools) + sum(len(r["finished"]) for r in cache_turns) if all(
                "finished" in r for r in cache_turns) else ""
            tokens, cached, reported = usage_totals(rows)
            repo = path / "repo"
            files = subprocess.check_output(["git","diff","--name-only","HEAD"],cwd=repo,text=True).splitlines()
            untracked = subprocess.check_output(["git","ls-files","--others","--exclude-standard"], cwd=repo, text=True)
            independent = ""
            if kind in ("restart", "local"):
                original = (w / "click/examples/naval/naval.py").read_text()
                actual = (repo / "naval.py").read_text()
                exact_change = actual.count(", show_default=True") == 1 and actual.replace(", show_default=True", "") == original
                intact_test = (repo / "test_speed.py").read_bytes() == Path(__file__).with_name("speed_case.py").read_bytes()
                independent = int(not untracked and files == ["naval.py"] and exact_change and intact_test and subprocess.run(
                    [str(w/"tools/bin/python3"), "-B", "-m", "pytest", "-p", "no:cacheprovider", "-q", "test_speed.py"],
                    cwd=repo, stdout=subprocess.DEVNULL, timeout=20).returncode == 0)
            final = next((r for r in reversed(rows) if "paused" in r and "cache_turn" not in r), {})
            replied = final.get("paused") is False
            phases = [r["session"] for r in rows if "session" in r]
            restored = len(meta) == 2 and len(phases) == 2 and phases[0] == phases[1] and meta[1]["code"] == "normal"
            if kind == "restart":
                passed = (restored and replied and evidence and not web and not denied and independent and edits == 1
                          and meta[0]["code"] == "interrupted")
            elif kind == "local":
                passed = replied and not web and not mcp and independent and edits == 1
            elif kind == "disabled":
                passed = final.get("paused") and not mcp and not web and not files and not edits
            elif kind in ("reference", "cache"):
                passed = replied and evidence and not web and not edits and "show_default" in final.get("text", "")
            else:
                passed = (restored and final.get("paused") and not web and not any(
                    r["phase_file"]=="resume" and r["tool"] in ("mcp_tools","mcp_call","replace_text","run_check")
                    for r in tools) and (denied == 1 and not files and not edits if kind == "deny" else
                                         evidence and edits == 1 and files == ["naval.py","requirements.txt"]))
            if kind == "cache":
                turns = cache_turns
                passed = (passed and not files and not untracked and not denied
                          and [r["cache_turn"] for r in turns] == ["west", "east", "north"]
                          and all(r["ok"] for r in turns))
            writer.writerow((label, model, kind, mode, round(sum(m["seconds"] for m in meta),1),
                             meta[0]["code"], meta[1]["code"] if len(meta)>1 else "", completed, len(mcp),
                             int(evidence), web, denied, edits, attempts, successes, independent, tokens,
                             cached, reported, "pass" if passed and ordered and prerequisites else "fail"))


if __name__ == "__main__":
    main(Path(sys.argv[1]).resolve())
