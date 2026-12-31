"""Paired TinyASR ablation. The decoder only gets the same visible labels for an entire arm."""
import csv
import hashlib
import json
import sys
from pathlib import Path

from score import score, summary

HERE = Path(__file__).parent
ARMS = ("baseline", "plain", "project", "control")


def check_context(arm, row):
    payload = (HERE / f"{arm}.txt").read_bytes() if arm in ("project", "control") else b""
    expected = hashlib.sha256(payload).hexdigest()
    if row.get("context_sha256", expected if arm == "baseline" else None) != expected:
        raise ValueError(f"Incorrect vocabulary for {arm}")


def compare(root, original=HERE / "results.csv"):
    refs = json.loads((root / "data/corpus.json").read_text())
    with original.open() as stream:
        old = [r for r in csv.DictReader(stream) if r["engine"] == "tiny"]
    if len(refs) != 100 or len(old) != len(refs) or len({r["sha256"] for r in refs}) != len(refs):
        raise ValueError("Expected 100 distinct original recordings")
    detail = []
    for r, saved in zip(refs, old):
        if any(saved[k] != r[k] for k in ("id", "sha256", "source")):
            raise ValueError("Recording or order differs from published corpus")
        detail.append(dict(id=r["id"], sha256=r["sha256"], group=r["group"]))
    for arm in ARMS:
        data = (root / f"{arm}.jsonl").read_text().splitlines()
        if len(data) != len(refs):
            raise ValueError(f"Incomplete run for {arm}")
        scores = []
        for ref, line, item, saved in zip(refs, data, detail, old):
            row = json.loads(line)
            check_context(arm, row)
            stats = score(ref, row)
            if arm == "baseline" and any(int(saved[k]) != stats[k] for k in
                                         ("n", "errors", "omissions", "hits", "terms", "empty")):
                raise ValueError("Baseline differs from original results")
            scores.append(stats)
            for k in ("errors", "omissions", "hits", "empty"):
                item[f"{arm}_{k}"] = stats[k]
        for group in ("ru", "en", "single", "switch", "mixed", "total"):
            rows = [s for r, s in zip(refs, scores) if group in (r["group"], "total")
                    or (group == "mixed" and r["group"] in ("single", "switch"))]
            print(arm, group, json.dumps(summary(rows)))
    return detail


if __name__ == "__main__":
    root = Path(sys.argv[1])
    detail = compare(root)
    with (root / "mixed.csv").open("w", newline="") as stream:
        writer = csv.DictWriter(stream, detail[0].keys(), lineterminator="\n")
        writer.writeheader()
        writer.writerows(detail)
