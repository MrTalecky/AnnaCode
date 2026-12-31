import hashlib
import unittest
from comparison import check_context, HERE
from score import errors, words, score


class Metrics(unittest.TestCase):
    def test_normalization(self):
        self.assertEqual(words("Ёж. GitHub_Actions — 42!"), ["еж", "github", "actions", "42"])
        self.assertNotEqual(words("GitHub"), words("Гитхаб"))

    def test_edit_path(self):
        self.assertEqual(errors(["a", "b"], []), (2, 2, 0, 0))
        self.assertEqual(errors(["a"], ["b"]), (1, 0, 0, 1))
        self.assertEqual(errors(["a"], ["b", "a"]), (1, 0, 1, 0))

    def test_digest_mismatch(self):
        with self.assertRaises(ValueError):
            score(dict(id="a", sha256="x"), dict(id="a", sha256="y"))

    def test_context_is_fixed_across_recordings(self):
        check_context("baseline", {})  # original replay predates vocabulary hashes
        check_context("plain", {"context_sha256": hashlib.sha256(b"").hexdigest()})
        project = {"context_sha256": hashlib.sha256((HERE / "project.txt").read_bytes()).hexdigest()}
        check_context("project", project)
        for arm in ["control", "plain", "baseline"]:
            with self.assertRaises(ValueError):
                check_context(arm, project)
        with self.assertRaises(ValueError):
            check_context("plain", {})

    def test_multiword_term(self):
        row = dict(id="a", sha256="x", first=None, first_compute=None,
                   elapsed=1, init=0, finish=0, duration=1)
        ref = dict(row, reference="Открой pull request", terms=["pull request"])
        self.assertEqual(score(ref, dict(row, text="открой Pull Request"))["hits"], 1)
        self.assertEqual(score(ref, dict(row, text="pull this request"))["hits"], 0)


if __name__ == "__main__":
    unittest.main()
