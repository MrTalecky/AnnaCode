"""Summarize cache_trial JSONL without printing paths, prompts or answers."""
import json
import math
import sys
from collections import Counter


def summarize(rows):
    calls = [r for r in rows if 'ms' in r and not r.get('failed')]
    failures = [r for r in rows if r.get('failed')]
    starts = sum('start_ms' in r for r in rows)
    events = [r['event'] for r in rows if 'event' in r]
    expected = {r['turn']: r['expected'] for r in rows if 'expected' in r}
    ends = [r for r in rows if 'hits' in r]
    def quantiles(key):
        values = sorted(r[key] for r in calls if r.get(key) is not None)
        return [values[math.ceil(q*len(values))-1] for q in (.5, .95)] if values else []
    def counts(key):
        return Counter(e[key] for e in events if key in e)
    return dict(
        elapsed_ms=max(r.get('done', r.get('end', r.get('at', 0))) for r in rows),
        started=len(expected), finished=len(ends),
        paused=[r['turn'] for r in ends if r['paused']],
        incomplete=[r['turn'] for r in ends if r['hits'] != expected[r['turn']]],
        errors=[r['turn'] for r in rows if 'error_at' in r],
        expected_finished=sum(expected[r['turn']] for r in ends),
        hits=sum(r['hits'] for r in ends),
        requests=starts, responses=len(calls), failed=Counter(r['failure_kind'] for r in failures),
        unfinished=starts-len(calls)-len(failures),
        paired=sum(r['paired'] for r in ends) if ends and all('paired' in r for r in ends) else None,
        tokens={k:sum(r[k] for r in calls) if calls and all(r.get(k) is not None for r in calls) else None for k in ('input','output','read')},
        ttft_ms=quantiles('ttft_ms'), latency_ms=quantiles('ms'),
        cumulative_request_ms=sum(r['ms'] for r in calls),
        tools=counts('tool'), status=counts('status'), compact=counts('compact'),
        children=sum('child_start' in e for e in events), outcomes=counts('child_end'),
        child_requests=sum('child_request' in e for e in events),
        child_tools=counts('child_tool'), child_status=counts('child_status'))


if __name__ == '__main__':
    limit = int(sys.argv[2]) if len(sys.argv)>2 else None
    with open(sys.argv[1]) as f:
        rows = [json.loads(line) for line in f if line.startswith('{')]
    if limit:
        rows = [r for r in rows if r.get('turn', limit+1) <= limit]
    print(json.dumps(summarize(rows)))
