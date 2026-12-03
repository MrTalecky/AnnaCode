export const writingScopes = {
  workEmail: 'Work emails',
  personalEmail: 'Personal emails',
  workMessage: 'Work messages',
} as const;

export type WritingScope = keyof typeof writingScopes;
export type WritingPreferences = Partial<Record<WritingScope, string>>;
export const writingPreferenceLimit = 300;

const scopes: { scope: WritingScope; pattern: RegExp }[] = [
  { scope: 'workEmail', pattern: /(?:рабочи(?:е|х|м|ми) письм(?:а|ах|ам|ами)|рабоч(?:ее|ем|его) письм(?:о|е|а)|\bwork emails?\b)/iu },
  { scope: 'personalEmail', pattern: /(?:личны(?:е|х|м|ми) письм(?:а|ах|ам|ами)|личн(?:ое|ом|ого) письм(?:о|е|а)|\bpersonal emails?\b)/iu },
  { scope: 'workMessage', pattern: /(?:рабочи(?:е|х|м|ми) сообщени(?:я|ях|ям|ями)|рабоч(?:ее|ем|его) сообщени(?:е|я)|\bwork messages?\b)/iu },
];

function uniqueScope(text: string): WritingScope | undefined {
  const matches = scopes.filter(({ pattern }) => pattern.test(text));
  return matches.length === 1 ? matches[0].scope : undefined;
}

export function writingPreferenceCommand(text: string) {
  // Whole-message commands keep quoted text, mixed requests and temporary edits out of durable settings.
  const match = /^(запомни|remember)\s*[:,]\s*([^\r\n]+)$/iu.exec(text.trim());
  if (!match) return;
  const preference = match[2].trim();
  if (preference.length > writingPreferenceLimit
    || /[«»"“”`!?;]|\.\s+|(?:^|\s)(?:сегодня|сейчас|затем|отправь|создай|сохрани)(?:\s|$)|только\s+(?:в\s+)?эт(?:от|ом|ой)|\b(?:this time|this draft|this email|only for this|today|then|send|publish)\b/iu.test(preference)) return;
  const scope = uniqueScope(preference);
  if (!scope) return;
  const russian = match[1].toLowerCase() === 'запомни';
  return { scope, preference, russian };
}

export function writingPreferenceContext(preferences: WritingPreferences, prompt: string) {
  const scope = uniqueScope(prompt);
  if (!scope || !/^(?:напиши|составь|подготовь|набросай|перепиши|draft|write|rewrite)\s/iu.test(prompt.trim())) return;
  const value = preferences[scope]?.trim();
  if (value) return `Saved writing preference for ${writingScopes[scope].toLowerCase()} only. The current request takes priority: ${JSON.stringify(value)}`;
}
