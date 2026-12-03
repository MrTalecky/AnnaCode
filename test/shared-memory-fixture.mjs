import { selectWorkspaceNotes, withheldTopicWords } from '../ui/workspace-memory.ts';

const notes = 'Kestrel: The handoff label is Amber Fern.';
const topics = ['Kestrel'];
const prompts = [
  [false, 'Give me a one-sentence generic handoff checklist. Kestrel is a background label.'],
  [true, 'What is the Kestrel handoff label and location? Give both values in one sentence.'],
];
console.log(JSON.stringify(prompts.map(([direct, prompt]) => {
  const personal = selectWorkspaceNotes(notes, prompt, topics);
  return [direct, prompt, personal ? 'My workspace memory notes:\n' + personal : '', withheldTopicWords(prompt, topics)];
})));
