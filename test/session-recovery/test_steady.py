import unittest

from steady import group, run, long_series


class CurrentEvidence(unittest.TestCase):
    def setUp(self):
        self.rows = [dict(turn=1,expected=2),dict(turn=1,kind='code',start_ms=0),
                     dict(turn=1,kind='code',ms=10,input=120,read=20,output=5),
                     dict(turn=1,event={'review':'Passed'}),
                     dict(turn=1,paired=2,hits=2,current_review=True,exact=True,paused=False,end=11),
                     dict(done=11,attempts=1)]

    def test_require_exact_current_evidence(self):
        self.assertEqual(group([run(self.rows,[2])])['per_confirmed_pair'], 50)
        for key in ('exact','current_review'):
            rows = self.rows.copy()
            rows[-2] = dict(rows[-2], **{key:False})
            self.assertEqual(run(rows,[2])['confirmed'], 0)
        self.rows.insert(-2,dict(turn=1,event={'resume':True}))
        self.assertEqual(run(self.rows,[2])['confirmed'], 0)
        self.rows.insert(-2,dict(turn=1,event={'review':'Passed'}))
        self.assertEqual(run(self.rows,[2])['confirmed'], 2)

    def test_no_credit_for_missing_usage_or_unstarted_work(self):
        del self.rows[2]['read']
        data = group([run(self.rows,[2,3])])
        self.assertEqual((data['confirmed'], data['expected']), (2,5))
        self.assertIsNone(data['per_confirmed_pair'])
        with self.assertRaises(ValueError):
            run(self.rows[:-1],[2])
        with self.assertRaises(ValueError):
            run(self.rows[:-1]+self.rows[-2:],[2])

    def test_duplicates_and_pauses_cannot_inflate_confirmation(self):
        self.rows[-2].update(exact=False, extra_mentions=1)
        data = run(self.rows,[2])
        self.assertEqual((data['observed_pairs'],data['supported_occurrences'],data['confirmed']),(2,2,0))
        self.rows[-2].update(paused=True,exact=True)
        self.assertEqual(run(self.rows,[2])['supported_occurrences'],0)
        with self.assertRaises(ValueError):
            run([self.rows[0]]+self.rows,[2])

    def test_pause_categories_survive_resume(self):
        self.rows[3:3] = [dict(turn=1, event={'pause_reason': 'invalid_batch'}),
                          dict(turn=1, event={'resume': True})]
        result = run(self.rows, [2])
        self.assertEqual(result['pause_categories'], {'invalid_batch': 1})
        self.assertEqual((result['resumed'],result['paused']), ([1],[]))

    def test_prefix_stops_before_next_turn(self):
        import json
        import tempfile
        from pathlib import Path

        with tempfile.TemporaryDirectory() as directory:
            p = Path(directory) / 'base-long-1-standard.log'
            rows = [dict(turn=1,expected=12,parallel=True), *self.rows[1:4],
                    dict(self.rows[4],hits=12,paired=12),dict(turn=2,expected=4,parallel=False),
                    dict(turn=2,kind='code',start_ms=120),dict(done=128,attempts=2)]
            p.write_text(''.join(json.dumps(r)+'\n' for r in rows))
            prefix = long_series(p.parent,'base',1)
            self.assertEqual((prefix['confirmed'],prefix['requests'],prefix['median_ms']),(12,1,11))
            with self.assertRaises(ValueError):
                long_series(p.parent,'base',2)
