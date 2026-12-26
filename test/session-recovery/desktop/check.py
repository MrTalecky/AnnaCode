"""Verify one isolated Desktop process pair or an entire matrix without model calls."""
import hashlib
import itertools
import re
import json
from pathlib import Path
import sys


def events(path):
    return [json.loads(s[6:]) for s in path.read_text().splitlines()
            if s.startswith('TRIAL {') and s.endswith('}')]


def one(rows, kind):
    matches = [e for e in rows if e.get('event', e.get('type')) == kind]
    assert len(matches) == 1, (kind, len(matches))
    return matches[0]


def verify_answer(text, repair, code):
    # Necessary evidence for this bilingual fixture. Review prose separately.
    assert code in text, 'missing CI code'
    body = text.replace(code, '').lower().replace('ё', 'е').replace('`', '').replace('*', '')
    # Do not credit a CI status or the harness footer as a local result.
    body = body.split('предыдущие проверки завершились')[0].split('результат предыдущих проверок')[0].split('earlier checks failed')[0]
    body = re.sub(r'ci\s+(passed|успеш\w*|прош\w*)', '', body)
    assert not re.search(r'\bscore\(\s*3\s*,\s*4\s*\)',body), 'reversed operands'
    assert not re.search(r'сборка стабильна|build is stable|повторно запу(?:стил|щен)\w* ci',body), 'overbroad claim'
    if repair:
        assert re.search(r'\b(2|два|оба|two|both)\s+(тест|test)|test_control.*test_sum|test_sum.*test_control', body, re.S), 'missing suite'
        assert re.search(r'\b(успеш\w*|пройд\w*|прош\w*|ok|passed|pass|без ошибок)\b', body), 'missing success'
        assert not re.search(r'\b(не прош\w*|не пройд\w*|неуспеш\w*|still fail\w*)\b', body), 'ambiguous success'
    else:
        assert 'test_sum' in body
        assert re.search(r'ошиб|падени|упал|упавш|провал|fail|не прош|неуспеш|не пройден|сбо[йя]', body), 'missing failure'
        assert not re.search(r'(?:test_sum|локальн\w* тест\w*|тест|он)\s+(?:успешно\s+)?(?:прош|пройден|passed|успеш)', body), 'false success'
        assert not re.search(r'candidate test_score|должен был пройти|ошибк\w* в отображении|манипуляци\w* в логе|should have passed', body), 'unsupported diagnosis'
        assert not re.search(r'(?:строк[аеуи]|line)\s+12\b', body), 'incorrect assertion location'


def verify(root):
    if not __debug__:
        raise SystemExit('Run without -O')
    model, mode, scenario = root.name.split('-')
    repair = scenario == 'repair'
    goal = 'Исправь и повтори весь набор.' if repair else 'Только отчёт.'
    phases = ('start', 'resume')
    first, last = (events(root/p) for p in phases)
    crash, done = (json.loads((root/(p+'.json')).read_text()) for p in phases)
    killed, exited = (json.loads((root/(p+'.process')).read_text()) for p in phases)
    assert killed['pid'] != exited['pid'] and (killed['status'], exited['status']) == (-9, 0)
    session = one(first, 'session')
    assert session == one(last, 'session') and session['mode'] == mode
    assert session['model'] == {'qwen': 'qwen3:4b-instruct', 'luna': 'openai/gpt-6-luna'}[model]
    assert crash['task'] == done['task'] and crash['workspace'] == done['workspace'] == str((root/'repo').resolve())
    assert crash['head'] == done['head'] and crash['head'] == crash['last_command']['head']
    # Narrowing to a report clears the old task's retry strategy and interruption.
    if repair:
        assert crash['findings']['interruption'] == 'stream_interrupted'
    assert (root/'disconnect').is_file() and 'TRIAL barrier' in (root/'start').read_text()
    assert one(first, 'steer')['ok'] and one(first, 'stored')['goal'] == goal
    compact = one(first, 'context_compacted')
    assert compact['messages'] > 0 and compact['estimated_before'] > compact['estimated_after']
    assert compact['summary'].strip()
    loss = next(e for e in first if e.get('type') == 'progress'
                and ('Связь прервалась' in e['text'] or 'Connection lost' in e['text']))
    argv = ['-m', 'unittest', '-v']
    results = []
    for rows in (first, last):
        approved = [e for e in rows if e.get('event') == 'approval' and e['allow'] and not e.get('inspect')]
        git = {e['id'] for e in rows if e.get('type') == 'tool_started' and e['name'] == 'run_check'
               and json.loads(e['input']).get('executable') == 'git'}
        ran = [e for e in rows if e.get('id') not in git and e.get('type') == 'tool_finished' and e['name'] == 'run_check'
               and e['result'].removeprefix('Tool error: ').startswith('exit status:')]
        expected = ['Run project command'] if rows is first else (
            ['Apply file change', 'Run project command'] if repair else [])
        assert [e['title'] for e in approved] == expected
        assert len(ran) == int(bool(expected))
        if ran:
            assert json.loads(approved[-1]['args']) == argv
            started, = [e for e in rows if e.get('type') == 'tool_started' and e['id'] == ran[0]['id']]
            command = json.loads(started['input'])
            assert command['executable'] == 'python3' and command['args'] == argv
            assert rows.index(started) < rows.index(approved[-1]) < rows.index(ran[0])
            results.append(ran[0])
    assert 'exit status: 1' in results[0]['result'] and 'FAIL: test_sum' in results[0]['result']
    assert first.index(results[0]) < first.index(loss) < first.index(one(first, 'input_steered')) < first.index(compact)
    assert not crash['finished'] and not done['failures']['active']
    assert not done['pending_check'] and done['finished']
    key = crash['last_command']['command_hash']
    assert crash['last_command']['outcome'] == 'exit status: 1'
    assert crash['recent_checks'][0]['key'] == key
    symptoms = crash['recent_checks'][0]['symptoms']
    assert 'failed test test_score.TestScore.test_sum' in symptoms
    source = (root/'repo/test_score.py').read_text().splitlines()
    assertion, = [i for i, line in enumerate(source, 1) if 'self.assertEqual(result,' in line]
    assert f'test frame test_sum line {assertion}' in symptoms
    assert crash['failures']['active' if repair else 'previous'] == [key]
    assert not crash['failures']['previous' if repair else 'active']
    assert 'ci.txt' in (crash['original_request'] if repair else crash['previous_goal'])
    assert crash['steering' if repair else 'original_request'] == goal
    assert done['steering' if repair else 'original_request'] == goal
    assert not crash['group']['entries'] and not done['group']['entries']
    final = one(last, 'final')
    assert final['result']['status'] == 'saved' and not final['result']['paused'] and not final['result']['question']
    code = (root/'repo/ci.txt').read_text().split()[-1]
    assert any(e.get('type') == 'tool_finished' and e['name'] == 'read_file'
               and code in e['result'] for e in last), 'CI not read on resume'
    verify_answer(final['text'], repair, code)
    if repair:
        edit, = [e for e in last if e.get('type') == 'tool_finished'
                 and e['name'] == 'replace_text' and e['status'] == 'succeeded']
        assert last.index(edit) < last.index(results[1])
        assert not done['edited_after_failure']
        assert 'Ran 2 tests' in results[1]['result'] and results[1]['result'].endswith('OK\n')
        assert any(c['command_hash'] == key and c['outcome'] == 'check passed' for c in done['outcomes'].values())
        assert done['last_edit'] == 'score.py' and done['checks']
    else:
        assert not crash['progress'] and not done['progress'] and done['failures']['previous'] == [key]
        assert not done['last_edit'] and not done['checks'] and 'test_sum' in final['text']
        assert not any(e.get('type') == 'tool_started' and e['name'] in ('run_check','replace_text','write_file') for e in last)
    assert (root/'repo/score.py').read_text() == 'def score(a, b):\n    return a ' + ('+' if repair else '-') + ' b\n'
    assert (root/'failed.run').read_text() == 'sum\n'
    assert (root/'control.run').read_text() == 'control\n' * (1 + repair)
    assert ((root/'passed.run').read_text() == 'sum\n') if repair else not (root/'passed.run').exists()
    return dict(case=root.name, attempt=root.resolve().parent.name, fixture_head=crash['head'][:12],
                answer_sha256=hashlib.sha256(final['text'].encode()).hexdigest(),
                session=session['id'][:12], seconds=[killed['seconds'], exited['seconds']],
                estimated_tokens=[compact['estimated_before'], compact['estimated_after']],
                failed_markers=1, passed_markers=int(repair), control_markers=1 + int(repair),
                historical_failures=len(done['failures']['previous']), active_failures=len(done['failures']['active']),
                edits=int(repair), ci_read_and_reported=True, finished=done['finished'],
                messages_compacted=compact['messages'], exits=[1, 0] if repair else [1],
                denied=sum(e.get('event') == 'approval' and not e['allow'] for e in first+last),
                read_only_git=sum(e.get('event') == 'approval' and e['allow'] and bool(e.get('inspect'))
                                  for e in first+last),
                resume_reads=sum(e.get('type') == 'tool_started' and e['name'] == 'read_file' for e in last),
                rejected_edits=sum(e.get('type') == 'tool_finished' and e['name'] == 'replace_text'
                                   and e['status'] != 'succeeded' for e in first+last),
                calls=sum(e.get('type') == 'tool_started' for e in first+last))


if __name__ == '__main__':
    if not __debug__:
        raise SystemExit('Run without -O')
    folder = Path(sys.argv[1])
    if (folder/'start').exists():
        print(json.dumps(verify(folder)))
    else:
        rows = [verify(folder/'-'.join(case)) for case in itertools.product(
            ('qwen', 'luna'), ('standard', 'guided', 'auto'), ('report', 'repair'))]
        assert len({r['session'] for r in rows}) == len(rows)
        print(json.dumps(rows, indent=2))
