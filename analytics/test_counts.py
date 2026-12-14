"""Run only with an empty disposable local PostgreSQL cluster."""
import base64
import http.client
import json
import os
from pathlib import Path
from threading import Thread
import server

assert os.environ['DATABASE_URL'].startswith('host=/') and os.environ.get('COUNT_TEST_DATABASE') == 'disposable'
os.environ.update(PUBLIC_INGEST_KEY='local', REPORT_PASSWORD='fixture', TEST_INGEST_KEY='test')
with server.connect() as db:
    db.execute(Path(__file__).with_name('schema.sql').read_text())
httpd = server.ThreadingHTTPServer(('127.0.0.1', 0), server.Handler)
Thread(target=httpd.serve_forever, daemon=True).start()

def send(data=None, key='local', path='/v1/count', auth=False):
    c = http.client.HTTPConnection(*httpd.server_address, timeout=5)
    headers = {'apikey':key}
    if auth: headers['Authorization'] = 'Basic '+base64.b64encode(b'anna:fixture').decode()
    c.request('GET' if data is None else 'POST', path, json.dumps(data) if data is not None else None, headers)
    r = c.getresponse()
    return r.status, r.read()

try:
    event = dict(mode='code', version='0.1.19', outcome='timeout')
    assert send(event, 'wrong')[0] == 401
    for extra in [dict(chat='text'),dict(installation='id'),dict(path='/'),dict(mode='other'),dict(outcome='raw'),dict(version='1.0.0-secret')]:
        assert send(event | extra)[0] == 400
    assert send(event)[0] == send(event)[0] == send(event, 'test')[0] == 204
    assert send(path='/metrics.json')[0] == 401
    rows = json.loads(send(path='/metrics.json',auth=True)[1])['turns']
    assert len(rows)==1 and rows[0]['total']==2 and set(rows[0])==set(event)|{'day','total'}
    assert b'timeout' in send(path='/report',auth=True)[1]
    print('Local-only aggregate, strict schema, report auth and test isolation passed')
finally:
    httpd.shutdown()
    httpd.server_close()
