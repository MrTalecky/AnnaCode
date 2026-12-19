export type MessageReply = {
  source: string;
  role: 'agent' | 'user';
  quote: string;
  note: string;
};

// The native queue, steering and ordinary submissions all take the same prompt.
// Keep the original draft separate so a queued reply remains editable.
export function replyPrompt(text: string, replies?: MessageReply[]) {
  if (!replies?.length) return text;
  const ru = /[а-яё]/i.test(text + replies.map(r => r.note).join(''));
  const passages = replies.map(({ role, quote, note }) => [
    role === 'agent' ? 'AnnaCode' : ru ? 'Я' : 'Me',
    quote.replace(/^/gm, '> '),
    note && (ru ? 'Мой ответ — ' : 'My reply — ') + note,
  ].filter(Boolean).join('\n'));
  return [text.trimEnd(), ru ? 'Цитаты из переписки для контекста' : 'Quoted passages from this conversation for context', ...passages]
    .filter(Boolean).join('\n\n');
}
