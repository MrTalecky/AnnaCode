import assert from 'node:assert/strict';
import test from 'node:test';
import { selectWorkspaceNotes, suppressedTopicCommand } from '../ui/workspace-memory.ts';

test('the same family note is omitted from general questions and selected for a direct personal lookup', () => {
  const note = 'Сестра пользователя играет на виолончели.';
  assert.equal(selectWorkspaceNotes(note, 'Как сделать комнату тише?', []), '');
  assert.equal(selectWorkspaceNotes(note, 'На чём играет моя сестра?', []), note);
});

test('a suppressed topic survives serialization, requires a direct request, and uses the current note', () => {
  const topic = suppressedTopicCommand('Не поднимай тему Орион.');
  assert.equal(topic, 'Орион');
  const suppressed = JSON.parse(JSON.stringify([topic]));
  const note = 'Орион: встреча в пятницу';
  assert.equal(selectWorkspaceNotes(note, 'Составь расписание. Орион упомянут для контекста.', suppressed), '');
  assert.equal(selectWorkspaceNotes(note, 'Орион упомянут для контекста. Когда ужин?', suppressed), '');
  assert.equal(selectWorkspaceNotes(note, 'Когда встреча Орион?', suppressed), note);
  assert.equal(selectWorkspaceNotes(note.replace('пятницу','среду'), 'Когда встреча Орион?', suppressed), 'Орион: встреча в среду');
  assert.equal(suppressedTopicCommand('Переведи: «Не поднимай тему Орион».'), undefined);
});

test('preference lookup and provenance require a topical match and respect exclusions', () => {
  const legacy = 'Пользователь предпочитает редактор Helix.';
  const notes = legacy + '\nПользователь предпочитает чай.';
  assert.equal(selectWorkspaceNotes(notes, 'Какой редактор я предпочитаю?', []), legacy);
  assert.equal(selectWorkspaceNotes(notes, 'Откуда ты знаешь, что я предпочитаю Helix?', []), legacy);
  assert.equal(selectWorkspaceNotes('Editor: Helix', 'How do you know I prefer Helix?', []), 'Editor: Helix');
  assert.equal(selectWorkspaceNotes('Editor: Helix', 'How do you know I prefer Helix?', ['Editor']), '');
});

test('first person alone does not disclose a note during a general question', () => {
  const privateNote = 'My daughter plays piano.';
  assert.equal(selectWorkspaceNotes(privateNote, 'How can I tune a piano?', []), '');
  assert.equal(selectWorkspaceNotes('My editor is Helix.', 'Which editor do I prefer?', []), 'My editor is Helix.');
});
