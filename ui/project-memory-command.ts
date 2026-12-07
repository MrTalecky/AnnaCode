import type { ChatMemoryChange } from './desktop';

export function projectMemoryCommand(prompt: string): ChatMemoryChange | undefined {
  const command = /^(запомни|исправь|забудь)\s*:\s*([^\r\n]+)$/iu.exec(prompt.trim());
  if (!command) return;
  const [, verb, body] = command;
  if (verb.toLowerCase() === 'забудь') return { kind: 'forget', topic: body.trim() };
  const fields = /^(.+?)\s+—\s+(.+)$/u.exec(body);
  if (!fields) return;
  const [, target, text] = fields;
  if (verb.toLowerCase() === 'исправь') return { kind: 'correct', topic: target.trim(), text: text.trim() };
  const sources = /^(.+?)\s+\[источники:\s*([^\[\]]+)\]$/iu.exec(target);
  return {
    kind: 'remember',
    topic: (sources?.[1] ?? target).trim(),
    text: text.trim(),
    supports: sources ? sources[2].split(',').map(topic => topic.trim()) : [],
  };
}
