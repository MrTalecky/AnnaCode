"""Loopback HTTP document service and two independent conditional-write clients."""
from http.server import BaseHTTPRequestHandler, HTTPServer
import subprocess
import sys
from threading import Thread
from urllib.request import build_opener, ProxyHandler, Request
from urllib.error import HTTPError


def start(folder):
    document = folder / 'note.txt'

    # Reconnecting the MCP process between turns must not roll the remote version back.
    version_file = folder / 'revision'
    class Handler(BaseHTTPRequestHandler):
        version = int(version_file.read_text()) if version_file.exists() else 1

        def log_message(self, *args):
            pass

        def do_GET(self):
            self.send_response(200)
            self.send_header('ETag', f'"{Handler.version}"')
            self.end_headers()
            self.wfile.write(document.read_bytes())

        def do_PUT(self):
            if self.headers.get('If-Match') != f'"{Handler.version}"':
                self.send_error(412)
                return
            document.write_bytes(self.rfile.read(int(self.headers['Content-Length'])))
            Handler.version += 1
            version_file.write_text(str(Handler.version))
            self.send_response(204)
            self.end_headers()

    server = HTTPServer(('127.0.0.1', 0), Handler)
    Thread(target=server.serve_forever, daemon=True).start()
    url = f'http://127.0.0.1:{server.server_port}/weekly/note.txt'
    client = build_opener(ProxyHandler({}))

    def request(reading, args):
        if reading:
            with client.open(url, timeout=3) as response:
                return {'revision': response.headers['ETag'], 'text': response.read().decode()}
        if (folder / 'race').exists():
            (folder / 'race').unlink()
            subprocess.run([sys.executable, __file__, str(server.server_port)], check=True,
                           timeout=8, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL)
        try:
            client.open(Request(url, args['text'].encode(), {'If-Match': args['if_match']}, method='PUT'), timeout=3).close()
            return {'saved': True}
        except HTTPError as error:
            if error.code != 412:
                raise
            return {'conflict': True}

    return request


if __name__ == '__main__':
    # The competing client has no access to the first client's cached revision.
    url = f'http://127.0.0.1:{int(sys.argv[1])}/weekly/note.txt'
    other = build_opener(ProxyHandler({}))
    with other.open(url, timeout=3) as latest:
        revision = latest.headers['ETag']
    other.open(Request(url, b'external', {'If-Match': revision}, method='PUT'), timeout=3).close()
