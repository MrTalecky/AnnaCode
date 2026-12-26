"""Aggregate cache_trial JSONL by suite and mode without storing raw model content."""
import argparse
import json
from pathlib import Path


def summarize(path, expected, model, mode):
    rows = [json.loads(line) for line in path.read_text().splitlines() if line.strip()]
    answers = [r for r in rows if 'pass' in r]
    if ([a['turn'] for a in answers] != list(range(1, expected + 1))
            or any(a['model'] != model or a['mode'] != mode for a in answers)):
        raise ValueError(f'Incomplete or mismatched trial in {path}')
    samples = [r for r in rows if 'round' in r]
    if any(r.get('kind') not in ('code', 'repeat') and r.get('fault') != 'first_event_timeout'
           or r.get('model', model) != model or r.get('mode', mode) != mode
           or r.get('turn') not in range(1, expected + 1) for r in samples):
        raise ValueError(f'Unexpected trial sample in {path}')
    groups = [samples] if path.name.endswith(('-JOURNAL', '-CHAIN')) else [
        [r for r in samples if r['turn'] == turn] for turn in range(1, expected + 1)]
    for group in groups:
        if not group or [r['round'] for r in group] != list(range(len(group))):
            raise ValueError(f'Missing measurement in {path}')
    primary = [r for r in samples if r.get('kind') == 'code']
    results = [event for a in answers for event in a.get('events', [])]
    repeat = [r for r in rows if r.get('kind') == 'repeat']

    def total(items, key):
        values = [i.get(key) for i in items]
        return sum(values) if values and None not in values else None

    return dict(passed=sum(a['pass'] for a in answers), tasks=len(answers),
                outcomes=[a['pass'] for a in answers],
                timeouts=sum(r.get('fault') == 'first_event_timeout' for r in rows),
                requests=len(primary), errors=sum(bool(r.get('failed')) for r in primary),
                tools=len(results) if results else None,
                loads=sum(e[0] == 'load_tools' for e in results) if results else None,
                reads=total(answers, 'reads') if not results else sum(e[0] == 'read_file' for e in results),
                duplicates=total(answers, 'identical_reads'),
                input=total(primary, 'input'), output=total(primary, 'output'),
                cached=total(primary, 'read'), credits=total(primary, 'credits'),
                provider_ms=total(primary, 'ms'), elapsed_ms=total(answers, 'elapsed_ms'),
                first_event_ms=total(primary, 'ttft_ms'),
                common_bytes=total(primary, 'common_bytes'), request_bytes=total(primary, 'bytes'),
                control_requests=len(repeat), control_cached=total(repeat, 'read'),
                control_credits=total(repeat, 'credits'))


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('directory', type=Path)
    parser.add_argument('stage')
    parser.add_argument('suite', choices=['JOURNAL', 'CHAIN', 'FRESH', 'TREE', 'OUTAGE', 'SLOW'])
    parser.add_argument('--tasks', type=int)
    args = parser.parse_args()
    expected = args.tasks if args.tasks is not None else (1 if args.suite == 'SLOW' else 3)
    if expected < 1:
        parser.error('--tasks must be positive')
    output = {}
    for model in ('qwen', 'luna'):
        for mode in ('standard', 'guided', 'auto'):
            stem = f'{model}-{mode}'
            output[stem] = summarize(args.directory / f'{args.stage}-{stem}-{args.suite}',
                                     expected, model, mode)
    print(json.dumps(output, indent=2))
