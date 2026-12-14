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


def store(db, fact):
    db.execute("INSERT OR REPLACE INTO facts VALUES(?,?)", (fact["id"], json.dumps(fact, ensure_ascii=False)))


def log(fact, author, action, date):
    fact["revision"] += 1
    fact["history"].append(dict(author=author, action=action, date=date, revision=fact["revision"]))


def observe(db, actor, repo, target, sources, body, date):
    # One ordered stream per evidence key. Do not retain raw provider payloads.
    kind = body["kind"]
    require(kind in ("code", "build", "issue", "test") and kind in actor.get("observe", []))
    require(body["source"] in sources and [body["product"], body["version"]] == target)
    seq = body["sequence"]
    require(type(seq) is int and 0 < seq < 2**63)
    ref = body.get("reference", "").strip()
    require(bool(ref) == (kind in ("issue", "test")) and len(ref) <= 256)
    value = body["value"].strip()
    require(0 < len(value) <= 256)
    if kind == "code":
        require(re.fullmatch("[0-9a-f]{40}|[0-9a-f]{64}", value))
    key = hashlib.sha256(json.dumps([actor["org"], repo, target, body["source"], kind, ref]).encode()).hexdigest()
    digest = hashlib.sha256(value.encode()).hexdigest()
    db.execute("CREATE TABLE IF NOT EXISTS signals(id TEXT PRIMARY KEY, seq INTEGER, digest TEXT)")
    last = db.execute("SELECT seq,digest FROM signals WHERE id=?", (key,)).fetchone()
    if last and seq <= last[0]:
        require(seq != last[0] or last[1] == digest)
        return {}
    db.execute("INSERT OR REPLACE INTO signals VALUES(?,?,?)", (key, seq, digest))
    if last and last[1] == digest:
        return {}
    for row in db.execute("SELECT entry FROM facts").fetchall():
        fact = json.loads(row[0])
        if (fact["repo"] != repo or fact["org"] != actor["org"] or fact["source"] != body["source"]
                or [fact["product"], fact["version"]] != target or fact.get("archived")
                or (ref and fact["reference"] != ref)):
            continue
        if kind == "code" and fact["sha"] and value.startswith(fact["sha"].lower()):
            continue
        fact["reasons"] = sorted(set(fact.get("reasons", [])) | {kind})
        log(fact, "Source", kind + " changed", date)
        store(db, fact)
    return {}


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
    date = datetime.datetime.now(datetime.timezone.utc).isoformat()
    if op == "observe":
        return observe(db, actor, repo, target, sources, body, date)
    require(not actor.get("observe_only"))
    if op == "list":
        manage = body.get("manage") is True
        days = policy.get("review_days", 0)
        require(type(days) is int and 0 <= days <= 3650)
        muted = {row[0] for row in db.execute("SELECT id FROM muted WHERE user=?", (user,))}
        facts = []
        for row in db.execute("SELECT entry FROM facts ORDER BY rowid DESC"):
            fact = json.loads(row[0])
            if not fact["revoked"] and allowed(fact):
                reasons = fact.get("reasons", [])
                if days and (datetime.datetime.fromisoformat(date) - datetime.datetime.fromisoformat(fact["date"])).days >= days:
                    reasons.append("age")
                status = "archived" if fact.get("archived") else "review" if reasons else "current"
                if status != "current" and not (manage and fact["author"] == user):
                    continue
                if not manage or fact["author"] != user:
                    for event in fact["history"]:
                        event.pop("previous", None)
                facts.append(dict(fact, status=status, reasons=reasons, muted=fact["id"] in muted))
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
        require(allowed(old) and old["scope"] in publish)
        if op in ("archive", "confirm"):
            require(body["confirm"] is True)
            if op == "archive":
                require(not old.get("archived"))
                old["archived"] = True
            else:
                old.update(date=date, archived=False, reasons=[])
            log(old, user, op, date)
            store(db, old)
            return {"id": old["id"], "revision": old["revision"]}
        require(op == "update" and body["scope"] == old["scope"]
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
    history = old["history"] if old else []
    history.append(dict(author=user, date=date, revision=len(history)+1, action=op))
    if old:
        history[-1]["previous"] = {key: old[key] for key in fields}
    fact = dict(fields, id=old["id"] if old else secrets.token_hex(16), author=user,
                revision=len(history), date=date, history=history, scope=body["scope"], org=actor["org"],
                repo=repo, product=product, version=version, source=body["source"], revoked=False)
    store(db, fact)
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
