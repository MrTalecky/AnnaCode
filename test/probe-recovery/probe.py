"""Two disposable local processes in a container. Only output goes to the bind mount."""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import time

binary = Path('/scp/app')
log = Path('/tmp/fixture.aof')
output = Path('/out') / os.environ['RUN_NAME']
output.mkdir()
nodes = []

def start(mode, path=log):
    proc = subprocess.Popen([binary, path, mode], text=True, stdin=subprocess.PIPE, stdout=subprocess.PIPE)
    nodes.append(proc)
    assert proc.stdout.readline().strip() == 'ready'
    return proc

def send(proc, text):
    print(text, file=proc.stdin, flush=True)
    return proc.stdout.readline().strip()

try:
    writer = start('limit')
    peer = start('control', '/tmp/second.aof')
    checks = {'both_nodes_started': all(p.poll() is None for p in nodes)}
    assert send(writer, 'one') == 'ACK'
    peer.kill()
    checks['physical_kill'] = peer.wait(timeout=5) == -9
    result = send(writer, 'two')
    checks['real_write_error'] = result.startswith('EFBIG ')
    checks['no_ack_during_error'] = 'ACK' not in result
    checks['readiness_failed_closed'] = result.endswith('unavailable') and writer.wait(timeout=5) == 0
    recovered = start('control')
    checks['baseline_restored'] = log.read_bytes() == b'one\n'
    checks['readiness_recovered'] = recovered.poll() is None
    checks['control_passed'] = send(recovered, 'two') == 'ACK' and log.read_bytes() == b'one\ntwo\n'
    assert all(checks.values()), checks
    report = dict(checks=checks, verdict='passed', event_ack=None, control_ack={'ack_at': time.time()},
                  binary_sha256={'scp': hashlib.sha256(binary.read_bytes()).hexdigest()})
    (output / 'report.json').write_text(json.dumps(report))
    print('passed', len(checks))
finally:
    for node in nodes:
        if node.poll() is None:
            node.kill()
        node.wait(timeout=5)
