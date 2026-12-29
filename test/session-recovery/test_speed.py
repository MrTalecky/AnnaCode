import unittest
from speed import rates, report


class Probe(unittest.TestCase):
    def test_wait_and_stream_are_separate(self):
        row = dict(kind="speed", output=11, ms=4000, ttft_ms=1500, last_delta_ms=3500)
        self.assertEqual(rates(row), (2.75, 5))
        self.assertEqual(report([row, dict(row, failed=True), dict(row, kind="explorer")])["completed"], 1)

    def test_buffered_or_unmetered_is_unknown(self):
        self.assertEqual(rates(dict(output=11, ms=4000, ttft_ms=3500, last_delta_ms=3500)), (2.75, None))
        self.assertEqual(rates(dict(ms=100)), (None, None))
