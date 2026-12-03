import type { Entry } from './sessions';
import type { Artifact } from './desktop';
import { cardMarkdown } from './chat-cards';

export function artifactCardsByTurn(entries: Entry[]) {
  const cards = new Map<string, Artifact[]>();
  for (const entry of entries) {
    if (entry.kind !== 'artifact' || !entry.turnId) continue;
    const files = cards.get(entry.turnId);
    if (files) files.push(entry.file);
    else cards.set(entry.turnId, [entry.file]);
  }
  return cards;
}

export function mentionsLinks(prompt: string) {
  return /(?:\b(?:links?|urls?|href)\b|(?:^|[^\p{L}])ссыл(?:к\p{L}*|ок)(?=$|[^\p{L}]))/iu.test(prompt);
}

export function conversationMarkdown(title: string, entries: Entry[]) {
  const sections = [`# ${title.replace(/\s+/gu, ' ').trim()}`];
  for (const entry of entries) {
    if (entry.kind === 'user' || entry.kind === 'agent') {
      const files = entry.kind === 'user' ? entry.files?.map(file => `- ${file.name.replace(/\s+/gu, ' ')}`) : undefined;
      const body = [entry.text, files?.length ? 'Attached files\n\n' + files.join('\n') : ''].filter(Boolean).join('\n\n');
      sections.push(`## ${entry.kind === 'user' ? 'You' : 'Agent'}\n\n${body}`);
    } else if (entry.kind === 'task-start' || entry.kind === 'agent-message') {
      const label = entry.kind === 'agent-message' ? 'Agent update' : entry.mode === 'prepare_only' ? 'Preparation started' : 'Task started';
      sections.push('## ' + label + '\n\n' + entry.text);
    } else if (entry.kind === 'chat-card') {
      sections.push(cardMarkdown(entry.card, entry.caption));
    } else if (entry.kind === 'artifact') {
      sections.push('## Artifact\n\n' + entry.file.path.replace(/\s+/gu, ' '));
    } else if (entry.kind === 'decision') {
      const options = entry.options.map((option, index) =>
        `${index + 1}. **${option.label}**${index === entry.recommendation ? ' (recommended)' : ''} — ${option.detail}`);
      sections.push(`## Agent question\n\n${entry.prompt}\n\n${options.join('\n')}`);
    }
  }
  return sections.join('\n\n') + '\n';
}
