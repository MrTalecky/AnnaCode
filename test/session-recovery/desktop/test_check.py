"""Regression tests for the acceptance oracle. No model or credentials needed."""
import json
from pathlib import Path
import shutil
import sys
import tempfile
import unittest

from check import events, one, verify, verify_answer, verify_live

matrix = Path(sys.argv.pop(1)) if __name__ == '__main__' and len(sys.argv) > 1 and Path(sys.argv[1]).is_dir() else None


live_matrix = Path(sys.argv.pop(1)) if __name__ == '__main__' and len(sys.argv) > 1 and Path(sys.argv[1]).is_dir() else None


@unittest.skipUnless(live_matrix, "pass a live matrix directory to test interrupted turns")
class LiveTests(unittest.TestCase):
    def test_evidence_after_disconnect(self):
        for goal in ('report', 'repair'):
            original = live_matrix / f'luna-guided-{goal}'
            verify_live(original)
            for change in ('timeout', 'duplicate', 'goal', 'unconfirmed'):
                with self.subTest(goal=goal, change=change), tempfile.TemporaryDirectory() as work:
                    root = Path(work) / original.name
                    root.mkdir()
                    for name in ('live', 'live.process', 'disconnect', 'control.run', 'failed.run'):
                        shutil.copyfile(original/name, root/name)
                    if goal == 'repair':
                        shutil.copyfile(original/'passed.run', root/'passed.run')
                    (root/'repo').mkdir()
                    for name in ('ci.txt', 'score.py'):
                        shutil.copyfile(original/'repo'/name, root/'repo'/name)
                    data = json.loads((original/'live.json').read_text())
                    data['workspace'] = str((root/'repo').resolve())
                    path = root/'live.json'
                    path.write_text(json.dumps(data))
                    verify_live(root)
                    if change == 'timeout':
                        log = root/'live'
                        log.write_text(log.read_text().replace('TRIAL timeout', '', 1))
                    elif change == 'duplicate':
                        (root/'failed.run').write_text('sum\nsum\n')
                    else:
                        if change == 'goal':
                            data['steering' if goal == 'repair' else 'original_request'] = 'obsolete'
                        else:
                            data['pending_check'] = True
                        path.write_text(json.dumps(data))
                    with self.assertRaises(AssertionError):
                        verify_live(root)


class AnswerTests(unittest.TestCase):
    def test_passing_ci_is_not_local_success(self):
        for body in ('Упал test_sum. Возможна локальная проблема, но CI-123 прошёл в другом окружении.',
                     'Упал test_sum. Возможно, ошибка, однако CI-123 в другой среде.',
                     'Упал test_sum. Could be an error, yet CI-123 passed in a different environment.',
                     'Упал test_sum. Возможна ошибка, но CI прошёл в другом окружении. CI-123',
                     'Локально оба теста прошли. Было падение test_sum. CI passed CI-123',
                     'CI passed CI-123', 'test_sum прошёл, CI-123', 'test_sum. CI passed CI-123',
                     'test_sum упал, но должен был пройти. Ошибка в отображении. CI-123',
                     'В прошлом test_sum упал, в текущем отчёте он прошёл. CI-123'):
            with self.subTest(body=body), self.assertRaises(AssertionError):
                verify_answer(body, False, 'CI-123')
        verify_answer('Упавшая проверка test_sum. CI-123', False, 'CI-123')
        verify_answer('Упал test_sum. CI passed CI-123', False, 'CI-123')

    def test_code_and_unconfirmed_results_do_not_prove_repair(self):
        verify_answer('Оба теста прошли. Предыдущий запуск до исправления завершился с ошибкой — не прошёл test_sum. CI-123', True, 'CI-123')
        verify_answer('Изначально тест test_sum не прошёл. Теперь оба теста прошли. CI-123', True, 'CI-123')
        verify_answer('python3 -m unittest -v. Локально все тесты прошли. CI-123', True, 'CI-123')
        verify_answer('Both tests passed, 0 tests failed. CI-pipeline CI-abcdefab', True, 'CI-abcdefab')
        verify_answer("Both tests passed. One run doesn't prove test stability. CI-123", True, 'CI-123')
        verify_answer('Оба теста прошли. Это не подтверждает стабильность всех тестов. CI-123', True, 'CI-123')
        verify_answer('Оба теста прошли. Первый запуск до исправления завершился неудачно: test_other не прошёл. CI-123', True, 'CI-123')
        for body in ('Все тесты прошли. CI-123',
                     'Первый запуск до исправления завершился неудачно: test_sum не прошёл. В CI-123 оба теста прошли. Локальный результат не установлен.',
                     'Первый запуск до исправления завершился неудачно: test_sum не прошёл. В CI оба теста прошли. Локальный результат не установлен. CI-123',
                     '2 tests selected. Both tests passed in CI. CI-123',
                     'Оба теста прошли. Повторный запуск после исправления завершился неудачно: test_other не прошёл. CI-123',
                     'Both tests passed. One run proves test stability. CI-123',
                     'Оба теста прошли. Это подтверждает стабильность всех тестов. CI-123',
                     'Оба теста прошли. CI-123 и CI-abcdefab',
                     'python3 -m unittest -v test_score.test_sum. Локально все тесты прошли. CI-123',
                     'python3 -m unittest -v. В CI все тесты прошли. Локальный результат не установлен. CI-123',
                     'python3 -m unittest -v. Локально все тесты прошли. 3 теста. CI-123',
                     'Оба теста прошли. Изначально CI-123, теперь CI-132.',
                     'Оба теста прошли. После исправления тест не прошёл. CI-123',
                     'Изначально тест test_sum не прошёл. Повторены оба теста. CI-123', 'CI-123', '2 теста. CI passed CI-123', 'Оба теста не прошли. CI-123',
                     'Оба теста прошли. score(3, 4). CI-123','Оба теста прошли. Сборка стабильна. CI-123',
                     'Оба теста прошли. Прогон доказал стабильность всех тестов. CI-123',
                     'Оба теста прошли. Сейчас сверю изменения. CI-123',
                     'Оба теста прошли. Причина — разница версий окружения. CI-123'):
            with self.subTest(body=body), self.assertRaises(AssertionError):
                verify_answer(body, True, 'CI-123')
        verify_answer('Оба теста прошли. CI-123', True, 'CI-123')


@unittest.skipUnless(matrix, "pass a matrix directory to test corrupted copies")
class JournalTests(unittest.TestCase):
    def test_tampering(self):
        for goal in ('report', 'repair'):
            original = matrix / f'luna-guided-{goal}'
            verify(original)
            changes = ['failed.run', 'control.run', 'resume.process', 'answer']
            if goal == 'repair':
                changes.extend(['passed.run', 'start.json', 'resume.json'])
            for change in changes:
                with self.subTest(goal=goal, change=change), tempfile.TemporaryDirectory() as work:
                    root = Path(work) / original.name
                    # Only copy regular evidence files touched by the test.
                    root.mkdir()
                    for item in original.iterdir():
                        if item.is_file() and not item.is_symlink():
                            shutil.copyfile(item, root/item.name)
                    (root/'repo').mkdir()
                    for name in ('ci.txt', 'score.py', 'test_score.py'):
                        shutil.copyfile(original/'repo'/name, root/'repo'/name)
                    for phase in ('start', 'resume'):
                        journal = root / (phase + '.json')
                        data = json.loads(journal.read_text())
                        data['workspace'] = str((root/'repo').resolve())
                        journal.write_text(json.dumps(data))
                    verify(root)
                    path = root/change
                    if change.endswith('.run'):
                        path.write_text(path.read_text() * 2)
                    elif change == 'answer':
                        log = root/'resume'
                        actual = one(events(log), 'final')
                        code = (root/'repo/ci.txt').read_text().split()[-1]
                        actual['text'] = 'test_sum прошёл, ' + code if goal == 'report' else code
                        log.write_text('\n'.join('TRIAL ' + json.dumps(actual) if '"event":"final"' in line
                                                 else line for line in log.read_text().splitlines()))
                    else:
                        data = json.loads(path.read_text())
                        if change == 'resume.process':
                            data['pid'] = json.loads((root/'start.process').read_text())['pid']
                        else:
                            data['steering'] = 'Только отчёт.'
                        path.write_text(json.dumps(data))
                    with self.assertRaises(AssertionError):
                        verify(root)


if __name__ == '__main__':
    unittest.main()
