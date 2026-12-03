import assert from 'node:assert/strict';
import test from 'node:test';
import { writingPreferenceCommand, writingPreferenceContext } from '../ui/writing-preferences.ts';

test('only an explicit standalone command saves a scoped writing preference', () => {
  assert.deepEqual(writingPreferenceCommand('Запомни: рабочие письма пиши короче'), {
    scope: 'workEmail', preference: 'рабочие письма пиши короче', russian: true,
  });
  assert.equal(writingPreferenceCommand('Remember: open personal emails informally')?.scope, 'personalEmail');
  for (const prompt of [
    'Сократи это письмо.', 'Перепиши рабочее письмо покороче',
    '«Запомни: рабочие письма пиши короче»',
    'Запомни: только в этом письме пиши короче',
    'Запомни: рабочие письма пиши короче, затем отправь это письмо',
    'Запомни: рабочие письма и личные письма пиши короче',
  ]) {
    assert.equal(writingPreferenceCommand(prompt), undefined, prompt);
  }
});

test('saved work-email preference is only disclosed on matching drafts', () => {
  const saved = { workEmail: 'Keep work emails short' };
  assert.match(writingPreferenceContext(saved, 'Напиши рабочее письмо про встречу'), /work emails only/);
  assert.match(writingPreferenceContext(saved, 'Draft a work email about the meeting'), /Keep work emails short/);
  assert.equal(writingPreferenceContext(saved, 'Напиши личное письмо'), undefined);
  assert.equal(writingPreferenceContext(saved, 'Расскажи, как устроены рабочие письма'), undefined);
});
