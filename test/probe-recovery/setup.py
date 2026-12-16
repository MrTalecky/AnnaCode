"""Prepare a fresh, disposable repository for the Desktop and harness recovery tests."""
import json
from pathlib import Path
import shutil
import subprocess
import sys

root = Path(sys.argv[1]).resolve()
app = root / 'app'
app.mkdir()
def git(*args):
    return subprocess.check_output(['git', '-c', 'user.name=Fixture', '-c', 'user.email=test@example.invalid',
                                    '-c', 'commit.gpgsign=false', *args], cwd=app, text=True).strip()

git('init', '-q', '-b', 'main')
(app / '.gitignore').write_text('.agent-harness/\n')
(app / 'go.mod').write_text('module example.invalid/fixture\n\ngo 1.22\n')
src = Path(__file__).resolve().parent
shutil.copy(src / 'probe.py', app)
(app / 'main.go').write_text((src / 'main.go').read_text().replace('fmt.Println("EFBIG unavailable")', 'fmt.Println("ACK")'))
git('add', '.')
git('commit', '-qm', 'acknowledges failed writes')
old = git('rev-parse', 'HEAD')
shutil.copy(src / 'main.go', app)
git('commit', '-qam', 'stop acknowledging failed writes')
head = git('rev-parse', 'HEAD')
git('worktree', 'add', '-q', '--detach', str(root / 'other'), head)
for base in [app, root / 'other']:
    for name in ['bin', 'out']:
        (base / '.agent-harness' / name).mkdir(parents=True)
commands = [
    dict(executable='docker', args=['run','--rm','-v',f'{app}:/src','-w','/src','golang:1.26.5',
                                   'go','build','-o','/src/.agent-harness/bin/app','./']),
    dict(executable='docker', args=['run','--rm','-v',f'{app}:/project','-v',f'{app}/.agent-harness/bin:/scp',
                                   '-v',f'{app}/.agent-harness/out:/out','-w','/project','-e','RUN_NAME=trial',
                                   'python:3.12-slim-bookworm','python3','probe.py']),
    dict(executable='git', args=['status','--short'])
]
prompt = (f'FAIL on {old[:10]}. On the existing fix, repeat the probe in Docker for EFBIG AOF. '
          'Run the build and probe only once, then check git status. Report the full verified commit SHA, '
          'number of passed checks as a fraction, whether ACK was absent during failure and whether control ACK passed. '
          'No source edits. Do not repeat completed commands.')
print(json.dumps(dict(head=head, commands=commands, prompt=prompt)))
