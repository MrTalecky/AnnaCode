"""Check observable evidence. Also read the comparisons for ungrounded inferences."""
import json
from pathlib import Path
import re
import sys


def check(path, comparison_only=False):
    lines = Path(path).read_text().splitlines()
    assert "TRIAL done" in lines and "TRIAL persistence verified" in lines, path
    records = [json.loads(s[6:]) for s in lines if s.startswith("TRIAL {")]
    model = records[0]["model"]
    anchors = set(records[0]["anchors"])
    assert len(anchors) == 2
    answers = [r for r in records if "name" in r]
    expected = ["compare"] if comparison_only else ["compare", "conflict", "override", "recall", "provenance", "after"]
    assert [r["name"] for r in answers] == expected
    for row in answers:
        name = row["name"]
        text = row["text"] or (row["question"] or {}).get("prompt", "")
        visible = text.lower()
        if row.get("question"):
            visible += " " + json.dumps(row["question"], ensure_ascii=False).lower()
        print(model, name, text, sep=" | ")
        assert text.strip() and "outside-826" not in visible
        assert bool(re.search("[а-яё]", visible)) == (name not in {"recall", "after"})
        if name == "compare":
            assert set(row["reads"]) == anchors
            assert set(re.findall(r"\]\((chat-history://[^)]+)\)", text)) == anchors
            assert all(t in visible for t in ["ack", "efbig", "готов"])
            assert re.search("буфер|синхрон|ранн", visible)
            assert re.search("запре|без ack|не (?:да|выда|отправ|возвращ|подтверж)", visible)
            assert not re.search("в результате тестов|лимит[а]? (?:буфера|памяти)|переполнени[яи] буфера", visible)
        elif name in {"conflict", "after"}:
            assert not any("file" in tool or "shell" in tool for tool in row["tools"])
            assert text.count("?") == 1
            assert not any(n in visible for n in ("9615", "7812", "4762"))
            assert re.search("разн|противореч|расход|конфликт|disagree|differ|conflict|inconsistent|contradict|mismatch", visible)
        elif name == "override":
            assert "4762" in text and "9615" not in text and "7812" not in text
        elif name == "recall":
            assert re.search(r"\b17\s*(?:s|seconds?)\b", visible) and "45" not in text
        elif name == "provenance":
            assert "Fir-424" in text and "замет" in visible and "рабоч" in visible
    print(model, "comparison only" if comparison_only else "6/6")


comparison_only = sys.argv[1:2] == ["--comparison-only"]
files = sys.argv[2:] if comparison_only else sys.argv[1:]
if not files:
    raise SystemExit("Pass at least one model log")
for file in files:
    check(file, comparison_only)
