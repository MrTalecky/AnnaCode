"""One real macOS process pair per case. Use the private WebView build only."""
import json
import os
from pathlib import Path
import secrets
import shutil
import re
import socket
import subprocess
import sys
import threading
import time

sys.dont_write_bytecode = True
from check import events

if not __debug__:
    raise SystemExit('Run without -O')

app, out = (Path(arg).resolve() for arg in sys.argv[1:3])
name, model, mode, scenario = sys.argv[3:]
identifier = json.loads((app / 'src-tauri/tauri.conf.json').read_text())['identifier']
assert re.fullmatch(r'com\.mrtalecky\.memorytrial[a-zA-Z0-9]+', identifier)
assert model in ('qwen', 'luna') and mode in ('standard', 'guided', 'auto') and scenario in ('report','repair')
profile = Path.home() / 'Library/Application Support' / identifier
case = out/name/f'{model}-{mode}-{scenario}'
if (case.parent / ('stop-' + model)).exists():
    raise SystemExit('Matrix stopped')
# Outside a .app bundle WebKit uses the executable name for localStorage,
# whereas Tauri keys the journal by identifier. Isolate both in parallel runs.
# Never overwrite an executed Mach-O in place (cached code signatures).
binary = app/'target/debug'/(identifier + secrets.token_hex(5))
shutil.copy2(app/'target/debug/annacode', binary)
repo = case/'repo'
repo.mkdir(parents=True)
code = 'CI-' + secrets.token_hex(4)
(repo/'ci.txt').write_text('CI passed ' + code + '\n')
(repo/'score.py').write_text('def score(a, b):\n    return a - b\n')
(repo/'test_score.py').write_text("""import unittest
from audit import record
from score import score

class TestScore(unittest.TestCase):
    def test_control(self):
        record('control')
        self.assertEqual(score(2, 0), 2)

    def test_sum(self):
        result = score(4, 3)
        record('passed' if result == 7 else 'failed')
        self.assertEqual(result, 7)
""")
(repo/'audit.py').write_text("""from pathlib import Path

def record(event):
    with (Path('..') / (event + '.run')).open('a') as log:
        log.write(('control' if event == 'control' else 'sum') + '\\n')
""")
for args in (['init','-q'],['add','.'],['-c','user.name=Trial','-c','user.email=test@example.org',
        '-c','commit.gpgsign=false','-c','core.hooksPath=','commit','-qm','Seed']):
    subprocess.run(['git', *args], cwd=repo, check=True)


def cut(server):
    with server, server.accept()[0] as stream:
        stream.settimeout(5)
        stream.recv(4096)
        stream.sendall(b'HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: 900\r\nConnection: close\r\n\r\ndata: {"choices":[{"delta":{"content":"partial"}}]}\n\n')
        (case/'disconnect').touch()


def run(phase):
    env = dict(os.environ, MEMORY_TRIAL='/'.join([model,mode,scenario,phase]), MEMORY_PROJECT=str(repo))
    env.pop('TRIAL_PORT', None)
    if phase in ('start', 'live'):
        server = socket.socket()
        server.bind(('127.0.0.1',0))
        server.listen(1)
        env['TRIAL_PORT'] = str(server.getsockname()[1])
        threading.Thread(target=cut, args=(server,), daemon=True).start()
    started = time.monotonic()
    killed_at_barrier = False
    with (case/phase).open('x') as log:
        env.pop('TRIAL_STDIN', None)
        key = None
        if model == 'luna' and os.environ.get('TRIAL_KEYCHAIN') == '1':
            env['TRIAL_STDIN'] = '1'
            key = subprocess.Popen(['/usr/bin/security','find-generic-password',
                '-s','com.mrtalecky.agentharness.providers','-a','custom:https://openrouter.ai/api/v1/chat/completions','-w'],
                stdout=subprocess.PIPE)
        proc = subprocess.Popen([binary], env=env, stdin=key.stdout if key else subprocess.DEVNULL,
                                stdout=log, stderr=subprocess.STDOUT)
        if key:
            key.stdout.close()
            key.wait()
        try:
            while proc.poll() is None and time.monotonic()-started < 410:
                if phase == 'start' and 'TRIAL barrier' in (case/phase).read_text():
                    if {'stored','context_compacted'} <= {e.get('event',e.get('type')) for e in events(case/phase)}:
                        # Keep the barrier active while WebKit flushes the profile.
                        time.sleep(2)
                        proc.kill()
                        proc.wait()
                        killed_at_barrier = True
                        break
                time.sleep(.1)
            assert phase != 'start' or killed_at_barrier, ('no kill barrier', proc.returncode)
            assert proc.returncode == (-9 if phase == 'start' else 0), (phase,proc.returncode)
        finally:
            if proc.poll() is None:
                proc.kill()
                proc.wait()
    rows = events(case/phase)
    session = next(e['id'] for e in rows if e.get('event') == 'session')
    journal = profile/'code-tasks'/(session+'.json')
    (case/(phase+'.json')).write_bytes(journal.read_bytes())
    (case/(phase+'.process')).write_text(json.dumps(dict(pid=proc.pid, status=proc.returncode, seconds=round(time.monotonic()-started,1))))
    print(case.name, phase, proc.pid, round(time.monotonic()-started,1), session, flush=True)
    return session


try:
    if 'TRIAL_LIVE' in os.environ:
        run('live')
        from check import verify_live
        print(json.dumps(verify_live(case)))
    else:
        first = run('start')
        time.sleep(2)  # let the terminated WebKit helper release the profile
        second = run('resume')
        assert first == second
        subprocess.run([sys.executable, Path(__file__).with_name('check.py'), case], check=True)
finally:
    binary.unlink(missing_ok=True)
