"""Private aggregate reporting and bounded, pseudonymous event collection."""
import base64
import hmac
import json
import os
import re
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
import psycopg
from psycopg.rows import dict_row

PAGES = {'/', '/download/', '/docs/local-models/', '/docs/parallel-sessions/', '/privacy/'}
ORIGINS = {'https://annacode.dev', 'https://annacode.onrender.com'}
FIELDS = {'source','event','event_id','installation','version','activation_kind','page'}

MODES = ('chat', 'code', 'plan', 'design')
OUTCOMES = ('completed', 'question', 'paused', 'timeout', 'connection', 'permission', 'canceled', 'failed')

def valid_count(data):
    return (isinstance(data, dict) and set(data) == {'version', 'mode', 'outcome'}
            and data['mode'] in MODES and data['outcome'] in OUTCOMES
            and isinstance(data['version'], str)
            and bool(re.fullmatch(r'[0-9]{1,3}\.[0-9]{1,3}\.[0-9]{1,3}', data['version'])))

def count_turn(data, test):
    with connect() as db:
        db.execute("""insert into analytics.turn_counts(version,mode,outcome,is_test)
                      values(%s,%s,%s,%s)
                      on conflict(day,version,mode,outcome,is_test)
                      do update set total=analytics.turn_counts.total+1""",
                   (data['version'], data['mode'], data['outcome'], test))


def validate(data):
    if not isinstance(data, dict) or set(data) - FIELDS: return False
    if any(not isinstance(data.get(k), str) or not re.fullmatch('[0-9a-f]{32}', data[k]) for k in ('event_id','installation')): return False
    if data.get('source') == 'app':
        return data.get('event') in ('app_activation','app_launch') and isinstance(data.get('version'), str) and bool(re.fullmatch(r'\d{1,3}\.\d{1,3}\.\d{1,3}',data['version'])) and data.get('activation_kind') in ('new','existing') and 'page' not in data
    return data.get('source') == 'web' and data.get('event') in ('page_view','download_click') and isinstance(data.get('page'),str) and data['page'] in PAGES and not {'version','activation_kind'} & set(data)

def connect(): return psycopg.connect(os.environ['DATABASE_URL'], connect_timeout=5, options='-c statement_timeout=5000', row_factory=dict_row)

def record(data, test):
    with connect() as db:
        db.execute('select pg_advisory_xact_lock(hashtextextended(%s,0))',(data['source']+':'+data['installation'],))
        count = db.execute("select count(*) n from analytics.events where source=%s and installation=%s and day=(now() at time zone 'utc')::date",(data['source'],data['installation'])).fetchone()['n']
        if count >= 200: return
        db.execute('insert into analytics.events(source,event,event_id,installation,version,activation_kind,page,is_test) values(%s,%s,%s,%s,%s,%s,%s,%s) on conflict do nothing',tuple(data.get(k) for k in ('source','event','event_id','installation','version','activation_kind','page'))+(test,))

class Handler(BaseHTTPRequestHandler):
    def setup(self):
        super().setup()
        self.connection.settimeout(8)
    def log_message(self, *_): pass # Never write IPs, event payloads, or credentials to logs.
    def reply(self, status, body=b'', content='application/json', authenticate=False):
        self.send_response(status)
        self.send_header('Content-Type',content)
        self.send_header('Cache-Control','no-store')
        self.send_header('X-Content-Type-Options','nosniff')
        self.send_header('Content-Security-Policy',"default-src 'none'; style-src 'unsafe-inline'; frame-ancestors 'none'")
        origin=self.headers.get('Origin')
        if origin in ORIGINS: self.send_header('Access-Control-Allow-Origin',origin)
        self.send_header('Vary','Origin')
        self.send_header('Access-Control-Allow-Headers','authorization, apikey, content-type')
        self.send_header('Access-Control-Allow-Methods','POST, OPTIONS')
        if authenticate: self.send_header('WWW-Authenticate','Basic realm="AnnaCode statistics", charset="UTF-8"')
        self.send_header('Content-Length',str(len(body)))
        self.end_headers()
        self.wfile.write(body)
    def do_OPTIONS(self):
        self.reply(204 if self.headers.get('Origin') in ORIGINS and self.path=='/v1/events' else 403)
    def do_POST(self):
        if self.path not in ('/v1/events','/v1/count'): return self.reply(404)
        if self.headers.get('Origin') and self.headers['Origin'] not in ORIGINS: return self.reply(403)
        key=self.headers.get('apikey','')
        test=bool(os.environ.get('TEST_INGEST_KEY')) and hmac.compare_digest(key,os.environ.get('TEST_INGEST_KEY',''))
        if not test and not hmac.compare_digest(key,os.environ['PUBLIC_INGEST_KEY']): return self.reply(401)
        if self.headers.get('DNT')=='1' or self.headers.get('Sec-GPC')=='1': return self.reply(204)
        if self.headers.get('Transfer-Encoding'): return self.reply(400)
        try: length=int(self.headers.get('Content-Length','0'))
        except ValueError: return self.reply(400)
        if length>1024: return self.reply(413)
        if length<=0: return self.reply(400)
        try: data=json.loads(self.rfile.read(length))
        except (ValueError,TimeoutError): return self.reply(400)
        is_count = self.path == '/v1/count'
        if not (valid_count(data) if is_count else validate(data)): return self.reply(400)
        try:
            if is_count: count_turn(data, test)
            else: record(data,test)
        except psycopg.Error: return self.reply(503)
        self.reply(204)
    def do_GET(self):
        if self.path=='/health':
            try:
                with connect() as db: db.execute('select 1')
            except psycopg.Error: return self.reply(503)
            return self.reply(200,b'{"status":"ok"}')
        if self.path not in ('/','/report','/metrics.json'): return self.reply(404)
        expected='Basic '+base64.b64encode(('anna:'+os.environ['REPORT_PASSWORD']).encode()).decode()
        if not hmac.compare_digest(self.headers.get('Authorization',''),expected): return self.reply(401,authenticate=True)
        try:
            with connect() as db:
                turns=db.execute("select day,version,mode,outcome,total from analytics.turn_counts where not is_test order by day desc,version,mode,outcome").fetchall()
                rows=db.execute(Path(__file__).with_name('report.sql').read_text()).fetchall()
                tests=db.execute('select count(*) n from analytics.events where is_test').fetchone()['n']
        except psycopg.Error: return self.reply(503)
        if self.path=='/metrics.json': return self.reply(200,json.dumps({'daily':rows,'turns':turns,'verification_events':tests},default=str).encode())
        columns=['new_installations','existing_installations_first_seen','app_launches','daily_active_installations','page_views','daily_website_browsers','download_clicks']
        labels=['Новые установки','Ранее установлено','Запуски','Активные установки','Просмотры сайта','Браузеры сайта','Клики скачать']
        sums=[sum(r[k] for r in rows) for k in columns]
        cards=''.join(f'<article><span>{label}</span><strong>{value}</strong></article>' for label,value in zip(labels,sums) if label not in ('Активные установки','Браузеры сайта'))
        table=''.join('<tr><td>'+str(r['day'])+'</td>'+''.join('<td>'+str(r[k])+'</td>' for k in columns)+'</tr>' for r in rows)
        html='''<!doctype html><html lang="ru"><meta charset="utf-8"><meta name="viewport" content="width=device-width"><title>AnnaCode · Статистика</title><style>body{font:15px -apple-system,BlinkMacSystemFont,sans-serif;background:#f7f7fa;color:#242536;margin:0;padding:48px}main{max-width:1300px;margin:auto}h1{font-size:32px;letter-spacing:-1px}p,span{color:#656579}section{display:flex;flex-wrap:wrap;gap:14px;margin:30px 0}article{background:white;border:1px solid #e6e5ef;border-radius:20px;padding:24px;flex:1;min-width:150px}strong{display:block;font-size:38px;margin-top:12px;color:#6250ce}.table{overflow:auto}table{border-collapse:collapse;width:100%;background:white}th,td{text-align:left;padding:14px;border-bottom:1px solid #e9e9ef}th{font-size:12px;color:#656579}a{color:#6250ce}@media(prefers-color-scheme:dark){body{background:#19191e;color:#eee}article,table{background:#24242b;border-color:#393943}th,td{border-color:#393943}p,span,th{color:#b4b4c5}strong{color:#b2a1ff}}</style><main><h1>AnnaCode <span>· Статистика</span></h1><p>Псевдонимные установки и браузеры, не число людей. Дни — UTC. Перезагрузите страницу для обновления.</p>'''+f'<section>{cards}</section><div class="table"><table><tr><th>Дата</th>'+''.join(f'<th>{x}</th>' for x in labels)+f'</tr>{table}</table></div><p>Проверочные события: {tests} · исключены из всех показателей. При отсутствии событий таблица пуста. Офлайн-запуски могут не учитываться.</p><p><a href="/metrics.json">Скачать JSON</a></p></main></html>'
        from html import escape
        counts = ''.join('<tr>'+''.join('<td>'+escape(str(row[k]))+'</td>' for k in ('day','version','mode','outcome','total'))+'</tr>' for row in turns)
        panel = '<h2>Ходы приложения</h2><p>Только с согласия пользователя. Без фоновых и приватных сессий.</p><div class="table"><table><tr><th>Дата</th><th>Версия</th><th>Режим</th><th>Итог</th><th>Ходы</th></tr>'+counts+'</table></div>'
        html = html.replace('</main>', panel+'</main>')
        self.reply(200,html.encode(),'text/html; charset=utf-8')

if __name__=='__main__':
    for key in ('DATABASE_URL','PUBLIC_INGEST_KEY','TEST_INGEST_KEY','REPORT_PASSWORD'):
        if not os.environ.get(key): raise RuntimeError('Missing required configuration: '+key)
    with connect() as db: db.execute(Path(__file__).with_name('schema.sql').read_text())
    print('AnnaCode analytics ready',flush=True)
    ThreadingHTTPServer(('0.0.0.0',int(os.environ.get('PORT','10000'))),Handler).serve_forever()
