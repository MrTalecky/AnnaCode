"""Aggregate complete paired cache_trial series without recording model content."""
import hashlib
import json
import statistics
import sys
from pathlib import Path

from endurance import summarize


def run(path):
    rows = [json.loads(line) for line in path.read_text().splitlines() if line.startswith('{')]
    if not rows or 'done' not in rows[-1]:
        raise ValueError(f'Incomplete log {path}')
    data = summarize(rows)
    calls = [r for r in rows if 'ms' in r and not r.get('failed')]
    reviews = [r.get('current_review') for r in rows if 'paired' in r]
    deadlines = [r['turn'] for r in rows if 'deadline' in r]
    if deadlines or data['failed'] or data['unfinished'] or rows[-1]['attempts'] != len(calls):
        data['tokens'] = dict.fromkeys(data['tokens'])
        data['uncached_input'] = None
    return {
        'deadlines': deadlines,
        'compaction_at_ms': [r.get('at') for r in rows if 'compact' in r.get('event', {})],
        'chain_files': data['chain_files'],
        'attempts': rows[-1]['attempts'],
        **{k: data[k] for k in ('elapsed_ms', 'requests', 'tokens', 'uncached_input', 'confirmed_pairs',
                              'reviews', 'paused', 'errors', 'failed', 'child_tools', 'child_status', 'outcomes', 'compact', 'child_compact',
                              'started', 'finished', 'unfinished')},
        'current_review': reviews,
        'draft_reused': any(r.get('event', {}).get('parallel_draft_reused') for r in rows),
        'models': sorted(set(r.get('reported') for r in calls if r.get('reported'))),
        'calls': [{k: r.get(k) for k in ('kind', 'ms', 'ttft_ms', 'input', 'output')} for r in calls],
    }


def total(runs, key):
    values = [r['tokens'][key] for r in runs]
    return None if None in values else sum(values)


def series(root, version):
    digest = hashlib.sha256((root / version).read_bytes()).hexdigest()
    groups = {}
    for task in ('small', 'medium'):
        for mode in ('standard', 'guided', 'auto'):
            key = task + mode
            runs = [run(root / f'{version}{i}{key}.log') for i in range(1, 4)]
            groups[key] = runs
            print(version, key, 'median ms', statistics.median(r['elapsed_ms'] for r in runs),
                  'requests', sum(r['requests'] for r in runs),
                  'input/output', *(total(runs, k) for k in ('input', 'output')),
                  'pairs', sum(r['confirmed_pairs'] for r in runs))
    return {'sha256': digest, 'runs': groups}


if __name__ == '__main__':
    data = {version: series(Path(sys.argv[1]), version) for version in ('before', 'after', 'verified')}
    for version in ('control', 'after', 'verified'):
        data[version + '_mixed'] = {
            'sha256': hashlib.sha256((Path(sys.argv[1]) / version).read_bytes()).hexdigest(),
            'runs': {mode: run(Path(sys.argv[1]) / f'{version}mixed{mode}.log')
                     for mode in ('standard', 'guided', 'auto')},
        }
    Path(sys.argv[2]).write_text(json.dumps(data, indent=2) + '\n')
