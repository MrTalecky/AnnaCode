import { replyPrompt } from './message-replies';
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

// Export only counts and fixed labels. The trace may contain private queries,
// tool payloads, rejected text, page contents and URLs with credentials.
function webDiagnostics(entry: Extract<Entry, { kind: 'trace' }>) {
  let failed = 0, skipped = 0, opened = 0, denied = 0, errors = 0;
  let missing = 0, other = 0, verified = 0;
  for (const step of entry.steps) {
    if (step.kind === 'web-search-attempt') {
      if (step.attempt.skipped) skipped++;
      else if (step.attempt.status !== 'succeeded') failed++;
    } else if (step.kind === 'tool' && step.name === 'web_read') {
      if (step.status === 'succeeded') opened++;
      else if (step.status === 'permission_denied') denied++;
      else if (step.status) errors++;
    } else if (step.kind === 'web-citations') {
      if (step.issue?.startsWith('A factual line is missing a citation.')) missing++;
      else if (step.issue) other++;
      else verified += step.citations.length;
    }
  }
  if (!(failed || skipped || denied || errors || missing || other)) return '';
  return [
    '### Web diagnostics',
    `Search attempts failed ${failed}, skipped ${skipped}`,
    `Pages read ${opened}, access denied ${denied}, other errors ${errors}`,
    `Citation checks with missing references ${missing}, other issues ${other}, verified citations ${verified}`,
  ].join('\n\n');
}

export function conversationMarkdown(title: string, entries: Entry[]) {
  const sections = [`# ${title.replace(/\s+/gu, ' ').trim()}`];
  for (const entry of entries) {
    if (entry.kind === 'user' || entry.kind === 'agent') {
      const files = entry.kind === 'user' ? entry.files?.map(file => `- ${file.name.replace(/\s+/gu, ' ')}`) : undefined;
      const body = [entry.kind === 'user' ? replyPrompt(entry.text, entry.replies) : entry.text, files?.length ? 'Attached files\n\n' + files.join('\n') : ''].filter(Boolean).join('\n\n');
      sections.push(`## ${entry.kind === 'user' ? 'You' : 'Agent'}\n\n${body}`);
    } else if (entry.kind === 'task-start' || entry.kind === 'agent-message') {
      const label = entry.kind === 'agent-message' ? 'Agent update' : entry.mode === 'prepare_only' ? 'Preparation started' : 'Task started';
      sections.push('## ' + label + '\n\n' + entry.text);
    } else if (entry.kind === 'trace') {
      const summary = webDiagnostics(entry);
      if (summary) sections.push(summary);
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
