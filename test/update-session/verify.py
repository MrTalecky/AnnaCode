"""Check only a disposable profile that contains the scripted update trial."""
import json
import plistlib
import re
import sys
from pathlib import Path

root = Path(sys.argv[1]).resolve(strict=True)
assert root.parent == Path('/private/tmp') and root.name.startswith('anna')
app = root / 'update/AnnaCode.app/Contents/Info.plist'
with app.open('rb') as f:
    version = plistlib.load(f)['CFBundleShortVersionString']
assert version == '0.1.39', version
sid = re.search(r'SEED seeded ([a-z0-9]+)', (root/'seedlog').read_text())[1]
store = root/'home/Library/Application Support/com.mrtalecky.agentharness/sessions.json'
session = json.loads(store.read_text())['sessions'][sid]
assert Path(session['workspace']).resolve() == root/'naval'
history = session['history']
users = [i for i, message in enumerate(history) if 'User' in message]
assert 'UPDATE614' in history[users[-2]]['User']
assert 'NEXT614' in history[users[-1]]['User']
calls = {c['id']: c for m in history for c in m.get('Assistant', {}).get('calls', [])}
results = [(i, calls[m['Tool']['id']]['name'], m['Tool']['result'])
           for i, m in enumerate(history) if 'Tool' in m and m['Tool']['id'] in calls]
writes = [i for i, name, result in results if name == 'replace_text' and result.startswith('Updated marker.txt')]
assert len(writes) == 1 and users[-2] < writes[0] < users[-1]
assert any(i > users[-1] and name == 'read_file' and 'File: marker.txt' in result and 'After' in result
           for i, name, result in results)
assert 'UPDATE614' in history[-1]['Assistant']['text']
marker = root/'naval/marker.txt'
assert marker.read_text().strip() == 'After'
before = (root/'statpre').read_text().split()
current = marker.stat()
assert (current.st_ino, int(current.st_mtime), current.st_size) == tuple(map(int, (before[0], *before[-2:])))
print(version, 'same session and workspace, one successful edit, new read, unchanged inode/mtime/size')
