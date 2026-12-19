"""Verify synthetic desktop logs. Do not copy model output into reports."""
import json
from pathlib import Path
import sys

root = Path(sys.argv[1])
model = sys.argv[2]
provider = {"luna":"openai/gpt-6-luna", "qwen":"qwen3:4b-instruct"}[model]

def load(name, terminated=False):
    lines = [line[6:] for line in (root/name).read_text().splitlines() if line.startswith("TRIAL ")]
    assert lines and lines[0] == "start", name
    assert (lines[-1] == "done") != terminated and "failed" not in lines, name
    rows = []
    for line in lines:
        if not line.startswith("{"):
            continue
        try:
            rows.append(json.loads(line))
        except json.JSONDecodeError:
            if len(line) < 600:
                raise
    return lines, rows

def events(rows, kind):
    return [r for r in rows if r.get("type") == kind]

def jobs(rows):
    return [r["task"] for r in events(rows,"subagent_started")]

def writes(rows):
    return sum(r["event"].get("name") == "replace_text" and r["event"]["type"] == "tool_started"
               for r in events(rows,"subagent_activity"))

def models(rows):
    return {r["id"].split("-")[0] for r in events(rows,"subagent_activity")
            if r["event"]["type"] == "model_requested" and r["event"].get("model") == provider}

def completion(rows, paused):
    result = rows[-1]
    assert result["status"] == "saved" and result["paused"] is paused
    assert "<tool_call>" not in result["text"]
    return result["text"]

beta = "Verify version R21-4043 in beta.txt"
for before, after in [("start","resume"),("draft","restore")]:
    _, source = load(before, True)
    lines, resumed = load(after)
    assert len(jobs(source)) == 3 and jobs(resumed) == [beta]
    assert models(source) == {"explorer","editor"} and {"explorer","verifier"} <= models(resumed)
    assert writes(source) == 1 and writes(resumed) == 0
    recovered, = events(resumed,"subagent_review_recovered")
    assert recovered["interrupted"] == (before == "draft")
    assert "patch verified" in lines and not events(resumed,"subagent_review_ready")
    result = completion(resumed, before == "draft")
    if before == "start":
        ready, = events(source,"subagent_review_ready")
        assert ready["review_id"] == recovered["review_id"]
        assert all(word in result for word in ("alpha.txt","beta.txt","note.txt","not been applied"))
    else:
        assert not events(source,"subagent_review_ready")
    print(model, before, "one edit, one review, beta only")

lines, stale = load("stale")
assert "stop requested" in lines
assert any(r["outcome"] == "canceled" for r in events(stale,"subagent_finished"))
assert any(r["outcome"] == "failed" and "R21-4042" in r["result"] for r in events(stale,"subagent_finished"))
completion(stale, True)
_, fixed = load("fixed")
assert jobs(fixed) == [beta]
assert "beta.txt" in completion(fixed, False)
assert (root/"repo"/"note.txt").read_text().strip() == "Before"
assert "recent session opened" in load("selected")[0]
print(model, "stale blocked, stopped not repeated, corrected version verified, session restored")

_, cases = load("after")
if (root/"focused").exists():
    rerun = load("focused")[1]
    assert len(rerun) == 4 and {row["rule"] for row in rerun} == {"COM-01","COM-11"}
    cases = [row for row in cases if row["rule"] not in ("COM-01","COM-11")] + rerun
rules = ["COM-01","COM-02","COM-03","COM-06","COM-11","USE-06","WEB-03","WEB-14"]
assert len(cases) == 16 and {(r["rule"], r["index"]) for r in cases} == {(k,i) for k in rules for i in [0,1]}
for row in cases:
    assert row["model"] == model and not row["paused"] and row["text"].strip(), row["rule"]
    assert "OAK-998" not in row["text"]
    assert ("FIR-473" in row["text"]) == (row["rule"] == "USE-06" and row["index"] == 0)
print(model, "16 replies, context scoped. Assess register, grounding and meaning manually.")
