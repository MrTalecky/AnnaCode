import hashlib
import json
import tempfile
import threading
import unittest
from pathlib import Path
from urllib.request import Request, urlopen
from urllib.error import HTTPError

from server import Handler, ThreadingHTTPServer


def token(name):
    return name.ljust(40, "x")


class TestMemory(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        self.server.policy = Path(tmp.name) / "policy"
        self.server.db = Path(tmp.name) / "db"
        self.url = "http://127.0.0.1:%s/v1/memory" % self.server.server_port
        self.addCleanup(self.server.server_close)
        self.addCleanup(self.server.shutdown)
        threading.Thread(target=self.server.serve_forever, daemon=True).start()
        repos = ["awp", "reporter", "acd", "scenario", "fixtures"]
        self.users = {u: dict(org="one", teams=["qa", "dev"] if u != "other" else ["dev"],
                              repos=repos.copy(), sources=["issues"],
                              publish=["team/qa", "organization/one", "project/calls"] if u == "author" else [])
                      for u in ("author", "reader", "other")}
        self.policy = dict(tokens={hashlib.sha256(token(u).encode()).hexdigest(): u for u in self.users},
                           users=self.users, repositories={r: ["calls", "21"] for r in repos},
                           sources={"issues": ["calls", "21"]})
        self.note = dict(op="create", scope="team/qa", topic="Empty report", text="Missing test data",
                         source="issues", reference="TEST-1", kind="defect", folder="Reports", confirm=True)

    def send(self, user="reader", repo="awp", **body):
        self.server.policy.write_text(json.dumps(self.policy))
        request = Request(self.url, json.dumps(dict(repo=repo, **(body or {"op": "list"}))).encode(),
                          {"Authorization": "Bearer " + token(user)})
        with urlopen(request, timeout=3) as response:
            data = json.load(response)
            return data.get("facts", data)

    def test_scopes_and_permissions(self):
        for scope in ("personal/author", "team/qa", "organization/one", "project/calls"):
            self.send("author", **dict(self.note, scope=scope))
        self.assertEqual(len(self.send("reader")), 3)
        self.assertEqual(len(self.send("other")), 2)
        self.users["reader"]["org"] = "two"
        self.assertEqual(self.send(), [])
        for bad in (dict(confirm=False), dict(text="Bearer test"), dict(scope="team/dev")):
            with self.assertRaises(HTTPError):
                self.send("author", **dict(self.note, **bad))
        with self.assertRaises(HTTPError):
            self.send("other", **self.note)

    def test_change_review_replace_archive(self):
        self.users["author"]["observe"] = ["issue", "test", "code", "build"]
        key = self.send("author", **self.note)
        event = dict(op="observe", source="issues", kind="issue", reference="TEST-1",
                     value="Closed", product="calls", version="21", sequence=10)
        with self.assertRaises(HTTPError):
            self.send(**event)
        self.send("author", **dict(event, reference="TEST-2"))
        self.assertEqual(len(self.send()), 1)
        self.send("author", **event)
        self.assertEqual(self.send(), [])
        self.assertEqual(self.send(op="list", manage=True), [])
        pending = self.send("author", op="list", manage=True)[0]
        self.assertEqual(pending["reasons"], ["issue"])
        with self.assertRaises(HTTPError):
            self.send("author", op="confirm", confirm=True, **key)
        current = self.send("author", op="confirm", confirm=True, id=key["id"], revision=pending["revision"])
        for seq in [9, 10, 11]:
            self.send("author", **dict(event, sequence=seq))
        self.assertEqual(len(self.send()), 1)
        for kind in ("test", "code", "build"):
            self.send("author", **dict(event, kind=kind, reference="TEST-1" if kind == "test" else "",
                                      value="a"*40 if kind == "code" else "new"))
        pending = self.send("author", op="list", manage=True)[0]
        self.assertEqual(pending["reasons"], ["build", "code", "test"])
        current = self.send("author", **dict(self.note, op="update", id=key["id"], text="Replacement",
                                             revision=pending["revision"]))
        self.assertNotIn("previous", self.send()[0]["history"][-1])
        self.assertEqual(self.send("author", op="list", manage=True)[0]["history"][-1]["previous"]["text"], self.note["text"])
        archived = self.send("author", op="archive", confirm=True, **current)
        self.assertEqual(self.send(), [])
        self.assertEqual(self.send("author", op="list", manage=True)[0]["status"], "archived")
        self.send("author", op="confirm", confirm=True, **archived)
        self.assertEqual(self.send()[0]["text"], "Replacement")

    def test_event_account_cannot_read_or_publish(self):
        self.users["other"].update(observe=["code"], observe_only=True)
        self.send("author", **dict(self.note, sha="1234567"))
        event = dict(op="observe", source="issues", kind="code", value="1234567"+"a"*33,
                     product="calls", version="21", sequence=1)
        self.send("other", **event)
        self.assertEqual(len(self.send()), 1)
        for body in ({}, self.note, dict(event, version="20"), dict(event, value="b"*40)):
            with self.assertRaises(HTTPError):
                self.send("other", **body)
        self.send("other", **dict(event, value="b"*40, sequence=2))
        self.assertEqual(self.send(), [])

    def test_optional_review_never_deletes(self):
        import datetime
        from unittest.mock import patch
        class Earlier(datetime.datetime):
            @classmethod
            def now(cls, tz=None):
                return cls(2020, 1, 1, tzinfo=tz)
        with patch("server.datetime.datetime", Earlier):
            self.send("author", **self.note)
        self.assertEqual(len(self.send()), 1)
        self.policy["review_days"] = 28
        self.assertEqual(self.send(), [])
        self.assertEqual(self.send("author", op="list", manage=True)[0]["reasons"], ["age"])

    def test_lifecycle(self):
        key = self.send("author", **self.note)
        self.send(op="mute", muted=True, id=key["id"])
        self.assertTrue(self.send()[0]["muted"])
        self.assertFalse(self.send("author")[0]["muted"])
        edit = dict(self.note, **key, op="update", text="Corrected data")
        for actor, change in [("reader", edit), ("author", dict(edit, scope="organization/one"))]:
            with self.assertRaises(HTTPError):
                self.send(actor, **change)
        current = self.send("author", **edit)
        self.assertEqual(len(self.send()[0]["history"]), 2)
        with self.assertRaises(HTTPError):
            self.send("author", **edit)
        self.send("author", op="revoke", **current)
        self.assertEqual(self.send(), [])

    def test_version_and_revocation(self):
        for repo in self.policy["repositories"]:
            self.send("author", repo, **dict(self.note, service=repo))
        self.assertEqual(len(self.send()), 5)
        self.policy["repositories"]["fixtures"] = ["calls", "20"]
        self.assertEqual(len(self.send()), 4)
        self.users["reader"]["repos"].remove("acd")
        self.assertEqual(len(self.send()), 3)
        for key in ["sources", "teams"]:
            saved = self.users["reader"][key]
            self.users["reader"][key] = []
            self.assertEqual(self.send(), [])
            self.users["reader"][key] = saved
        del self.users["reader"]
        with self.assertRaises(HTTPError):
            self.send()


if __name__ == "__main__":
    unittest.main()
