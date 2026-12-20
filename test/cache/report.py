"""Aggregate cache_trial JSONL. Missing provider counters remain empty."""
import csv
import json
import statistics
import sys
from pathlib import Path

here = Path(__file__).parent
raw = here / 'requests.jsonl'
if len(sys.argv) > 1:
    root = Path(sys.argv[1])
    rows = []
    for phase in ('before', 'final', 'plain'):
        for model in ('qwen', 'luna'):
            for mode in ('standard', 'guided', 'auto'):
                path = root / f'{phase}-{model}-{mode}'
                for row in map(json.loads, path.read_text().splitlines()):
                    assert row['mode'] == mode and row['model'] == model
                    rows.append(dict(phase=phase, **row))
    assert sum('pass' in r for r in rows) == 54
else:
    rows = [json.loads(line) for line in raw.read_text().splitlines()]


def summarize(calls):
    def metric(name, aggregate=sum):
        values = [r[name] for r in calls]
        return aggregate(values) if None not in values else None
    read, tokens = metric('read'), metric('input')
    credits = metric('credits')
    return dict(calls=len(calls), ttft_ms=metric('ttft_ms', statistics.median),
                input=tokens, output=metric('output'), read=read, write=metric('write'),
                coverage=sum(r['read'] is not None for r in calls),
                hits=sum((r['read'] or 0) > 0 for r in calls) if read is not None else None,
                read_pct=round(100 * read / tokens, 2) if tokens and read is not None else None,
                credits=round(credits, 9) if credits is not None else None)


report = []
for model in ('qwen', 'luna'):
    for phase in ('before', 'final', 'plain'):
        run = [r for r in rows if r['model'] == model and r['phase'] == phase]
        for kind in ('code', 'repeat'):
            if phase == 'plain' and kind == 'repeat':
                continue
            group = [r for r in run if r.get('kind') == kind]
            print(model, phase, kind, summarize(group))
            if kind == 'code':
                print(model, phase, 'turns 2–3', summarize([r for r in group if r['turn'] > 1]))
            for mode in ('standard', 'guided', 'auto'):
                calls = [r for r in group if r['mode'] == mode]
                turns = [r for r in run if r['mode'] == mode and 'pass' in r]
                assert [r['turn'] for r in turns] == [1, 2, 3]
                if kind == 'code':
                    assert {r['turn'] for r in calls} == {1, 2, 3}
                if kind == 'repeat':
                    assert len(calls) == 2 and all(r['bytes'] == r['common_bytes'] for r in calls)
                passed = sum(r['pass'] and r['reads'] > 0 for r in turns)
                report.append(dict(model=model, phase=phase, mode=mode, kind=kind,
                                   passed=passed if kind == 'code' else None, **summarize(calls)))
if len(sys.argv) > 1:
    raw.write_text(''.join(json.dumps(r, separators=(',', ':'))+'\n' for r in rows))
with (here/'results.csv').open('w', newline='') as f:
    writer = csv.DictWriter(f, fieldnames=report[0], lineterminator='\n')
    writer.writeheader()
    writer.writerows(report)

if any(r['passed'] != 3 for r in report if r['kind'] == 'code'):
    sys.exit('One or more read trials failed. See results.csv')
