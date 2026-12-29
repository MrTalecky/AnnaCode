import json
import tempfile
import unittest
from pathlib import Path

from repeat import run, total


class Meter(unittest.TestCase):
    def measure(self, tail):
        with tempfile.TemporaryDirectory() as root:
            path = Path(root) / 'trial.log'
            rows = [{'begin': 0, 'expected': 1, 'turn': 1}, {'start_ms': 1}, tail,
                    {'done': 100, 'attempts': 1}]
            path.write_text(''.join(json.dumps(row) + '\n' for row in rows))
            return run(path)

    def test_deadline_is_not_a_completed_request(self):
        data = self.measure({'deadline': 99, 'turn': 1})
        self.assertEqual(data['deadlines'], [1])
        self.assertEqual(data['unfinished'], 1)
        self.assertEqual(data['finished'], 0)
        self.assertIsNone(total([data], 'input'))

    def test_missing_usage_is_not_zero(self):
        data = self.measure({'ms': 1, 'read': 0})
        self.assertIsNone(total([data], 'input'))
        self.assertEqual(total([data], 'read'), 0)


if __name__ == '__main__':
    unittest.main()
