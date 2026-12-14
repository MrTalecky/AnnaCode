"""Private AnnaCode knowledge store. Only bind to loopback behind authenticated TLS."""
import datetime
import hashlib
import json
import re
import secrets
import sqlite3
import sys
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path


def require(condition):
    if not condition:
        raise ValueError("Access denied or invalid revision")


def call(db, policy, token, body):
    require(len(token) >= 32)
    user = policy["tokens"][hashlib.sha256(token.encode()).hexdigest()]
    people = policy["users"]
    actor = people[user]
    repo = body["repo"]
    product, version = policy["repositories"][repo]
    require(repo in actor["repos"] and product and version)
    target = [product, version]
    choices = [f"personal/{user}", f"project/{product}", "organization/" + actor["org"]]
    choices.extend("team/" + team for team in actor["teams"])
    publish = [s for s in choices if s.startswith("personal/") or s in actor["publish"]]
    sources = [s for s in actor["sources"] if s in policy["sources"] and policy["sources"][s] == target]
    db.execute("CREATE TABLE IF NOT EXISTS facts(id TEXT PRIMARY KEY, entry TEXT)")
    db.execute("CREATE TABLE IF NOT EXISTS muted(user TEXT, id TEXT, PRIMARY KEY(user,id))")
    db.execute("BEGIN IMMEDIATE")

    def allowed(fact):
        owner = people.get(fact["author"])
        if not owner or owner["org"] != actor["org"] or fact["org"] != actor["org"]:
            return False
        scope = fact["scope"]
        return (scope in choices and fact["source"] in sources and fact["source"] in owner["sources"]
                and fact["repo"] in actor["repos"] and fact["repo"] in owner["repos"]
                and policy["repositories"].get(fact["repo"]) == target
                and [fact["product"], fact["version"]] == target
                and (scope.startswith("personal/") or scope in owner["publish"])
                and (not scope.startswith("team/") or scope[5:] in owner["teams"]))

    op = body["op"]
    if op == "list":
        muted = {row[0] for row in db.execute("SELECT id FROM muted WHERE user=?", (user,))}
        facts = []
        for row in db.execute("SELECT entry FROM facts ORDER BY rowid DESC"):
            fact = json.loads(row[0])
            if not fact["revoked"] and allowed(fact):
                facts.append(dict(fact, muted=fact["id"] in muted))
        return dict(user=user, product=product, version=version, repo=repo, publish=publish,
                    sources=sources, facts=facts)
    old = None
    if op != "create":
        row = db.execute("SELECT entry FROM facts WHERE id=?", (body["id"],)).fetchone()
        require(row)
        old = json.loads(row[0])
        require(not old["revoked"])
        if op == "mute":
            require(allowed(old) and isinstance(body["muted"], bool))
            db.execute("INSERT OR IGNORE INTO muted VALUES(?,?)" if body["muted"]
                       else "DELETE FROM muted WHERE user=? AND id=?", (user, old["id"]))
            return {}
        require(old["author"] == user and body["revision"] == old["revision"] and old["repo"] == repo)
        if op == "revoke":
            db.execute("DELETE FROM facts WHERE id=?", (old["id"],))
            db.execute("DELETE FROM muted WHERE id=?", (old["id"],))
            return {}
        require(op == "update" and allowed(old) and body["scope"] == old["scope"]
                and body["source"] == old["source"])
    require(body["scope"] in publish and body["source"] in sources and body["confirm"] is True)
    fields = {}
    for key in ("topic", "text", "folder", "kind", "service", "environment", "sha", "lines", "reference"):
        value = body.get(key, "").strip()
        require(len(value.encode()) <= (768 if key == "text" else 256))
        require(not re.search(r"bearer\s|private key|(?:password|token|secret|пароль)\s*[:=]|api[_-]?key|sk-|ghp_|github_pat_|https?://[^/\s]+@", value, re.I))
        fields[key] = value
    require(fields["kind"] in ("observation", "hypothesis", "limitation", "defect", "decision"))
    require(fields["topic"] and fields["text"] and fields["reference"] and fields["folder"])
    require(not fields["sha"] or re.fullmatch("[a-fA-F0-9]{7,64}", fields["sha"]))
    date = datetime.datetime.now(datetime.timezone.utc).isoformat()
    history = old["history"] if old else []
    history.append(dict(author=user, date=date, revision=len(history)+1))
    fact = dict(fields, id=old["id"] if old else secrets.token_hex(16), author=user,
                revision=len(history), date=date, history=history, scope=body["scope"], org=actor["org"],
                repo=repo, product=product, version=version, source=body["source"], revoked=False)
    db.execute("INSERT OR REPLACE INTO facts VALUES(?,?)", (fact["id"], json.dumps(fact, ensure_ascii=False)))
    return {"id": fact["id"], "revision": fact["revision"]}


class Handler(BaseHTTPRequestHandler):
    def do_POST(self):
        try:
            require(self.path == "/v1/memory")
            n = int(self.headers["Content-Length"])
            require(0 < n <= 16384)
            token = self.headers["Authorization"]
            require(token.startswith("Bearer "))
            body = json.loads(self.rfile.read(n))
            with sqlite3.connect(self.server.db) as db:
                result = call(db, json.loads(Path(self.server.policy).read_text()), token[7:], body)
            payload = json.dumps(result, ensure_ascii=False).encode()
            self.send_response(200)
        except (KeyError, ValueError, TypeError, AttributeError, OSError, sqlite3.Error):
            self.send_error(403)
            return
        self.send_header("Content-Type", "application/json")
        self.send_header("Cache-Control", "no-store")
        self.send_header("Content-Length", str(len(payload)))
        self.end_headers()
        self.wfile.write(payload)


if __name__ == "__main__":
    import os
    os.umask(0o077)
    server = ThreadingHTTPServer(("127.0.0.1", int(sys.argv[3])), Handler)
    server.policy, server.db = sys.argv[1:3]
    server.serve_forever()
