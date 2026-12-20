"""Loopback-only scripted provider for macOS updater acceptance. Never call an external model."""
from http.server import BaseHTTPRequestHandler,ThreadingHTTPServer
import json,time,sys
from pathlib import Path
w=Path(sys.argv[1]).resolve()
assert (w/'naval/marker.txt').is_file()
class Handler(BaseHTTPRequestHandler):
    def send(self,data):
        self.wfile.write(('data: '+json.dumps(data)+'\n\n').encode())
        self.wfile.flush()
    def do_GET(self):
        self.send_response(200)
        self.send_header('Content-Type','application/json')
        self.end_headers()
        self.wfile.write(b'{"data":[{"id":"qwen3:4b-instruct"}]}')
    def do_POST(self):
        req=json.loads(self.rfile.read(int(self.headers['Content-Length'])))
        if not self.path.endswith('/chat/completions'):
            self.send_response(404)
            self.end_headers()
            return
        names=[t['function']['name'] for t in req.get('tools',[])]
        msgs=req['messages']
        user=str(next((m['content'] for m in reversed(msgs) if m['role']=='user'),''))
        first='UPDATE614' in user
        resume='NEXT614' in user
        marker=(w/'naval/marker.txt').read_text().strip()
        history='UPDATE614' in str(msgs)
        last = max(i for i, m in enumerate(msgs) if m['role']=='user') if user else -1
        ops=[str(m['content']) for m in msgs[last+1:] if m['role']=='tool']
        action=None
        if resume:
            if not any('marker.txt' in a and 'After' in a for a in ops) and 'read_file' in names:
                action=('read_file',{'path':'marker.txt'})
            answer='Confirmed After. Previous request UPDATE614.' if history and any('After' in a for a in ops) else 'Missing evidence'
        elif first and marker=='Before' and names:
            if not any('marker.txt' in a and 'Before' in a for a in ops):
                action=('read_file',{'path':'marker.txt'})
            elif 'replace_text' not in names and 'load_tools' in names and not any('load_tools' in str(m) for m in msgs[last+1:]):
                action=('load_tools',{'names':['replace_text']})
            else:
                action=('replace_text',{'path':'marker.txt','before':'Before','after':'After'})
            answer='Preparing edit.'
        else:
            answer='Updated marker.txt from Before to After.' if first and marker=='After' else 'Update test'
        print('names',names,'first',first,'resume',resume,'history',history,'marker',marker,'tool',action and action[0],flush=True)
        self.send_response(200)
        self.send_header('Content-Type','text/event-stream')
        self.end_headers()
        if first and marker=='After':
            for n in range(150):
                if (w/'finish').exists():break
                self.wfile.write(b': waiting\n\n')
                self.wfile.flush()
                time.sleep(1)
        delta={'content':answer}
        if action:
            delta={'tool_calls':[{'index':0,'type':'function','id':'qa'+str(len(msgs)),'function':{'name':action[0],'arguments':json.dumps(action[1])}}]}
        self.send({'choices':[{'index':0,'delta':delta,'finish_reason':None}]})
        self.send({'choices':[{'index':0,'delta':{},'finish_reason':'tool_calls' if action else 'stop'}]})
        self.wfile.write(b'data: [DONE]\n\n')
ThreadingHTTPServer(('127.0.0.1',11438),Handler).serve_forever()
