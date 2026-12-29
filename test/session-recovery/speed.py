"""Client throughput for serial cache_trial speed probes, excluding tool calls."""
import json
import statistics
import sys


def rates(row):
    tokens = row.get("output")
    first = row.get("ttft_ms")
    last = row.get("last_delta_ms")
    total = row["ms"]
    overall = tokens * 1000 / total if tokens and total > 0 else None
    # Streaming events can contain several tokens. This is a proxy only.
    stream = None
    if tokens and tokens > 1 and first is not None and last is not None and 0 <= first < last <= total:
        stream = (tokens - 1) * 1000 / (last - first)
    return overall, stream


def report(rows):
    calls = [r for r in rows if r.get("kind") == "speed" and "ms" in r and not r.get("failed")]
    def median(values):
        known = [v for v in values if v is not None]
        return round(statistics.median(known), 2) if known else None
    return dict(completed=len(calls), correct=sum(r.get("correct") is True for r in rows),
                first_ms=median(r.get("ttft_ms") for r in calls),
                total_ms=median(r["ms"] for r in calls),
                end_to_end_tps=median(rates(r)[0] for r in calls),
                stream_tps_estimate=median(rates(r)[1] for r in calls))


if __name__ == "__main__":
    with open(sys.argv[1]) as source:
        print(json.dumps(report([json.loads(line) for line in source if line.startswith("{")])))
