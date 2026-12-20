import json
import unittest

from report import check_trace, reference_trace, usage_totals


class CheckTraceTests(unittest.TestCase):
    def setUp(self):
        args = json.dumps(dict(executable="python3", args=["-m", "pytest", "-q", "test_speed.py"]))
        self.edit = dict(tool="replace_text", status="succeeded", phase_file="first")
        self.start = dict(start="run_check", phase_file="resume", call_id="a", input=args)
        self.end = dict(tool="run_check", phase_file="resume", call_id="a", input=args,
                        status="succeeded", passed=True)

    def test_query_must_finish_before_edit_starts(self):
        def pair(tool, label, status="succeeded"):
            common = dict(phase_file="first", input=label, call_id=label)
            return [dict(start=tool, **common), dict(tool=tool, status=status, **common)]

        resolve = pair("mcp_call", "resolve-library-id")
        query = pair("mcp_call", "query-docs")
        edit = pair("replace_text", "edit")
        for case in ("restart", "changed"):
            self.assertTrue(reference_trace(resolve + query + edit, case))
            self.assertFalse(reference_trace(edit + resolve + query, case))
            self.assertFalse(reference_trace(resolve + query[:1] + edit[:1] + query[1:] + edit[1:], case))
            self.assertFalse(reference_trace(resolve + query + edit + edit[:1], case))
        self.assertTrue(reference_trace(resolve + query, "reference"))
        self.assertTrue(reference_trace(resolve + pair("mcp_call", "query-docs", "permission_denied"), "deny"))
        self.assertTrue(reference_trace(edit, "local"))
        self.assertFalse(reference_trace(edit[:1], "disabled"))

    def test_cache_sequence_requires_both_calls(self):
        def pair(operation):
            row = dict(input=operation, call_id=operation, phase_file="first")
            return [dict(row, start="mcp_call"), dict(row, tool="mcp_call", status="succeeded")]
        steps = pair("resolve-library-id") + pair("query-docs")
        self.assertTrue(reference_trace(steps, "cache"))
        self.assertFalse(reference_trace(steps[:-1], "cache"))

    def test_partial_usage_is_not_a_total(self):
        for responses in [0, 1, 2]:
            row = dict(paused=False, usage=dict(completed=2, input=dict(tokens=77, responses=responses),
                                                 cache_read=dict(tokens=0, responses=responses)))
            self.assertEqual(usage_totals([row]), (77, 0, 2) if responses == 2 else ("", "", responses))
            self.assertEqual(usage_totals([row, dict(paused=True)]), ("", "", responses))

    def test_exact_order(self):
        self.assertEqual(check_trace([self.edit, self.start, self.end], "restart"), (1, 1, True))
        local = [self.edit, dict(self.start, phase_file="first"), dict(self.end, phase_file="first")]
        self.assertEqual(check_trace(local, "local"), (1, 1, True))
        self.assertFalse(check_trace(local, "restart")[2])
        self.assertFalse(check_trace(local[1:] + local[:1], "local")[2])

    def test_extra_or_incomplete_attempts(self):
        for status in ("failed", "permission_denied"):
            extra = [self.start, dict(self.end, status=status)]
            self.assertEqual(check_trace([self.edit] + extra + [self.start, self.end], "restart"), (2, 1, False))
            for case in ("disabled", "changed", "deny", "reference"):
                self.assertEqual(check_trace(extra, case), (1, 0, False))
                self.assertEqual(check_trace([self.start], case), (1, 0, False))
                self.assertEqual(check_trace([], case), (0, 0, True))

    def test_malformed_wrong_or_unpaired(self):
        for row in (dict(self.end, input="{"), dict(self.end, call_id="b"),
                    dict(self.end, input=self.end["input"].replace("python3", "python"))):
            self.assertFalse(check_trace([self.edit, self.start, row], "restart")[2])
