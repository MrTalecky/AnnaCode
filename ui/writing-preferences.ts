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
  const scopedBrevity = /^в (рабочих письмах|личных письмах|рабочих сообщениях) всегда пиши (?:короче|кратко)\.?$/iu.exec(text.trim());
  if (scopedBrevity) {
    const scope = uniqueScope(scopedBrevity[1]);
    if (scope) return { scope, preference: text.trim(), russian: true };
  }
  const match = /^(запомни|remember)\s*[:,]\s*([^\r\n]+)$/iu.exec(text.trim());
  if (!match) return;
  const preference = match[2].trim();
  if (preference.length > writingPreferenceLimit
    || /[«»"“”`!?;]|\.\s+|(?:^|\s)(?:на этот раз|в этот раз|разово|однократно|сегодня|сейчас|не запоминай|затем|отправь|создай|сохрани)(?=$|[\s,.:])|только\s+(?:(?:в|для|на)\s+)?эт(?:от|ом|ой|ого)|\b(?:this (?:work |personal )?(?:email|message) only|just once|just for this|for this draft only|do not remember|one[- ]off|this time|this draft|this email|only for this|today|then|send|publish)\b/iu.test(preference)) return;
  const scope = uniqueScope(preference);
  if (!scope) return;
  const russian = match[1].toLowerCase() === 'запомни';
  return { scope, preference, russian };
}

const draftRequest = /^(?:(?:пожалуйста|please),?\s+)?(?:напиши|составь|подготовь|набросай|перепиши|отредактируй|(?:помоги|можешь)\s+(?:написать|составить|переписать)|write|draft|compose|rewrite|polish|edit|(?:help me|can you|could you) (?:write|draft|rewrite))\s+([^:\n\r«“"]+)/iu;
const russianDraft = /^(?:(?:мне|мой|мо[её]|коротк(?:ое|ий)|кратк(?:ое|ий)|делов(?:ое|ой)|рабоч(?:ее|ий)|личн(?:ое|ый)|вежлив(?:ое|ый)|одно|один)\s+)*(?:письм[оа]|сообщени[ея]|ответ|пост|черновик|объявление|заметку|приглашение)(?=$|[\s,.!?;])/iu;
const englishDraft = /^(?:(?:me|my|a|an|the|one|short|brief|quick|polite|professional|work|personal|slack|linkedin|follow-up)\s+)*(?:e-?mail|message|letter|reply|post|draft|announcement|note|invitation)\b(?!\s+(?:handler|parser|serializer|protocol|class|format)\b)/iu;
const sampleDraft = /(?:^|\s)(?:пример(?:ы|а)?|шаблон(?:ы|а)?|образец|демо|условн\p{L}*|вымышленн\p{L}*)(?=$|[\s,.!?;])|\b(?:an? example|sample|template|fictional|demo|how to)\b/iu;
const otherAuthor = /(?:^|\s)от\s+(?:имени|лица)\s+|(?:письмо|сообщение|ответ)\s+от\s+(?!меня(?=$|\s|[,.!?;]))\p{L}+|\b(?:on behalf of (?!me\b)|(?:e-?mail|message|letter|reply) (?:from|by) (?!me\b)|as (?:the|a|an) (?:ceo|manager|character))\b/iu;
const ownVoice = /(?:от моего имени|от меня|в мо[её]м стиле|моим голосом|за меня)|\b(?:for me|in my (?:voice|style|name)|on my behalf|on behalf of me)\b/iu;
const ownDraft = /^(?:мо(?:й|[её])|my)\s/iu;
const addressedDraft = /^(?:(?:коллеге|клиенту|партн[её]ру|другу|подруге|команде|руководителю|менеджеру|маме|папе|заказчику)(?=$|[\s,.!?;])|to\s+\p{L}+)/iu;

export function writingContext(profile: string, preferences: WritingPreferences, prompt: string) {
  // Consider only the request preceding any pasted draft or quoted source.
  const request = draftRequest.exec(prompt.trim())?.[1];
  if (!request || sampleDraft.test(request) || otherAuthor.test(request)) return [];
  const voice = ownVoice.exec(request);
  const output = voice?.index === 0 ? request.slice(voice[0].length).trimStart() : request;
  const format = (russianDraft.exec(output) ?? englishDraft.exec(output))?.[0];
  if (!format) return [];

  const scope = uniqueScope(format);
  if (!scope && !voice && !ownDraft.test(format) && !addressedDraft.test(output.slice(format.length).trimStart())) return [];

  const context: string[] = [];
  const savedProfile = profile.trim();
  if (savedProfile) context.push(`Writing profile for this draft in my voice. The current request takes priority:\n${savedProfile}`);
  const preference = scope && preferences[scope]?.trim();
  if (scope && preference) context.push(`Saved writing preference for ${writingScopes[scope].toLowerCase()} only. The current request takes priority: ${JSON.stringify(preference)}`);
  return context;
}
