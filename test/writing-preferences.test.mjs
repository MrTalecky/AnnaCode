import assert from 'node:assert/strict';
import test from 'node:test';
import { writingContext, writingPreferenceCommand } from '../ui/writing-preferences.ts';

test('only an explicit standalone command saves a scoped writing preference', () => {
  assert.deepEqual(writingPreferenceCommand('Запомни: рабочие письма пиши короче'), {
    scope: 'workEmail', preference: 'рабочие письма пиши короче', russian: true,
  });
  assert.equal(writingPreferenceCommand('Remember: open personal emails informally')?.scope, 'personalEmail');
  assert.deepEqual(writingPreferenceCommand('в рабочих письмах всегда пиши короче'), {
    scope: 'workEmail', preference: 'в рабочих письмах всегда пиши короче', russian: true,
  });
  for (const prompt of [
    'Запомни: в рабочих письмах подпись Луна только на этот раз.',
    'Запомни: рабочие письма пиши кратко, разово.',
    'Запомни: рабочие письма без подписи только для этого черновика',
    'Remember: sign work emails as Nova just for this client',
    'сократи этот текст', '«в рабочих письмах всегда пиши короче»',
    'Сократи это письмо.', 'Перепиши рабочее письмо покороче',
    '«Запомни: рабочие письма пиши короче»',
    'Запомни: только в этом письме пиши короче',
    'Запомни: рабочие письма пиши короче, затем отправь это письмо',
    'Запомни: рабочие письма и личные письма пиши короче',
  ]) {
    assert.equal(writingPreferenceCommand(prompt), undefined, prompt);
  }
});

test('a saved profile is sent only for drafts in the user’s voice', () => {
  const profile = 'Sign off as Alex.';
  const prefs = { workEmail: 'Keep work emails short' };
  const expected = 'Writing profile for this draft in my voice. The current request takes priority:\nSign off as Alex.';
  for (const prompt of [
    'Напиши рабочее письмо про встречу',
    'Пожалуйста, напиши короткое письмо коллеге',
    'Перепиши моё рабочее письмо коллеге: встреча в пятницу',
    'Draft a work email about the meeting',
    'Draft a short post in my voice about next week’s launch.',
    'Write a reply to the customer in my voice',
    'Напиши от моего имени короткое объявление об обновлении.',
    'Could you rewrite my brief reply to the customer?',
  ]) {
    assert.equal(writingContext(profile, prefs, prompt)[0], expected, prompt);
  }
  for (const prompt of [
    'Сколько будет 6 × 7?',
    'Расскажи, как устроены рабочие письма',
    'Напиши пример рабочего письма для учебника.',
    'Write a work email to a customer on behalf of the CEO.',
    'Напиши рабочее письмо от имени директора.',
    'Напиши рабочее письмо от директора.',
    'Write a work email from the CEO to a customer.',
    'Write a reply about my project as an example.',
    'Write a reply about a work email to a customer.',
    'Write a shell command that sends a work email to a customer.',
    'Напиши код для проверки рабочего письма',
    'Draft a message handler for me.',
    'Напиши ответ: «Это моё рабочее письмо»',
  ]) {
    assert.deepEqual(writingContext(profile, prefs, prompt), [], prompt);
  }
});

test('scoped preferences apply only to the matching personal draft', () => {
  const prefs = { workEmail: 'Keep work emails short' };
  assert.match(writingContext('', prefs, 'Напиши рабочее письмо про встречу')[0], /work emails only/);
  assert.match(writingContext('', prefs, 'Draft a work email about the meeting')[0], /Keep work emails short/);
  assert.deepEqual(writingContext('', prefs, 'Напиши личное письмо'), []);
  assert.deepEqual(writingContext('', prefs, 'Напиши пример рабочего письма'), []);
  assert.deepEqual(writingContext('', prefs, 'Draft a short post in my voice about work emails'), []);
});

test('temporary draft overrides never update durable scoped preferences', () => {
  for (const command of ['Запомни: на этот раз рабочие письма пиши подробнее',
    'Remember: for this work email only sign with Blue', 'Remember: just once make work messages informal']) {
    assert.equal(writingPreferenceCommand(command), undefined);
  }
});
