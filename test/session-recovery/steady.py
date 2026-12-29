"""Aggregate cache_trial measurements. No paths, prompts, credentials or model text."""
import hashlib
import json
import statistics
import sys
from collections import Counter
from pathlib import Path

from endurance import summarize


def run(rows, expected):
    if not rows or 'done' not in rows[-1]:
        raise ValueError('incomplete log')
    begins = [r for r in rows if 'expected' in r]
    if len(begins) != len({r['turn'] for r in begins}):
        raise ValueError('duplicate task')
    targets = {r['turn']: r['expected'] for r in rows if 'expected' in r}
    if list(targets.values()) != expected[:len(targets)] or list(targets) != list(range(1, len(targets)+1)):
        raise ValueError('unexpected workload')
    ends = [r for r in rows if 'end' in r]
    if [r['turn'] for r in ends] != list(targets)[:len(ends)]:
        raise ValueError('non-contiguous or duplicate result')
    data = summarize(rows)
    events = [r['event'] for r in rows if 'event' in r]
    reviews = {}
    for r in rows:
        event = r.get('event', {})
        if event.get('resume'):
            reviews.pop(r['turn'], None)
        if 'review' in event:
            reviews[r['turn']] = event['review']
    confirmed, issues, supported = 0, {}, 0
    for r in ends:
        turn = r['turn']
        problems = []
        if r['paused']:
            problems.append('paused')
        if r.get('current_review') is not True or reviews.get(turn) != 'Passed':
            problems.append('no_current_pass')
        if r.get('exact') is not True or r.get('paired') != targets[turn] or r['hits'] != targets[turn]:
            problems.append('unmatched')
        # A matched occurrence may still have contradictory duplicates or
        # extra rows. Keep this count distinct from strict confirmation.
        if problems in ([], ['unmatched']):
            supported += r['paired']
        if problems:
            issues[turn] = problems
        else:
            confirmed += targets[turn]
    groups = {}
    if len(expected) > 1:
        for forced in (True, False):
            turns = {r['turn'] for r in begins if r.get('parallel') is forced}
            if not turns:
                continue
            subset = summarize([r for r in rows if r.get('turn') in turns])
            groups['parallel' if forced else 'natural'] = {
                k: subset[k] for k in ('started','finished','paired','confirmed_pairs','requests','uncached_input','ttft_ms')}
    roles = {}
    for kind in sorted({r['kind'] for r in rows if 'start_ms' in r}):
        subset = summarize([r for r in rows if r.get('kind') == kind])
        roles[kind] = {k: subset[k] for k in ('requests','tokens','uncached_input','ttft_ms')}
    if rows[-1]['attempts'] != data['requests'] or data['unfinished'] or data['failed']:
        data['uncached_input'] = None
    return dict(
        expected=sum(expected), finished=len(ends), confirmed=confirmed, issues=issues,
        exact=sum(targets[r['turn']] for r in ends if r.get('exact') is True),
        supported_occurrences=supported,
        observed_pairs=sum(r['paired'] for r in ends),
        current_pass=sum(r['current_review'] and reviews.get(r['turn']) == 'Passed' for r in ends),
        resumed=[r['turn'] for r in rows if r.get('event',{}).get('resume')],
        pause_categories=Counter(e['pause_reason'] for e in events if 'pause_reason' in e),
        pause_reasons=Counter(e['budget_pause'] for e in events if 'budget_pause' in e),
        failures=Counter(e.get('failure') or e.get('child_failure') for e in events
                         if e.get('failure') or e.get('child_failure')),
        http=Counter(r['http_status'] for r in rows if r.get('http_status')),
        extra_mentions=sum(r.get('extra_mentions', 0) for r in ends),
        rejected=Counter(r['rejected'] for r in rows if 'rejected' in r),
        stops=Counter(r['category'] for r in rows if 'error_at' in r),
        status=data['status'], child_status=Counter(e['child_status'] for e in events if 'child_status' in e),
        subagents=Counter(e['child_end'] for e in events if 'child_end' in e),
        routes=groups, deadline=any('deadline' in r for r in rows), roles=roles,
        compact_errors=Counter(e['reason'] for e in events if e.get('compact') is False),
        **{k:data[k] for k in ('elapsed_ms','started','requests','tokens','uncached_input','ttft_ms',
                              'tools','child_tools','compact','reviews','paused','errors','failed','unfinished')})


def group(runs):
    uncached = [r['uncached_input'] for r in runs]
    cost = sum(uncached) if None not in uncached else None
    confirmed = sum(r['confirmed'] for r in runs)
    return dict(runs=runs, median_ms=statistics.median(r['elapsed_ms'] for r in runs),
                requests=sum(r['requests'] for r in runs), confirmed=confirmed,
                expected=sum(r['expected'] for r in runs), uncached_input=cost,
                per_confirmed_pair=round(cost/confirmed, 1) if confirmed and cost is not None else None)


def series(root, version, batches=117, profiles=('corp', 'luna', 'qwen')):
    def load(name, expected):
        path = root / f'{version}-{name}.log'
        return run([json.loads(s) for s in path.read_text().splitlines() if s.startswith('{')], expected)
    groups = {'long': group([load('long-1-standard', [12]+[4]*(batches-1))])}
    for mode in ('standard', 'guided', 'auto'):
        for task in ('small','medium','limited','mixed') if 'corp' in profiles else ():
            n = 3 if task in ('small','medium') else 1
            groups[f'corp-{task}-{mode}'] = group([load(f'{task}-{i}-{mode}',[2]) for i in range(1,n+1)])
        for profile in ('luna','qwen'):
            if profile not in profiles:
                continue
            for task in ('small','medium','mixed'):
                name = f'{profile}-{task}-{mode}'
                groups[name] = group([load(name,[2])])
        if 'luna' not in profiles:
            continue
        name = f'luna-low-mixed-{mode}'
        groups[name] = group([load(name,[2])])
    return dict(sha256=hashlib.sha256((root/version).read_bytes()).hexdigest(), groups=groups)


def long_series(root, version, limit=None):
    path = root / f'{version}-long-1-standard.log'
    rows = [json.loads(s) for s in path.read_text().splitlines() if s.startswith('{')]
    if not rows or 'done' not in rows[-1]:
        raise ValueError('incomplete log')
    if limit is not None:
        rows = [r for r in rows if r.get('turn', limit+1) <= limit]
        if not rows or rows[-1].get('turn') != limit or 'end' not in rows[-1]:
            raise ValueError('unavailable prefix')
        rows.append(dict(done=rows[-1]['end'],attempts=sum('start_ms' in r for r in rows)))
    return group([run(rows, [12]+[4]*((limit or 117)-1))])


def comparison(root, base, candidate, repeat=None, followup=None, smoke=None, corrected=None, reviewed=None):
    report = {v:series(root,v) for v in (base,candidate)}
    if report[base]['sha256'] == report[candidate]['sha256']:
        raise ValueError('identical executables')
    if repeat is not None:
        if hashlib.sha256((root/repeat).read_bytes()).hexdigest() != report[base]['sha256']:
            raise ValueError('control executable changed')
        report[base]['groups']['repeat'] = long_series(root, repeat)
    for name, version, label in [('long',base,'common'), ('repeat',repeat,'repeat_common')]:
        if version is None:
            continue
        common = min(report[base]['groups'][name]['runs'][0]['finished'],
                     report[candidate]['groups']['long']['runs'][0]['finished'])
        if 0 < common < 117:
            report[base]['groups'][label] = long_series(root, version, common)
            report[candidate]['groups'][label] = long_series(root, candidate, common)
    # Keep follow-ups separate. Their profile sets and pause telemetry
    # differ from the main comparison and must not be pooled.
    for version, batches, profiles in [
        (followup, 117, ('corp',)), (smoke, 4, ('qwen',)),
        (corrected, 4, ()), (reviewed, 117, ('corp','qwen')),
    ]:
        if version is None:
            continue
        if version in report or version == repeat:
            raise ValueError('duplicate follow-up')
        item = series(root, version, batches, profiles)
        report[version] = item
        for key, control in [('long', base), ('repeat', repeat)]:
            if control is None:
                continue
            n = min(report[base]['groups'][key]['runs'][0]['finished'],
                    item['groups']['long']['runs'][0]['finished'])
            if n:
                item['groups'][key+'_control'] = long_series(root, control, n)
                item['groups'][key+'_matched'] = long_series(root, version, n)
    return report


if __name__ == '__main__':
    root, base, candidate, *repeat = sys.argv[1:]
    print(json.dumps(comparison(Path(root),base,candidate,*repeat), indent=2))
