"""Exercise the requirement lookup and reject broken traceability in isolation."""
import shutil
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "scripts"))
import requirements as req


class Requirements(unittest.TestCase):
    def test_select_scope(self):
        rows = req.catalog()
        keys = req.select(rows, ["REC", "AGT-003", "REC-001"])
        self.assertIn("REC-004", keys)
        self.assertIn("AGT-003", keys)
        self.assertEqual(keys.count("REC-001"), 1)
        self.assertNotIn("AGT-002", keys)
        with self.assertRaises(ValueError):
            req.select(rows, ["REC", "REC-999"])

    def test_broken_rows(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            shutil.copytree(ROOT / "docs/requirements", root / "docs/requirements")
            shutil.copy(ROOT / "CONSTITUTION.md", root)
            page = root / "docs/requirements/execution.md"
            text = page.read_text()
            for before, after in [("REC-002", "REC-001"), ("C04", "C99")]:
                with self.subTest(after=after):
                    page.write_text(text.replace(before, after))
                    with self.assertRaisesRegex(ValueError, "Duplicate REC-001|C99"):
                        req.catalog(root)

    def test_misspelled_invariant_reference(self):
        rows = req.catalog()
        text = (ROOT / "CONSTITUTION.md").read_text()
        with self.assertRaisesRegex(ValueError, "unknown SCE-003"):
            req.validate_ids("constitution", text.replace("SEC-003", "SCE-003"), rows)

    def test_wrong_test_or_path(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp).resolve()
            doc = root / "index.md"
            (root / "mock.rs").write_text("#[test]\nfn available() {}\nfn helper() {}")
            req.validate_links(root, doc, "[available](mock.rs)")
            for target in ["[helper](mock.rs)", "[missing](mock.rs)", "[case](missing.md)", "[x](mock.rs#lost)"]:
                with self.assertRaises(ValueError):
                    req.validate_links(root, doc, target)


if __name__ == "__main__":
    unittest.main()
