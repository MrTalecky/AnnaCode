"""Loopback-only fake provider for the desktop connector tests."""
from base64 import urlsafe_b64encode
from hashlib import sha256
from http.server import BaseHTTPRequestHandler, HTTPServer
import json
from urllib.parse import parse_qs, urlencode


class Handler(BaseHTTPRequestHandler):
    def log_message(self, *_):
        pass

    def reply(self, payload):
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.end_headers()
        self.wfile.write(json.dumps(payload).encode())

    def do_GET(self):
        if self.path == "/.well-known/oauth-authorization-server":
            self.reply(dict(issuer=origin, authorization_endpoint=origin + "/authorize",
                            token_endpoint=origin + "/token", registration_endpoint=origin + "/register",
                            code_challenge_methods_supported=["S256"]))
            return
        assert self.path.startswith("/authorize?")
        params = parse_qs(self.path.split("?", 1)[1])
        assert params["redirect_uri"] == [self.server.callback]
        assert params["resource"] == [origin]
        assert params["code_challenge_method"] == ["S256"]
        self.server.challenge = params["code_challenge"][0]
        self.send_response(302)
        self.send_header("Location", self.server.callback + "?" + urlencode(
            dict(state=params["state"][0], code="fixture-code")))
        self.end_headers()

    def do_POST(self):
        raw = self.rfile.read(int(self.headers["Content-Length"]))
        if self.path == "/register":
            req = json.loads(raw)
            assert req["token_endpoint_auth_method"] == "none"
            self.server.callback, = req["redirect_uris"]
            assert self.server.callback.startswith("http://127.0.0.1:")
            self.reply(dict(client_id="fixture"))
            return
        assert self.path == "/token"
        params = parse_qs(raw.decode())
        assert params["client_id"] == ["fixture"]
        assert params["resource"] == [origin]
        if params["grant_type"] == ["authorization_code"]:
            assert params["code"] == ["fixture-code"]
            assert params["redirect_uri"] == [self.server.callback]
            digest = sha256(params["code_verifier"][0].encode()).digest()
            assert self.server.challenge == urlsafe_b64encode(digest).decode().rstrip("=")
            self.reply(dict(access_token="first", token_type="Bearer", refresh_token="old", expires_in=1))
        else:
            assert params["grant_type"] == ["refresh_token"]
            assert params["refresh_token"] == ["old"]
            assert not getattr(self.server, "refreshed", False)
            self.server.refreshed = True
            self.reply(dict(access_token="second", token_type="Bearer", refresh_token="next", expires_in=3600))


server = HTTPServer(("127.0.0.1", 0), Handler)
origin = f"http://127.0.0.1:{server.server_port}"
print(origin, flush=True)
server.serve_forever()
