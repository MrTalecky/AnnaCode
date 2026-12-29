import unittest

from endurance import summarize


class Efficiency(unittest.TestCase):
    def setUp(self):
        self.rows = [
            dict(turn=1, expected=2), dict(start_ms=1),
            dict(ms=5, input=200, read=80, output=12),
            dict(turn=1, event=dict(review="Passed")),
            dict(turn=1, end=9, hits=2, paired=2, paused=False, current_review=True, exact=True),
        ]

    def test_confirmed_cost(self):
        self.assertEqual(summarize(self.rows)["uncached_per_confirmed_pair"], 60)
        self.rows[2]["read"] = 0
        self.assertEqual(summarize(self.rows)["uncached_per_confirmed_pair"], 100)
        self.rows[2]["read"] = 201
        self.assertIsNone(summarize(self.rows)["uncached_input"])
        del self.rows[2]["read"]
        self.assertIsNone(summarize(self.rows)["uncached_input"])

    def test_unconfirmed_or_incomplete_cannot_claim_savings(self):
        for change in (dict(paired=1), dict(exact=False), dict(paused=True), dict(current_review=False)):
            self.assertIsNone(summarize(self.rows[:-1]+[dict(self.rows[-1], **change)])["uncached_per_confirmed_pair"])
        self.assertIsNone(summarize(self.rows+[dict(start_ms=10)])["uncached_input"])
        self.assertEqual(summarize(self.rows+[dict(turn=1, event=dict(review="Blocked"))])["confirmed_pairs"], 0)
        self.rows[3]["event"]["review"] = "Blocked"
        self.assertEqual(summarize(self.rows)["confirmed_pairs"], 0)


if __name__ == "__main__":
    unittest.main()
