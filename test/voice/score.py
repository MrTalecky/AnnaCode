"""Score paired audio, retaining hashes and counts, never recording transcripts in git."""
import csv
import json
import re
import statistics
import sys
import unicodedata
from pathlib import Path


def words(s):
    return re.findall(r"[^\W_]+", unicodedata.normalize("NFKC", s).casefold().replace("ё", "е"))


def errors(ref, hyp):
    # Deterministic minimum edit path. Prefer matches, then substitutions on ties.
    last = [(i, 0, i, 0) for i in range(len(hyp) + 1)]
    for i, a in enumerate(ref):
        row = [(i + 1, i + 1, 0, 0)]
        for j, b in enumerate(hyp):
            d, deleted, inserted, replaced = last[j]
            diag = (d + (a != b), deleted, inserted, replaced + (a != b))
            d, deleted, inserted, replaced = last[j + 1]
            drop = (d + 1, deleted + 1, inserted, replaced)
            d, deleted, inserted, replaced = row[j]
            add = (d + 1, deleted, inserted + 1, replaced)
            row.append(min(diag, drop, add, key=lambda x: x[0]))
        last = row
    return last[-1]


def score(ref, row):
    if (ref["id"], ref["sha256"]) != (row["id"], row["sha256"]):
        raise ValueError(f"Unpaired recording {ref['id']}")
    source, result = words(ref["reference"]), words(row["text"])
    d, drops, inserts, substitutions = errors(source, result)
    hits = 0
    for term in ref["terms"]:
        target = words(term)
        hits += any(result[i:i+len(target)] == target for i in range(len(result)))
    return dict(n=len(source), errors=d, omissions=drops, additions=inserts,
                replacements=substitutions, exact=int(d == 0), terms=len(ref["terms"]), hits=hits,
                empty=int(not result), first=row["first"], first_compute=row["first_compute"], elapsed=row["elapsed"],
                init=row["init"], finish=row["finish"], duration=row["duration"])


def summary(rows):
    result = {k:sum(r[k] for r in rows) for k in (
        "n", "errors", "omissions", "additions", "replacements", "exact", "terms", "hits", "empty")}
    result["wer"] = round(100 * result["errors"] / result["n"], 2)
    result["previews"] = sum(r["first"] is not None for r in rows)
    for k in ("first", "first_compute", "elapsed", "init", "finish"):
        values = [r[k] for r in rows if r[k] is not None]
        result[k+"_median_ms"] = round(1000 * statistics.median(values), 2) if values else None
    for k in ("duration", "elapsed", "init"):
        result[k+"_s"] = round(sum(r[k] for r in rows), 3)
    return result


def compare(root):
    refs = json.loads((root / "data/corpus.json").read_text())
    if len(refs) != 100 or any(len({r[k] for r in refs}) != 100 for k in ("id", "sha256")):
        raise ValueError("Expected 100 distinct recordings")
    out = {}
    detail = [dict(id=r["id"], source=r["source"], sha256=r["sha256"]) for r in refs]
    for engine in ("whisper", "tiny"):
        rows = [json.loads(s) for s in (root / (engine+".jsonl")).read_text().splitlines()]
        if len(rows) != len(refs):
            raise ValueError(f"Incomplete run for {engine}")
        scores = [score(ref, row) for ref, row in zip(refs, rows)]
        for item, stats in zip(detail, scores):
            item[engine] = stats
        out[engine] = {group:summary([s for r, s in zip(refs, scores)
                                     if r["group"] in groups])
                       for group, groups in {"ru":["ru"], "en":["en"], "single":["single"],
                                             "switch":["switch"], "mixed":["single","switch"],
                                             "total":["single","switch","ru","en"]}.items()}
    return dict(summary=out, recordings=detail)


def export(report, directory):
    (directory / "summary.json").write_text(json.dumps(report["summary"], indent=2) + "\n")
    with (directory / "results.csv").open("w", newline="") as stream:
        writer = None
        for item in report["recordings"]:
            for engine in ("whisper", "tiny"):
                row = {k:item[k] for k in ("id", "source", "sha256")}
                row.update(engine=engine, **item[engine])
                if writer is None:
                    writer = csv.DictWriter(stream, row.keys(), lineterminator="\n")
                    writer.writeheader()
                writer.writerow(row)


if __name__ == "__main__":
    report = compare(Path(sys.argv[1]))
    if len(sys.argv) > 2:
        export(report, Path(sys.argv[2]))
    else:
        print(json.dumps(report["summary"], indent=2))
